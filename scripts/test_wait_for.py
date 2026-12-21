import importlib.util
import os
import re
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("wait_for.py")


_spec = importlib.util.spec_from_file_location("wait_for", SCRIPT)
wait_for = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(wait_for)


def run(*args):
    return subprocess.run([sys.executable, str(SCRIPT), *args],
                          capture_output=True, text=True, timeout=30)


class WaitForTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_pid_without_a_condition_names_pid_exit(self):
        result = run("--pid", "1")
        self.assertEqual(result.returncode, 2)
        self.assertIn("use --pid-exit PID", result.stderr)

    def test_met_file_exists(self):
        f = self.dir / "x"
        f.write_text("")
        r = run("--timeout", "2", "--file-exists", str(f))
        self.assertEqual(r.returncode, 0)

    def test_met_file_contains_prints_line(self):
        f = self.dir / "log"
        f.write_text("a\nzoned in ok\n")
        r = run("--timeout", "2", "--from-start", "--file-contains", str(f), "zoned")
        self.assertEqual(r.returncode, 0)
        self.assertIn("zoned in ok", r.stdout)

    def test_timeout_names_a_match_written_before_the_wait(self):
        f = self.dir / "log"
        f.write_text("FFXI_KEY_DRIVE=127.0.0.1:5000\n")
        r = run("--timeout", "0.3", "--interval", "0.1", "--file-contains", str(f), "FFXI_KEY_DRIVE=")
        self.assertEqual(r.returncode, 3)
        self.assertIn("Pass --from-start", r.stderr)
        self.assertIn("FFXI_KEY_DRIVE=127.0.0.1:5000", r.stderr)

    def test_met_cmd(self):
        self.assertEqual(run("--timeout", "2", "--cmd", "true").returncode, 0)

    def test_met_pid_exit(self):
        p = subprocess.Popen([sys.executable, "-c", "pass"])
        p.wait()
        self.assertEqual(run("--timeout", "2", "--pid-exit", str(p.pid)).returncode, 0)

    def test_met_port(self):
        import socket
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        s.listen(1)
        try:
            r = run("--timeout", "2", "--port", f"127.0.0.1:{s.getsockname()[1]}")
        finally:
            s.close()
        self.assertEqual(r.returncode, 0)

    def test_sleep_waits_then_succeeds(self):
        started = time.monotonic()
        r = run("--interval", "0.05", "--sleep", "0.3")
        self.assertEqual(r.returncode, 0)
        self.assertGreaterEqual(time.monotonic() - started, 0.3)
        self.assertEqual(r.stdout.strip(), "slept: 0.3s")

    def test_sleep_past_the_timeout_times_out(self):
        r = run("--timeout", "0.2", "--interval", "0.05", "--sleep", "5")
        self.assertEqual(r.returncode, 3)

    def test_timeout(self):
        r = run("--timeout", "0.5", "--interval", "0.1",
                "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 3)

    def test_defaults_stay_under_the_background_move_and_stay_quiet(self):
        args = wait_for.build_parser().parse_args(["--cmd", "true"])
        self.assertEqual(args.timeout, 170)
        self.assertLess(args.timeout, 180)
        self.assertEqual(args.heartbeat, 0)
        f = self.dir / "soon"
        f.write_text("x")
        r = run("--file-exists", str(f))
        self.assertEqual((r.returncode, r.stderr), (0, ""))
        self.assertEqual(len(r.stdout.strip().splitlines()), 1)

    def test_no_heartbeat_by_default(self):
        r = run("--timeout", "0.6", "--interval", "0.1", "--file-exists", str(self.dir / "never"))
        self.assertNotIn("elapsed", r.stderr)

    def test_heartbeat(self):
        r = run("--timeout", "1.2", "--interval", "0.1", "--heartbeat", "0.3",
                "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 3)
        self.assertIn("elapsed", r.stderr)

    def test_producer_died(self):
        p = subprocess.Popen([sys.executable, "-c", "pass"])
        p.wait()
        r = run("--timeout", "5", "--interval", "0.1", "--pid", str(p.pid),
                "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 4)

    def test_failure_regex(self):
        f = self.dir / "log"
        f.write_text("start\nTraceback (most recent call last)\n")
        r = run("--timeout", "5", "--interval", "0.1", "--from-start", "--log", str(f),
                "--fail-regex", "Traceback", "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 5)
        self.assertIn("Traceback", r.stdout)

    def test_existing_content_is_ignored_by_default(self):
        f = self.dir / "log"
        f.write_text("zoned old\nTraceback old\n")
        r = run("--timeout", "0.6", "--interval", "0.1", "--log", str(f),
                "--fail-regex", "Traceback", "--file-contains", str(f), "zoned")
        self.assertEqual(r.returncode, 3)

    def test_appended_content_matches(self):
        f = self.dir / "log"
        f.write_text("zoned old\n")
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "--timeout", "10", "--interval", "0.1",
                                 "--file-contains", str(f), "zoned"], stdout=subprocess.PIPE, text=True)
        time.sleep(0.5)
        with open(f, "a") as fh:
            fh.write("zoned new\n")
        out, _ = proc.communicate(timeout=15)
        self.assertEqual(proc.returncode, 0)
        self.assertIn("zoned new", out)

    def test_truncation_and_rotation_reset_the_offset(self):
        for rotate in (False, True):
            f = self.dir / f"log{rotate}"
            f.write_text("a long first line of old content\n")
            scan = wait_for.LogScanner(str(f), re.compile("fresh"))
            self.assertIsNone(scan.find())
            if rotate:
                f.rename(self.dir / "old")
            f.write_text("fresh\n")
            self.assertEqual(scan.find(), "fresh")

    def test_unterminated_tail_matches_once_without_loss(self):
        f = self.dir / "log"
        f.write_text("")
        scan = wait_for.LogScanner(str(f), re.compile("ready"))
        f.write_text("rea")
        self.assertIsNone(scan.find())
        f.write_text("ready\n")
        self.assertEqual(scan.find(), "ready")

    def test_usage_errors(self):
        self.assertEqual(run("--timeout", "0", "--file-exists", "x").returncode, 2)
        self.assertEqual(run("--timeout", "1").returncode, 2)
        self.assertEqual(run("--timeout", "1", "--file-contains", "f", "(").returncode, 2)
        self.assertEqual(run("--timeout", "1", "--fail-regex", "x",
                             "--file-exists", "f").returncode, 2)

    def test_live_pid_does_not_fail(self):
        r = run("--timeout", "0.5", "--interval", "0.1", "--pid", str(os.getpid()),
                "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 3)


if __name__ == "__main__":
    unittest.main()
