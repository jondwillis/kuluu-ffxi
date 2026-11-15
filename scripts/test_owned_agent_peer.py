"""Exercise the owned peer against local Unix sockets without a game client."""

import concurrent.futures
import hashlib
import json
import socket
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import patch

from owned_agent_peer import OwnedPeer


class PeerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='kuluu-peer-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.server.bind(str(self.root / 'socket'))
        self.server.listen()
        self.server.settimeout(2)
        self.addCleanup(self.server.close)
        self.peer = OwnedPeer(self.root / 'socket', self.root / 'events', self.root / 'receipts')
        self.addCleanup(self.peer.stop)

    def wait_for(self, predicate):
        deadline = time.monotonic() + 2
        while not predicate():
            if time.monotonic() > deadline:
                self.fail('Timed out waiting for peer state')
            time.sleep(0.005)

    def connect(self):
        self.peer.start()
        connection, _ = self.server.accept()
        self.addCleanup(connection.close)
        connection.settimeout(2)
        self.assertTrue(self.peer.connected.wait(2))
        return connection

    def receipts(self):
        return [json.loads(row) for row in self.peer.receipts.read_text().splitlines()]

    def test_interleaved_events_and_concurrent_commands_use_one_connection(self):
        connection = self.connect()
        count = 12
        seen = []
        errors = []

        def collect():
            try:
                with connection.makefile('rb') as stream:
                    for index in range(count):
                        connection.sendall(json.dumps({'event': index}).encode() + b'\n')
                        seen.append(json.loads(stream.readline()))
            except Exception as error:
                errors.append(error)

        worker = threading.Thread(target=collect)
        worker.start()
        with concurrent.futures.ThreadPoolExecutor(max_workers=count) as executor:
            sends = [executor.submit(self.peer.send, {'cmd': 'chat', 'text': str(i)})
                     for i in range(count)]
            results = [future.result(3) for future in sends]
        worker.join(2)
        self.assertFalse(worker.is_alive())
        self.assertEqual(errors, [])
        self.wait_for(lambda: len(self.peer.events.read_bytes().splitlines()) == count)
        self.peer.stop()
        self.assertEqual({row['text'] for row in seen}, {str(i) for i in range(count)})
        receipts = self.receipts()
        self.assertEqual([row['sequence'] for row in receipts], list(range(1, count + 1)))
        self.assertEqual(len(results), count)
        for command, receipt in zip(seen, receipts):
            raw = (json.dumps(command, separators=(',', ':')) + '\n').encode()
            self.assertEqual(receipt['bytes'], len(raw))
            self.assertEqual(receipt['sha256'], hashlib.sha256(raw).hexdigest())
            self.assertIn('not server acknowledgement', receipt['scope'])
            self.assertNotIn('command', receipt)
        self.server.settimeout(0.05)
        with self.assertRaises(socket.timeout):
            self.server.accept()

    def test_partial_event_survives_eof_and_failure_rejects_later_send(self):
        connection = self.connect()
        connection.sendall(b'{"event":1}\n{"partial":')
        connection.close()
        self.wait_for(lambda: self.peer.failure is not None)
        self.assertIsInstance(self.peer.failure, EOFError)
        self.assertEqual(self.peer.events.read_bytes(), b'{"event":1}\n{"partial":')
        with self.assertRaises(RuntimeError):
            self.peer.send({'cmd': 'snapshot'})
        self.peer.stop()
        self.assertFalse(self.peer.thread.is_alive())

    def test_cancelled_queued_send_never_reaches_later_connection(self):
        self.peer.path = str(self.root / 'late')
        self.peer.start()
        with self.assertRaises(concurrent.futures.TimeoutError):
            self.peer.send({'cmd': 'chat', 'text': 'secret'}, timeout=0.02)
        self.server.close()
        self.server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.addCleanup(self.server.close)
        self.server.bind(self.peer.path)
        self.server.listen()
        self.server.settimeout(2)
        connection, _ = self.server.accept()
        self.addCleanup(connection.close)
        connection.settimeout(0.15)
        with self.assertRaises(socket.timeout):
            connection.recv(100)
        self.peer.stop()
        self.assertEqual(self.receipts(), [])

    def test_blocked_write_preserves_failure_and_closes(self):
        real_socket = socket.socket

        def small_socket(*args, **kwargs):
            result = real_socket(*args, **kwargs)
            result.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 1024)
            return result

        with patch('owned_agent_peer.socket.socket', side_effect=small_socket):
            connection = self.connect()
            with self.assertRaises(socket.timeout):
                self.peer.send({'cmd': 'test', 'data': 'x' * 60000}, timeout=2)
            self.wait_for(lambda: self.peer.failure is not None)
            self.peer.stop()
        self.assertIsInstance(self.peer.failure, socket.timeout)
        self.assertFalse(self.peer.thread.is_alive())
        self.assertEqual(self.receipts(), [])
        self.assertTrue(connection.recv(65536))

    def test_failed_write_is_retained_and_close_remains_available(self):
        class FailedSocket(socket.socket):
            def sendall(self, data, *args):
                raise BrokenPipeError('Injected write failure')

        with patch('owned_agent_peer.socket.socket', FailedSocket):
            self.connect()
            with self.assertRaises(BrokenPipeError):
                self.peer.send({'cmd': 'snapshot'})
        self.wait_for(lambda: self.peer.failure is not None)
        self.peer.stop()
        self.assertIsInstance(self.peer.failure, BrokenPipeError)
        self.assertEqual(self.receipts(), [])

    def test_active_send_can_finish_after_caller_timeout(self):
        entered = threading.Event()
        release = threading.Event()

        class GatedSocket(socket.socket):
            def sendall(self, data, *args):
                entered.set()
                if not release.wait(2):
                    raise RuntimeError('Test write gate timed out')
                return super().sendall(data, *args)

        self.peer.IO_TIMEOUT = 0.005
        with patch('owned_agent_peer.socket.socket', GatedSocket):
            connection = self.connect()
            with concurrent.futures.ThreadPoolExecutor(max_workers=1) as executor:
                result = executor.submit(self.peer.send, {'cmd': 'snapshot'}, 0.05)
                self.assertTrue(entered.wait(2))
                with self.assertRaises(concurrent.futures.TimeoutError):
                    result.result(2)
                release.set()
            self.assertEqual(connection.recv(100), b'{"cmd":"snapshot"}\n')
            self.wait_for(lambda: bool(self.peer.receipts.read_text()))
            self.peer.stop()
        self.assertEqual(len(self.receipts()), 1)
        self.assertIsNone(self.peer.failure)

    def test_invalid_event_fails_pending_send_and_keeps_bytes(self):
        connection = self.connect()
        connection.sendall(b'invalid-json\n')
        self.wait_for(lambda: self.peer.failure is not None)
        self.assertIsInstance(self.peer.failure, json.JSONDecodeError)
        self.assertEqual(self.peer.events.read_bytes(), b'invalid-json\n')
        self.assertEqual(self.receipts(), [])

    def test_stop_fails_queued_work_and_rejects_future_sends(self):
        self.peer.path = str(self.root / 'missing')
        self.peer.start()
        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as executor:
            send = executor.submit(self.peer.send, {'cmd': 'snapshot'}, 2)
            self.wait_for(lambda: not self.peer.pending.empty())
            self.peer.stop()
            with self.assertRaises(RuntimeError):
                send.result(2)
        with self.assertRaises(RuntimeError):
            self.peer.send({'cmd': 'snapshot'})
        self.assertFalse(self.peer.thread.is_alive())

    def test_limits_count_utf8_bytes_and_do_not_queue_invalid_commands(self):
        with self.assertRaises(ValueError):
            self.peer.send({'cmd': 'chat', 'text': 'é' * 61})
        with self.assertRaises(ValueError):
            self.peer.send({'cmd': 'test', 'data': 'x' * OwnedPeer.COMMAND_BYTES})
        self.assertTrue(self.peer.pending.empty())

    def test_existing_log_is_never_overwritten(self):
        self.peer.events.write_bytes(b'previous evidence')
        self.peer.start()
        self.wait_for(lambda: self.peer.failure is not None)
        self.peer.stop()
        self.assertIsInstance(self.peer.failure, FileExistsError)
        self.assertEqual(self.peer.events.read_bytes(), b'previous evidence')


if __name__ == '__main__':
    unittest.main()
