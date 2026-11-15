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


if __name__ == '__main__':
    unittest.main()
