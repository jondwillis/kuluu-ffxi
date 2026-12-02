import asyncio
import json
import os
import socket
import sys
import tempfile
import threading
import time
import unittest
from argparse import Namespace

sys.path.insert(0, os.path.dirname(__file__))
import fault_proxy  # noqa: E402


def free_port(kind):
    with socket.socket(socket.AF_INET, kind) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Harness:
    """Echo servers plus a proxy on a background loop."""

    def __init__(self, seed=1, schedule=None):
        self.dir = tempfile.mkdtemp(prefix="fp")
        self.udp_echo = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.udp_echo.bind(("127.0.0.1", 0))
        self.tcp_echo = socket.socket()
        self.tcp_echo.bind(("127.0.0.1", 0))
        self.tcp_echo.listen(4)
        self.udp_port, self.tcp_port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
        threading.Thread(target=self._udp_echo, daemon=True).start()
        threading.Thread(target=self._tcp_accept, daemon=True).start()
        self.log = os.path.join(self.dir, "log.jsonl")
        self.sock = os.path.join(self.dir, "c.sock")
        self.args = Namespace(
            map=[f"udp:{self.udp_port}:127.0.0.1:{self.udp_echo.getsockname()[1]}",
                 f"tcp:{self.tcp_port}:127.0.0.1:{self.tcp_echo.getsockname()[1]}"],
            bind="127.0.0.1", sock=self.sock, log=self.log, seed=seed, schedule=schedule)
        self.ready, self.loop, self.stop = threading.Event(), None, None
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()
        assert self.ready.wait(5)

    def _run(self):
        self.loop = asyncio.new_event_loop()

        async def main():
            self.stop = asyncio.Event()
            ready = asyncio.Event()
            task = asyncio.create_task(fault_proxy.serve(self.args, ready, self.stop))
            await ready.wait()
            self.ready.set()
            await task
        self.loop.run_until_complete(main())

    def _udp_echo(self):
        while True:
            try:
                data, addr = self.udp_echo.recvfrom(2048)
                self.udp_echo.sendto(data, addr)
            except OSError:
                return

    def _tcp_accept(self):
        while True:
            try:
                conn, _ = self.tcp_echo.accept()
            except OSError:
                return
            threading.Thread(target=self._tcp_echo, args=(conn,), daemon=True).start()

    @staticmethod
    def _tcp_echo(conn):
        while True:
            data = conn.recv(2048)
            if not data:
                return
            conn.sendall(data)

    def ctl(self, **kw):
        base = dict(sock=self.sock, set=None, blackhole=None, after=0, clear=False, status=False)
        base.update(kw)
        self.ctl_out = fault_proxy.ctl(Namespace(**base))
        return self.ctl_out

    def close(self):
        self.loop.call_soon_threadsafe(self.stop.set)
        self.thread.join(5)
        self.udp_echo.close()
        self.tcp_echo.close()

    def events(self):
        with open(self.log) as f:
            return [json.loads(line) for line in f]


def udp_client(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(0.3)
    s.connect(("127.0.0.1", port))
    return s


def roundtrip(s, payload):
    s.send(payload)
    try:
        return s.recv(2048)
    except socket.timeout:
        return None


class FaultProxyTest(unittest.TestCase):
    def setUp(self):
        self.h = Harness()
        self.addCleanup(self.h.close)

    def test_udp_and_tcp_pass_through(self):
        c = udp_client(self.h.udp_port)
        self.assertEqual(roundtrip(c, b"hello"), b"hello")
        t = socket.create_connection(("127.0.0.1", self.h.tcp_port), timeout=2)
        t.sendall(b"abc")
        self.assertEqual(t.recv(10), b"abc")
        t.close()

    def test_delay_applied_per_direction(self):
        self.h.ctl(set=["s2c.delay_ms=200"])
        c = udp_client(self.h.udp_port)
        c.settimeout(2)
        start = time.monotonic()
        self.assertEqual(roundtrip(c, b"x"), b"x")
        self.assertGreaterEqual(time.monotonic() - start, 0.19)
        t = socket.create_connection(("127.0.0.1", self.h.tcp_port), timeout=2)
        start = time.monotonic()
        t.sendall(b"y")
        self.assertEqual(t.recv(4), b"y")
        self.assertGreaterEqual(time.monotonic() - start, 0.19)

    def test_seeded_loss_fraction_and_repeatable(self):
        def run(seed):
            h = Harness(seed=seed)
            try:
                h.ctl(set=["c2s.loss=0.3"])
                c = udp_client(h.udp_port)
                c.settimeout(0.05)
                got = sum(roundtrip(c, b"%d" % i) is not None for i in range(200))
                return got
            finally:
                h.close()
        a, b = run(7), run(7)
        self.assertEqual(a, b)
        self.assertTrue(110 <= a <= 170, a)

    def test_blackhole_then_recover(self):
        c = udp_client(self.h.udp_port)
        self.assertEqual(roundtrip(c, b"a"), b"a")
        self.h.ctl(blackhole=["s2c", "0.8"])
        self.assertIsNone(roundtrip(c, b"b"))
        time.sleep(0.8)
        self.assertEqual(roundtrip(c, b"c"), b"c")

    def test_clear_and_status(self):
        self.h.ctl(set=["both.loss=1"])
        c = udp_client(self.h.udp_port)
        self.assertIsNone(roundtrip(c, b"a"))
        self.h.ctl(clear=True)
        self.assertEqual(roundtrip(c, b"a"), b"a")
        self.assertEqual(self.h.ctl(status=True), 0)

    def test_log_records_events_and_stats(self):
        c = udp_client(self.h.udp_port)
        roundtrip(c, b"a")
        self.h.ctl(blackhole=["s2c", "0.2"])
        time.sleep(1.2)
        events = self.h.events()
        kinds = [e["ev"] for e in events]
        for kind in ("map", "start", "fault", "stats"):
            self.assertIn(kind, kinds)
        fault = next(e for e in events if e["ev"] == "fault")
        self.assertIn("mono", fault)
        self.assertIn("wall", fault)
        self.assertEqual(fault["action"], "blackhole")


class ScheduleTest(unittest.TestCase):
    def test_schedule_file_applies_blackhole(self):
        path = tempfile.mktemp(suffix=".json")
        with open(path, "w") as f:
            json.dump([{"at_s": 0.3, "action": {"cmd": "blackhole", "dir": "s2c", "seconds": 0.6}}], f)
        h = Harness(schedule=path)
        try:
            c = udp_client(h.udp_port)
            self.assertEqual(roundtrip(c, b"a"), b"a")
            time.sleep(0.4)
            self.assertIsNone(roundtrip(c, b"b"))
            time.sleep(0.7)
            self.assertEqual(roundtrip(c, b"c"), b"c")
        finally:
            h.close()


if __name__ == "__main__":
    unittest.main()
