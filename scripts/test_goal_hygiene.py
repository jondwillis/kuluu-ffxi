#!/usr/bin/env python3
"""The goal loop runs the host hygiene that people otherwise forget."""

import subprocess
import unittest
from pathlib import Path

GOAL = Path(__file__).resolve().parent / "goal"


class GoalHygieneTest(unittest.TestCase):
    def test_the_script_parses(self):
        self.assertEqual(subprocess.run(["bash", "-n", str(GOAL)]).returncode, 0)

    def test_the_renewal_loop_reaps_reservations_and_merged_worktrees(self):
        text = GOAL.read_text()
        loop = next(line for line in text.splitlines() if "sleep 900" in line)
        self.assertIn("tidy_host", loop)
        # A failed `sleep` in the loop condition ended the loop for the rest of a session.
        self.assertNotIn("while sleep", loop)
        body = text[text.index("tidy_host() {"):text.index(loop)]
        self.assertIn("host_capacity.py reap", body)
        self.assertIn("synthetic_provider.py local lock idle-reap", body)
        self.assertIn("claim_reap.py worktrees --prune-merged", body)
        self.assertIn("stamp_due.py", body)
        self.assertIn("--include-equivalent", body)
        self.assertIn("--retire-unmerged-after 7d", body)
        self.assertNotIn("--force", body)


if __name__ == "__main__":
    unittest.main()
