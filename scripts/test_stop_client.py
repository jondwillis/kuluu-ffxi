#!/usr/bin/env python3
"""Check the bounded client stop with a fake process and one real child process."""

import contextlib
import io
import signal
import subprocess
import sys
import unittest

import stop_client


class Fake:
    def __init__(self, dies_on=None, dies_after=None):
        self.now, self.signals, self.sent, self.dead = 0.0, [], 0, False
        self.dies_on, self.dies_after = dies_on, dies_after

    def clock(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds

    def alive(self, _pid):
        if self.dies_after is not None and self.sent and self.now >= self.dies_after:
            self.dead = True
        return not self.dead

    def send(self):
        self.sent += 1

    def kill(self, pid, sig):
        self.signals.append((pid, sig))
        if sig == self.dies_on:
            self.dead = True

    def run(self, **options):
        return stop_client.stop(77, self.send, alive=self.alive, kill=self.kill, clock=self.clock,
                                sleep=self.sleep, **options)


class StopClient(unittest.TestCase):
    def test_a_client_that_obeys_the_request_gets_no_signal(self):
        fake = Fake(dies_after=3)
        self.assertEqual(fake.run(), "exited")
        self.assertEqual((fake.sent, fake.signals), (1, []))

    def test_term_then_kill_go_to_the_one_pid_in_order(self):
        fake = Fake(dies_on=signal.SIGTERM)
        self.assertEqual(fake.run(), "terminated")
        self.assertEqual(fake.signals, [(77, signal.SIGTERM)])
        self.assertGreaterEqual(fake.now, stop_client.DEFAULT_WAIT)
        fake = Fake(dies_on=signal.SIGKILL)
        self.assertEqual(fake.run(wait=1), "killed")
        self.assertEqual(fake.signals, [(77, signal.SIGTERM), (77, signal.SIGKILL)])
        self.assertEqual(Fake().run(wait=1), "stuck")

    def test_a_pid_that_is_not_a_client_is_never_signalled(self):
        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
        try:
            with contextlib.redirect_stderr(io.StringIO()) as errors:
                self.assertEqual(stop_client.main(["--pid", str(child.pid)], clients=lambda: {}), 2)
            self.assertIn("not a Kuluu or reference client", errors.getvalue())
            self.assertIsNone(child.poll())
            with contextlib.redirect_stdout(io.StringIO()) as output:
                code = stop_client.main(["--pid", str(child.pid), "--wait", "0.2"], clients=lambda: {child.pid: "kuluu"})
            child.wait(timeout=5)
            self.assertEqual((code, child.returncode), (0, -signal.SIGTERM))
            self.assertIn("terminated", output.getvalue())
        finally:
            if child.poll() is None:
                child.kill()

    def test_a_port_names_the_client_and_a_wrong_pid_is_refused(self):
        owner = lambda port: {9538: 41}.get(port)
        self.assertEqual(stop_client.resolve(None, 9538, owner), (41, None))
        self.assertEqual(stop_client.resolve(41, 9538, owner), (41, None))
        self.assertEqual(stop_client.resolve(None, 9999, owner), (None, None))
        self.assertEqual(stop_client.resolve(7, None, owner), (7, None))
        self.assertIsNone(stop_client.resolve(42, 9538, owner)[0])
        self.assertIsNone(stop_client.resolve(None, None, owner)[0])
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors):
            code = stop_client.main(["--pid", "42", "--key-drive", "9538"], clients=lambda: {42: "kuluu"},
                                    listener=owner)
        self.assertEqual(code, 2)
        self.assertIn("does not listen on port 9538", errors.getvalue())

    def test_a_port_with_no_listener_means_the_client_is_gone(self):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(stop_client.main(["--key-drive", "9538"], listener=lambda port: None), 0)
        self.assertIn("no listener", output.getvalue())

    def test_an_unanswered_port_lookup_is_an_error_and_not_an_exit(self):
        def slow(port):
            raise stop_client.LookupSlow(port)
        err = io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(stop_client.main(["--key-drive", "9538"], listener=slow), 3)
        self.assertIn("nothing was signalled", err.getvalue())

    def test_a_kept_copy_of_the_binary_is_a_kuluu_client(self):
        import host_capacity
        launch = "--server 127.0.0.1 --auth-port 1 --data-port 2 --view-port 3 --search-port 4 play"
        for exe in ("build/w/kuluu", "/x/build/w/kuluu-3fa9c1d", "/x/build/w/kuluu-bin", "target/debug/kuluu",
                    "/x/build/w/kuluu_post", "/x/build/w/kuluu-w77-fix.2"):
            self.assertTrue(host_capacity.KULUU_ARGS.search(f"{exe} {launch}"), exe)
        for args in ("/x/build/w/kuluu-3fa9c1d.log", "vim kuluu-bin", "/x/notkuluu play", "/x/other_kuluu play"):
            self.assertFalse(host_capacity.KULUU_ARGS.search(args), args)

    def test_a_renamed_copy_is_a_client_only_when_it_owns_the_port(self):
        exe = lambda pid: "/x/target/kuluu_post"
        self.assertTrue(stop_client.kuluu_by_port(5, 9538, lambda port: 5, exe))
        self.assertFalse(stop_client.kuluu_by_port(5, 9538, lambda port: 6, exe))
        self.assertFalse(stop_client.kuluu_by_port(5, None, lambda port: 5, exe))
        self.assertFalse(stop_client.kuluu_by_port(5, 9538, lambda port: 5, lambda pid: "/usr/bin/python3"))

    def test_main_stops_a_renamed_copy_that_owns_the_key_drive_port(self):
        calls = []
        real = stop_client.kuluu_by_port, stop_client.stop, stop_client.alive
        stop_client.kuluu_by_port = lambda pid, port, listener: True
        stop_client.stop = lambda pid, send, **kw: calls.append(pid) or "terminated"
        stop_client.alive = lambda pid: True
        try:
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                code = stop_client.main(["--key-drive", "9538", "--wait", "0"], clients=lambda: {}, listener=lambda p: 42)
        finally:
            stop_client.kuluu_by_port, stop_client.stop, stop_client.alive = real
        self.assertEqual((code, calls), (0, [42]))


if __name__ == "__main__":
    unittest.main()
