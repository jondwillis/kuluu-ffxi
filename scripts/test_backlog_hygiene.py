#!/usr/bin/env python3
"""Verify which acceptance wording backlog_hygiene.py reports as a closure conflict."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import backlog_hygiene as hygiene  # noqa: E402


def conflict(text):
    return hygiene.closure_conflict({"acceptance_criteria": text})


class ClosureText(unittest.TestCase):
    def test_closure_that_waits_for_a_paired_run_is_reported(self):
        self.assertTrue(conflict("Do not close until current paired frames match."))
        self.assertTrue(conflict("Close only after those checks and the fresh paired trial."))
        self.assertTrue(conflict("Never close this before the re-trial of both rows."))

    def test_the_closure_rule_and_plain_scoring_text_are_not_reported(self):
        self.assertIsNone(conflict("Close after targeted tests and a current Kuluu check; re-trial scores the rows."))
        self.assertIsNone(conflict("Close only after the tests pass. The paired scenario is the Moozo-Koozo menu."))
        self.assertIsNone(conflict("Paired run of the scenario: identical menu rows."))
        self.assertIsNone(hygiene.closure_conflict({}))


class Blockers(unittest.TestCase):
    def test_only_blocks_links_of_the_bead_itself_count(self):
        issue = {"id": "k-a", "dependencies": [
            {"issue_id": "k-a", "depends_on_id": "k-b", "type": "blocks"},
            {"issue_id": "k-a", "depends_on_id": "k-epic", "type": "parent-child"},
            {"issue_id": "k-a", "depends_on_id": "k-c", "type": "relates-to"},
            {"issue_id": "k-z", "depends_on_id": "k-a", "type": "blocks"}]}
        self.assertEqual(hygiene.blockers_of(issue), ["k-b"])
        self.assertEqual(hygiene.blockers_of({"id": "k-a"}), [])


if __name__ == "__main__":
    unittest.main()
