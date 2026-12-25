#!/usr/bin/env python3
"""Check the bounded client stop with a fake process and one real child process."""

import contextlib
import functools
import io
import os
from pathlib import Path
import runpy
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock
import warnings

import client_pacing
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


def hung_lsof(port, wait):
    raise stop_client.LookupSlow(port)


class LaunchRecord(unittest.TestCase):
    """`lsof` never answers; the process table is `self.table`, PID -> (start time, kind, executable)."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.table = {}
        for patch in (mock.patch.object(client_pacing, "ROOT", Path(temp.name)),
                      mock.patch.object(client_pacing, "started", lambda pid: self.table.get(pid, ("",))[0])):
            patch.start()
            self.addCleanup(patch.stop)

    def clients(self):
        return {pid: row[1] for pid, row in self.table.items() if row[1]}

    def launch(self, launcher, port, pid, kind, exe="/x/kuluu"):
        """Record a client through the launcher's own function."""
        self.table[pid] = (f"start of {pid}", kind, exe)
        record = runpy.run_path(str(Path(__file__).with_name(launcher)))["record_client_process"]
        with mock.patch.object(client_pacing, "port_free", lambda port: True):
            record(port, pid)

    def stop(self, *argv):
        exe = lambda pid: self.table.get(pid, ("", None, ""))[2]
        record = functools.partial(stop_client.recorded_client, clients=self.clients, started=client_pacing.started,
                                   name_of=exe)
        listener = functools.partial(stop_client.listener, lsof=hung_lsof, record=record)
        stopped = []
        with mock.patch.object(stop_client, "alive", lambda pid: True), \
                mock.patch.object(stop_client, "stop", lambda pid, send, **kw: stopped.append(pid) or "terminated"), \
                mock.patch.object(stop_client, "kuluu_by_port",
                                  functools.partial(stop_client.kuluu_by_port, executable=exe)), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            code = stop_client.main(list(argv), clients=self.clients, listener=listener)
        return code, stopped

    def test_a_recorded_client_of_either_launcher_is_stopped(self):
        self.launch("run-client.py", 9538, 41, "kuluu")
        self.launch("run-reference.py", 54300, 42, "reference")
        self.launch("run-client.py", 9539, 43, None, "/x/build/kuluu_post")
        self.assertEqual(self.stop("--key-drive", "9538"), (0, [41]))
        self.assertEqual(self.stop("--reference-port", "54300"), (0, [42]))
        self.assertEqual(self.stop("--key-drive", "9539"), (0, [43]))

    def test_a_stale_record_is_refused(self):
        self.assertEqual(self.stop("--key-drive", "9538"), (3, []))  # no record
        self.launch("run-client.py", 9538, 41, "kuluu")
        for row in (None,  # dead PID
                    ("start of 41", None, "/usr/bin/python3"),  # other command
                    ("start of 41", "reference", "/x/Final Fantasy XI"),  # the other client kind
                    ("a later start", "kuluu", "/x/kuluu")):  # reused PID
            self.table.pop(41, None)
            if row:
                self.table[41] = row
            self.assertEqual(self.stop("--key-drive", "9538"), (3, []), row)

    def test_a_launch_on_a_busy_port_keeps_the_record_of_its_listener(self):
        self.launch("run-client.py", 9538, 41, "kuluu")
        record = runpy.run_path(str(Path(__file__).with_name("run-client.py")))["record_client_process"]
        with mock.patch.object(client_pacing, "port_free", lambda port: False):
            record(9538, 99)
        self.assertEqual(client_pacing.recorded_process(9538)["pid"], 41)

    def test_an_answering_lsof_wins_over_the_record(self):
        self.assertIsNone(stop_client.listener(9538, lsof=lambda port, wait: None, record=lambda port: 41))
        waits = []
        lsof = lambda port, wait: waits.append(wait) or 7
        self.assertEqual(stop_client.listener(9538, lsof=lsof, record=lambda port: 41), 7)
        stop_client.listener(9538, lsof=lsof, record=lambda port: None)
        self.assertEqual(waits, [stop_client.RECORD_LOOKUP_WAIT, stop_client.LOOKUP_WAIT])


class LsofLookup(unittest.TestCase):
    def test_an_lsof_that_cannot_be_killed_is_abandoned(self):
        process = mock.Mock()
        process.communicate.side_effect = subprocess.TimeoutExpired("lsof", 1)
        process.wait.side_effect = AssertionError("waiting on a stuck lsof hangs the tool")
        with mock.patch("subprocess.Popen", return_value=process):
            with self.assertRaises(stop_client.LookupSlow):
                stop_client.lsof_listener(9538, 1)
        process.kill.assert_called_once()

    def test_a_stub_lsof_that_never_answers_is_bounded(self):
        with tempfile.TemporaryDirectory() as temp:
            stub = Path(temp) / "lsof"
            stub.write_text("#!/bin/sh\nexec sleep 30\n")
            stub.chmod(0o700)
            began = time.monotonic()
            with mock.patch.dict(os.environ, {"PATH": f"{temp}:{os.environ['PATH']}"}), warnings.catch_warnings():
                warnings.simplefilter("ignore", ResourceWarning)  # the abandoned process is never reaped by design
                with self.assertRaises(stop_client.LookupSlow):
                    stop_client.lsof_listener(9538, 0.2)
        self.assertLess(time.monotonic() - began, 10)


class StartTime(unittest.TestCase):
    def test_the_record_matches_this_process_and_not_a_free_pid(self):
        child = subprocess.Popen([sys.executable, "-c", "pass"])
        child.wait()
        self.assertTrue(client_pacing.started(os.getpid()))
        self.assertEqual(client_pacing.started(os.getpid()), client_pacing.started(os.getpid()))
        self.assertEqual(client_pacing.started(child.pid), "")


if __name__ == "__main__":
    unittest.main()
