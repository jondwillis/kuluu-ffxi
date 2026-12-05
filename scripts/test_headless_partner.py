import json
import os
import socket
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

import headless_partner as hp


class CommandTests(unittest.TestCase):
    def test_command_is_headless_with_agent_socket_and_no_secrets(self):
        command = hp.build_command('/x/kuluu', ['1', '2', '3', '4'], '/tmp/h1.sock', 'Lobbyrone')
        self.assertEqual(command[command.index('--agent-listen') + 1], '/tmp/h1.sock')
        self.assertEqual(command[-5:], ['play', '--character', 'Lobbyrone', '--headless', '--mute'])
        self.assertEqual(command[command.index('--data-port') + 1], '2')

    def test_bad_ports_and_long_socket_path_are_refused(self):
        with self.assertRaises(ValueError):
            hp.build_command('/x/kuluu', ['1', '2', '3'], '/tmp/h.sock', 'A')
        with self.assertRaises(ValueError):
            hp.build_command('/x/kuluu', ['1', '2', '3', 'x'], '/tmp/h.sock', 'A')
        with self.assertRaises(ValueError):
            hp.check_socket_path('/tmp/' + 'a' * 120)

    def test_env_refuses_world_readable_credentials(self):
        with tempfile.TemporaryDirectory() as temp:
            creds = Path(temp, 'c.json')
            creds.write_text('{}')
            creds.chmod(0o644)
            with self.assertRaises(ValueError):
                hp.build_env({}, creds, temp, Path(temp, 'none.cert'))

    def test_chat_limit(self):
        self.assertEqual(hp.chat_message('!pos 1 2 3 100')['kind'], 0)
        with self.assertRaises(ValueError):
            hp.chat_message('x' * 121)


class SocketTests(unittest.TestCase):
    def test_send_lines_writes_json_and_reads_events(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as temp:
            path = os.path.join(temp, 's.sock')
            server = socket.socket(socket.AF_UNIX)
            server.bind(path)
            server.listen(1)
            seen = []

            def serve():
                conn, _ = server.accept()
                seen.append(conn.recv(4096))
                conn.sendall(b'{"type":"snapshot"}\nnot json\n')
                conn.close()

            thread = threading.Thread(target=serve)
            thread.start()
            rows = hp.send_lines(path, [hp.chat_message('!zone 100')], read=0.5)
            thread.join()
            server.close()
            self.assertEqual(json.loads(seen[0])['text'], '!zone 100')
            self.assertEqual(rows, [{'type': 'snapshot'}])

    def test_stop_refuses_a_pid_that_does_not_own_the_socket(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as temp:
            path = os.path.join(temp, 's.sock')
            hp.pid_file(path).write_text('12345')
            with patch.object(hp, 'process_command', return_value='/bin/sleep 5'), \
                    patch.object(hp.os, 'kill') as kill:
                with self.assertRaises(RuntimeError):
                    hp.stop(path)
                kill.assert_not_called()

    def test_stop_terminates_the_owned_partner_and_clears_the_pid_file(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as temp:
            path = os.path.join(temp, 's.sock')
            hp.pid_file(path).write_text('12345')
            command = f'kuluu --agent-listen {path} play --headless'
            with patch.object(hp, 'process_command', return_value=command), \
                    patch.object(hp.os, 'kill') as kill:
                self.assertEqual(hp.stop(path), 12345)
                kill.assert_called_once_with(12345, hp.signal.SIGTERM)
            self.assertFalse(hp.pid_file(path).exists())


if __name__ == '__main__':
    unittest.main()
