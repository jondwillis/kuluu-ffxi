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


class StaleClaims(unittest.TestCase):
    CUTOFF = hygiene.parse_time("2026-12-20T00:00:00Z")

    def claim(self, status, assignee, updated="2026-12-01T00:00:00Z"):
        return {"id": "k-a", "status": status, "assignee": assignee, "updated_at": updated, "title": "t"}

    def stale(self, *args, **kwargs):
        return hygiene.is_stale_claim(self.claim(*args, **kwargs), {"implement-1"}, self.CUTOFF)

    def test_an_open_bead_with_a_dead_assignee_is_a_stale_claim(self):
        self.assertTrue(self.stale("open", "survey-gone"))
        self.assertTrue(self.stale("in_progress", "survey-gone"))
        self.assertTrue(self.stale("in_progress", None))

    def test_unassigned_open_beads_live_owners_and_recent_updates_are_kept(self):
        self.assertFalse(self.stale("open", None))
        self.assertFalse(self.stale("open", ""))
        self.assertFalse(self.stale("open", "implement-1"))
        self.assertFalse(self.stale("in_progress", "implement-1"))
        self.assertFalse(self.stale("open", "survey-gone", updated="2026-12-21T00:00:00Z"))

    def test_an_open_bead_keeps_its_status_and_the_write_is_guarded_on_the_old_assignee(self):
        (command,) = hygiene.release_commands(self.claim("open", "survey-gone"))
        self.assertEqual(command[:7], ["bd", "update", "k-a", "--if-assignee", "survey-gone", "--assignee", ""])
        self.assertNotIn("--status", command)
        self.assertIn("survey-gone", command[-1])
        reset, note = hygiene.release_commands(self.claim("in_progress", "survey-gone"))
        self.assertEqual(reset, ["bd", "update", "k-a", "--status", "open", "--assignee", "", "--force"])
        self.assertEqual(note[:3], ["bd", "note", "k-a"])


if __name__ == "__main__":
    unittest.main()
