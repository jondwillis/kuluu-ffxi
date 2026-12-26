#!/usr/bin/env python3
"""Verify how bead_coverage.py links open Beads to the scorecard and names their kind."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bead_coverage  # noqa: E402


def bead(name, title='x', kind='task', labels=(), status='open'):
    return {'id': name, 'title': title, 'issue_type': kind, 'labels': list(labels), 'status': status}


def row(name, status, reason_class=None, reason=''):
    return {'family': 'f', 'scenario': f'{name} {status}', 'status': status, 'reason_class': reason_class, 'bead': name,
            'reason': reason, 'evidence': ''}


class BeadCoverage(unittest.TestCase):
    def test_link_is_the_strongest_tie_to_a_row_or_gap(self):
        rows = [row('kuluu-next-a', 'matched'), row('kuluu-next-a', 'different', 'needs-fix'),
                row('kuluu-next-b', 'different', 'intentional', 'see kuluu-next-c.1, then stop'),
                row(None, 'unverified')]
        gaps = [{'family': 'f', 'scenario': 'g', 'state': 'open', 'owner_bead': 'kuluu-next-g'},
                {'family': 'f', 'scenario': 'h', 'state': 'scored 2026-12-05', 'owner_bead': 'kuluu-next-h'}]
        names = ['a', 'b', 'c', 'c.1', 'g', 'h']
        found = bead_coverage.coverage([bead(f'kuluu-next-{name}') for name in names], rows, gaps)
        self.assertEqual([found[f'kuluu-next-{name}']['link'] for name in names],
                         ['open', 'settled', 'none', 'cited', 'open', 'settled'])

    def test_closed_beads_are_left_out(self):
        self.assertEqual(bead_coverage.coverage([bead('kuluu-next-a', status='closed')], [], []), {})

    def test_kind_comes_from_type_labels_and_title(self):
        cases = [
            (bead('a', 'Combat', 'epic', ['needs-fix']), 'epic'),
            (bead('a', 'Trial: harness pair', 'task', ['lock-fixture']), 'question'),
            (bead('a', 'Shop drops the target', 'bug', ['harness']), 'support'),
            (bead('a', 'Harness: observe the fog'), 'support'),
            (bead('a', 'Extract the camera policy'), 'support'),
            (bead('a', 'Shop drops the target', 'bug'), 'change'),
            (bead('a', 'Observe the fog', 'task', ['needs-fix']), 'change'),
            (bead('a', 'Fog', 'task', ['survey-request']), 'question'),
            (bead('a', 'Observe the fog'), 'question'),
            (bead('a', 'Restore icon plates'), 'other'),
        ]
        for record, kind in cases:
            with self.subTest(record['title'], labels=record['labels']):
                self.assertEqual(bead_coverage.kind_of(record), kind)

    def test_uncounted_keeps_behaviour_without_an_open_row(self):
        found = {'a': {'kind': 'change', 'link': 'open'}, 'b': {'kind': 'change', 'link': 'settled'},
                 'c': {'kind': 'question', 'link': 'none'}, 'd': {'kind': 'support', 'link': 'none'}}
        self.assertEqual(bead_coverage.uncounted(found), ['b', 'c'])


if __name__ == '__main__':
    unittest.main()
