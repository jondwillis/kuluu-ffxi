#!/usr/bin/env python3
"""Verify how memory_check.py tells per-run logs from lessons."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import memory_check  # noqa: E402


class MemoryCheck(unittest.TestCase):
    def test_run_records_are_log_like_and_lessons_are_not(self):
        self.assertTrue(memory_check.log_like("2026-12-01-implement-572a-w2-launchone", "anything"))
        self.assertTrue(memory_check.log_like("x", "survey-485f-w23: chars 7/8 restored by UPDATE"))
        self.assertTrue(memory_check.log_like("launchone-state", "Fixture: charid 4 restored to zone 231"))
        self.assertFalse(memory_check.log_like("wait-loops-no-pgrep-f",
                                               "Wait loops with pgrep -f never exit; use pgrep -x or wait_for.py."))
        self.assertFalse(memory_check.log_like("trial-coordinate-order", "chars.pos_y is vertical, pos_z is horizontal."))

    def test_budget_counts_memories_and_chars(self):
        self.assertEqual(memory_check.findings({"a": "short lesson"}), [])
        over = {f"k{i}": "x" for i in range(memory_check.MAX_COUNT + 1)}
        self.assertIn("budget", memory_check.findings(over)[0])

    def test_remember_commands_are_parsed(self):
        self.assertEqual(memory_check.remembered('bd remember --key a-b "Use pgrep -x."'), ("a-b", "Use pgrep -x."))
        self.assertEqual(memory_check.remembered('cd x && BEADS_ACTOR=w bd remember "lesson" && echo ok'), ("", "lesson"))
        self.assertIsNone(memory_check.remembered("bd memories pgrep"))
        self.assertIsNone(memory_check.remembered("echo 'never run bd remember for logs'"))

    def test_hook_denies_logs_and_new_entries_over_budget(self):
        self.assertIn("per-run log", memory_check.hook_reason(
            'bd remember "survey-485f-w64: chars 7/8 fixture restored"', {}))
        full = {f"k{i}": "x" for i in range(memory_check.MAX_COUNT)}
        self.assertIn("over budget", memory_check.hook_reason('bd remember --key new "A lesson."', full))
        self.assertIsNone(memory_check.hook_reason('bd remember --key k1 "An updated lesson."', full))
        self.assertIsNone(memory_check.hook_reason('bd remember --key new "A lesson."', None))
        self.assertIsNone(memory_check.hook_reason("git status", {}))


if __name__ == "__main__":
    unittest.main()
