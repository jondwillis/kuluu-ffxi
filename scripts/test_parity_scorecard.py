#!/usr/bin/env python3
import runpy
from pathlib import Path
import unittest

SCORECARD = runpy.run_path(str(Path(__file__).with_name('parity_scorecard.py')))


def row(**extra):
    return {'family': 'f', 'scenario': 's', 'status': 'matched', 'evidence': 'e', **extra}


class IdentityTests(unittest.TestCase):
    def test_rows_without_identity_count_as_unrecorded(self):
        doc = {'identities': {'november': {}}, 'rows': [row(identity='november'), row()]}
        self.assertEqual(SCORECARD['identity_mix'](doc), {'november': 1, 'unrecorded': 1})
        self.assertEqual(SCORECARD['validate'](doc), [])

    def test_an_identity_must_be_declared(self):
        doc = {'identities': {'november': {}}, 'rows': [row(identity='december')]}
        self.assertEqual(len(SCORECARD['validate'](doc)), 1)


class ReasonClassTests(unittest.TestCase):
    def different(self, **extra):
        return row(**{'status': 'different', 'bead': 'b', 'reason': 'r', **extra})

    def test_a_different_row_needs_a_reason_class(self):
        doc = {'rows': [self.different()]}
        self.assertEqual(len(SCORECARD['validate'](doc)), 1)

    def test_intentional_needs_an_intent_and_no_bead(self):
        bare = {'rows': [self.different(reason_class='intentional')]}
        self.assertEqual(len(SCORECARD['validate'](bare)), 1)
        tagged = row(status='different', reason='r', reason_class='intentional', intent='port-addition')
        self.assertEqual(SCORECARD['validate']({'rows': [tagged]}), [])
        self.assertTrue(SCORECARD['settled'](tagged))

    def test_intent_belongs_only_to_intentional_rows(self):
        doc = {'rows': [self.different(reason_class='needs-fix', intent='port-addition')]}
        self.assertEqual(len(SCORECARD['validate'](doc)), 1)

    def test_rows_with_a_closed_owner_form_the_retrial_queue(self):
        rows = [self.different(reason_class='needs-fix'),
                self.different(reason_class='needs-fix', bead='gone'),
                self.different(reason_class='needs-fix', bead='open')]
        queue, unknown = SCORECARD['retrial_queue'](rows, {'b': 'closed', 'open': 'open'})
        self.assertEqual([r['bead'] for r in queue], ['b'])
        self.assertEqual([r['bead'] for r in unknown], ['gone'])


if __name__ == '__main__':
    unittest.main()
