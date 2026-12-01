import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("wait_for.py")


def run(*args):
    return subprocess.run([sys.executable, str(SCRIPT), *args],
                          capture_output=True, text=True, timeout=30)


class WaitForTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_met_file_exists(self):
        f = self.dir / "x"
        f.write_text("")
        r = run("--timeout", "2", "--file-exists", str(f))
        self.assertEqual(r.returncode, 0)

    def test_met_file_contains_prints_line(self):
        f = self.dir / "log"
        f.write_text("a\nzoned in ok\n")
        r = run("--timeout", "2", "--file-contains", str(f), "zoned")
        self.assertEqual(r.returncode, 0)
        self.assertIn("zoned in ok", r.stdout)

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

    def test_timeout(self):
        r = run("--timeout", "0.5", "--interval", "0.1",
                "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 3)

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
        r = run("--timeout", "5", "--interval", "0.1", "--log", str(f),
                "--fail-regex", "Traceback", "--file-exists", str(self.dir / "never"))
        self.assertEqual(r.returncode, 5)
        self.assertIn("Traceback", r.stdout)

    def test_usage_errors(self):
        self.assertEqual(run("--file-exists", "x").returncode, 2)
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
