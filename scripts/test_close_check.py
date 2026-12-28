#!/usr/bin/env python3
"""Verify which rows close_check.py reports before a Bead closes."""

import contextlib
import io
import unittest
from unittest import mock

import close_check


def row(scenario, status='different', **extra):
    return {'family': 'f', 'scenario': scenario, 'status': status, 'evidence': 'e', **extra}


class CloseCheck(unittest.TestCase):
    ROWS = [row('own', bead='k-1'), row('scored', 'matched', bead='k-1'), row('other', bead='k-2'),
            row('last fix', bead='k-epic', needs=['k-1']), row('one fix left', bead='k-epic', needs=['k-1', 'k-2']),
            row('queued before', bead='k-old')]
    STATES = {'k-1': 'open', 'k-2': 'open', 'k-3': 'open', 'k-epic': 'open', 'k-old': 'closed'}

    def names(self, *closing):
        return [r['scenario'] for r in close_check.stranded(self.ROWS, self.STATES, set(closing))]

    def test_only_rows_that_the_named_beads_strand_are_listed(self):
        self.assertEqual(self.names('k-1'), ['own', 'last fix'])
        self.assertEqual(self.names('k-3'), [])

    def test_beads_that_close_together_are_checked_together(self):
        self.assertEqual(self.names('k-1', 'k-2'), ['own', 'other', 'last fix', 'one fix left'])

    def test_the_exit_code_tells_stranded_unknown_and_clear_apart(self):
        with mock.patch.object(close_check.parity_scorecard, 'bead_states', return_value=self.STATES), \
                mock.patch.object(close_check.scorecard_store, 'load_rows', return_value=self.ROWS), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual([close_check.main([name]) for name in ('k-1', 'k-3', 'k-none')], [1, 0, 2])


if __name__ == '__main__':
    unittest.main()
