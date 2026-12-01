#!/usr/bin/env python3
"""Verify how next_batch.py filters and groups ready Beads."""

import collections
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import next_batch  # noqa: E402


def bead(name, priority=2, **extra):
    return {'id': name, 'priority': priority, 'issue_type': 'task', 'title': name, **extra}


class NextBatch(unittest.TestCase):
    def test_parent_comes_from_the_dependency_before_the_dotted_id(self):
        linked = bead('k-abc', dependencies=[
            {'issue_id': 'k-abc', 'depends_on_id': 'k-epic', 'type': 'parent-child'},
            {'issue_id': 'k-abc', 'depends_on_id': 'k-other', 'type': 'blocks'}])
        self.assertEqual(next_batch.parent_of(linked), 'k-epic')
        self.assertEqual(next_batch.parent_of(bead('k-epic.3.1')), 'k-epic.3')
        self.assertEqual(next_batch.parent_of(bead('k-solo')), '')

    def test_each_mode_sees_its_own_beads_and_skips_epics_and_other_owners(self):
        ready = [bead('k-a.1'), bead('k-a', issue_type='epic'),
                 bead('k-a.2', labels=['survey-request']),
                 bead('k-a.3', assignee='implement-2'), bead('k-a.4', assignee='implement-1')]
        take = [b['id'] for b in next_batch.candidates(ready, 'implement', 'implement-1')]
        self.assertEqual(take, ['k-a.1', 'k-a.4'])
        observe = [b['id'] for b in next_batch.candidates(ready, 'survey', 'survey-1')]
        self.assertEqual(observe, ['k-a.2'])

    def test_a_scope_keeps_the_bead_and_its_descendants(self):
        ready = [bead('k-a.1'), bead('k-a.1.2'), bead('k-ab.1'), bead('k-b.1')]
        kept = [b['id'] for b in next_batch.candidates(ready, 'implement', '', scope='k-a')]
        self.assertEqual(kept, ['k-a.1', 'k-a.1.2'])

    def test_groups_order_by_priority_then_unsettled_rows_then_size(self):
        unsettled = collections.Counter({'k-b.1': 3})
        ready = [bead('k-a.1'), bead('k-a.2'), bead('k-b.1'), bead('k-c.1', priority=1),
                 bead('k-solo', priority=0)]
        grouped = next_batch.batches(ready, unsettled)
        self.assertEqual([parent for parent, _ in grouped], ['k-c', 'k-b', 'k-a', ''])

    def test_beads_in_a_group_order_by_priority_then_rows(self):
        unsettled = collections.Counter({'k-a.3': 2})
        ready = [bead('k-a.1'), bead('k-a.2', priority=1), bead('k-a.3')]
        (_, members), = next_batch.batches(ready, unsettled)
        self.assertEqual([b['id'] for b in members], ['k-a.2', 'k-a.3', 'k-a.1'])

    def test_only_unsettled_rows_count(self):
        rows = [{'bead': 'k-a', 'status': 'different', 'reason_class': 'needs-fix'},
                {'bead': 'k-a', 'status': 'matched'}, {'bead': 'k-a', 'status': 'excluded'},
                {'bead': 'k-a', 'status': 'different', 'reason_class': 'intentional'}, {'status': 'missing'}]
        self.assertEqual(next_batch.unsettled_rows(rows), {'k-a': 1})

    def test_open_gaps_group_by_fixture_and_order_by_priority_then_reachability(self):
        def gap(name, group, priority=3, provider='reachable', owner='k-a.1', state='open'):
            return {'family': 'f', 'scenario': name, 'state': state, 'priority': priority, 'owner_bead': owner,
                    'triage': {'fixture_group': group, 'provider': provider}}
        gaps = [gap('closed', 'solo', state='scored'),
                gap('blocked', 'blocked', provider='no-provider'),
                gap('easy', 'solo'), gap('easier', 'solo', provider='client-local'),
                gap('staged', 'staged', provider='reachable-with-staging'),
                gap('urgent', 'urgent', priority=1, provider='no-provider'),
                gap('elsewhere', 'other', owner='k-b.1')]
        grouped = next_batch.gap_batches(gaps)
        self.assertEqual([name for name, _ in grouped], ['urgent', 'solo', 'other', 'staged', 'blocked'])
        self.assertEqual([g['scenario'] for g in grouped[1][1]], ['easy', 'easier'])
        scoped = next_batch.gap_batches(gaps, 'k-b')
        self.assertEqual([name for name, _ in scoped], ['other'])


if __name__ == '__main__':
    unittest.main()
