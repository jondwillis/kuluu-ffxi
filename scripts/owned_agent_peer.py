"""Collect agent events and serialize commands through one Unix connection."""

import concurrent.futures
import hashlib
import json
import queue
import socket
import threading
import time
from pathlib import Path


class OwnedPeer:
    """Own one connection, its worker, and exclusive event and receipt files.

    Send receipts prove socket writes only. Callers must establish event freshness
    and verify command effects separately. Event files can end with a partial row.
    """

    CHAT_BYTES = 120
    COMMAND_BYTES = 65536
    EVENT_ROW_BYTES = 32 * 1024 * 1024
    IO_TIMEOUT = 0.1

    def __init__(self, path, events, receipts):
        self.path = str(path)
        self.events = Path(events)
        self.receipts = Path(receipts)
        self.pending = queue.Queue()
        self.stopping = threading.Event()
        self.connected = threading.Event()
        self.failure = None
        self._lock = threading.Lock()
        self.thread = threading.Thread(target=self._run, daemon=True)

    def start(self):
        self.thread.start()

    def send(self, value, timeout=5):
        """Wait for a write receipt; timeout can leave an active write uncertain.

        Timeout cancels queued work. An active write cannot be recalled and may
        finish after the caller times out. Never infer a failed server command.
        Command contents are excluded from receipts to avoid recording secrets.
        """
        raw = (json.dumps(value, separators=(',', ':')) + '\n').encode()
        if value.get('cmd') == 'chat' and len(value['text'].encode()) > self.CHAT_BYTES:
            raise ValueError('Chat exceeds the UTF-8 byte limit')
        if len(raw) > self.COMMAND_BYTES:
            raise ValueError('Command exceeds the encoded byte limit')
        future = concurrent.futures.Future()
        with self._lock:
            if self.failure is not None:
                raise RuntimeError('Owned peer failed') from self.failure
            if self.stopping.is_set():
                raise RuntimeError('Owned peer stopped')
            self.pending.put((raw, future))
        try:
            return future.result(timeout)
        except concurrent.futures.TimeoutError:
            future.cancel()
            raise

    def stop(self):
        """Close the peer without issuing logout or terminating any process."""
        with self._lock:
            self.stopping.set()
        if self.thread.ident is not None:
            self.thread.join(timeout=2)
            if self.thread.is_alive():
                raise RuntimeError('Owned peer worker did not finish')

    def _run(self):
        active = None
        try:
            with self.events.open('xb') as events, self.receipts.open('x') as receipts:
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as peer:
                    peer.settimeout(self.IO_TIMEOUT)
                    while not self.stopping.is_set():
                        try:
                            peer.connect(self.path)
                            break
                        except (FileNotFoundError, ConnectionRefusedError):
                            self.stopping.wait(0.05)
                    else:
                        return
                    self.connected.set()
                    buffer = b''
                    sequence = 0
                    while not self.stopping.is_set():
                        try:
                            raw, active = self.pending.get_nowait()
                        except queue.Empty:
                            active = None
                        if active is not None:
                            if active.set_running_or_notify_cancel():
                                peer.sendall(raw)
                                sequence += 1
                                receipt = {
                                    'sequence': sequence,
                                    'bytes': len(raw),
                                    'sha256': hashlib.sha256(raw).hexdigest(),
                                    'monotonic': time.monotonic(),
                                    'scope': 'sendall completed; not server acknowledgement',
                                }
                                receipts.write(json.dumps(receipt) + '\n')
                                receipts.flush()
                                active.set_result(receipt)
                            active = None
                        try:
                            data = peer.recv(65536)
                        except socket.timeout:
                            continue
                        if not data:
                            if self.stopping.is_set():
                                break
                            raise EOFError('Owned agent peer closed')
                        # Preserve received bytes even when a row is incomplete or invalid.
                        events.write(data)
                        events.flush()
                        buffer += data
                        while b'\n' in buffer:
                            row, buffer = buffer.split(b'\n', 1)
                            if len(row) > self.EVENT_ROW_BYTES:
                                raise ValueError('Agent event row exceeds the byte limit')
                            json.loads(row)
                        if len(buffer) > self.EVENT_ROW_BYTES:
                            raise ValueError('Agent event row exceeds the byte limit')
        except Exception as error:
            with self._lock:
                self.failure = error
        finally:
            with self._lock:
                self.stopping.set()
                self.connected.clear()
                error = self.failure or RuntimeError('Owned peer stopped before send')
                if active is not None and not active.done():
                    active.set_exception(error)
                while True:
                    try:
                        _, future = self.pending.get_nowait()
                    except queue.Empty:
                        break
                    if not future.done():
                        future.set_exception(error)
