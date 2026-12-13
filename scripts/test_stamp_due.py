#!/usr/bin/env python3
"""The stamp rule that limits the goal loop's refresh and worktree prune to once per interval."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stamp_due  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "stamp_due.py"


class StampDueTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.stamp = Path(self.tmp.name) / "flow" / ".worktree-prune"

    def age(self, seconds):
        old = self.stamp.stat().st_mtime - seconds
        os.utime(self.stamp, (old, old))

    def test_a_missing_stamp_is_due_and_is_created(self):
        self.assertTrue(stamp_due.due(self.stamp, 60))
        self.assertTrue(self.stamp.is_file())

    def test_a_stamp_within_the_hour_is_not_due_and_is_left_alone(self):
        stamp_due.due(self.stamp, 60)
        self.age(59 * 60)
        before = self.stamp.stat().st_mtime
        self.assertFalse(stamp_due.due(self.stamp, 60))
        self.assertEqual(self.stamp.stat().st_mtime, before)

    def test_a_stamp_past_the_hour_is_due_and_is_touched(self):
        stamp_due.due(self.stamp, 60)
        self.age(61 * 60)
        old = self.stamp.stat().st_mtime
        self.assertTrue(stamp_due.due(self.stamp, 60))
        self.assertGreater(self.stamp.stat().st_mtime, old)

    def test_the_command_exits_zero_when_due_and_one_when_not(self):
        run = lambda *a: subprocess.run([sys.executable, str(SCRIPT), *a]).returncode
        self.assertEqual(run(str(self.stamp), "60"), 0)
        self.assertEqual(run(str(self.stamp), "60"), 1)
        self.assertEqual(run(), 2)


if __name__ == "__main__":
    unittest.main()
