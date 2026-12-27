import argparse
import unittest

import claim_heartbeat


class OwnedTest(unittest.TestCase):
    def test_keeps_only_in_progress_claims_of_the_prefix(self):
        beads = [
            {'id': 'a', 'status': 'in_progress', 'assignee': 'survey-1-w2'},
            {'id': 'b', 'status': 'in_progress', 'assignee': 'implement-1-w2'},
            {'id': 'c', 'status': 'open', 'assignee': 'survey-1-w2'},
            {'id': 'd', 'status': 'in_progress', 'assignee': None},
        ]
        self.assertEqual(claim_heartbeat.owned(beads, 'survey-1-w'), [('a', 'survey-1-w2')])


class SecondsTest(unittest.TestCase):
    def test_reads_units_and_refuses_other_text(self):
        self.assertEqual(claim_heartbeat.seconds('3h'), 10800)
        self.assertEqual(claim_heartbeat.seconds('150s'), 150)
        with self.assertRaises(argparse.ArgumentTypeError):
            claim_heartbeat.seconds('3 hours')


if __name__ == '__main__':
    unittest.main()
