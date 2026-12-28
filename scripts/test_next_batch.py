#!/usr/bin/env python3
"""Verify how next_batch.py filters and groups ready Beads."""

import collections
import contextlib
import io
from pathlib import Path
import subprocess
import sys
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import next_batch  # noqa: E402


def bead(name, priority=2, **extra):
    return {'id': name, 'priority': priority, 'issue_type': 'task', 'title': name, **extra}


class NextBatch(unittest.TestCase):
    def test_recorded_check_reads_the_newest_build_and_next_check_lines(self):
        notes = 'Build: build/old\nfoo\nBuild: build/a/target\nNext check: python3 scripts/pair_drive.py x'
        self.assertEqual(next_batch.recorded_check({'notes': notes}),
                         ['Build: build/a/target', 'Next check: python3 scripts/pair_drive.py x'])
        self.assertEqual(next_batch.recorded_check({'notes': 'none'}), [])
        self.assertEqual(next_batch.recorded_check(None), [])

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
        self.assertEqual(take, ['k-a.1', 'k-a.2', 'k-a.4'])
        self.assertEqual(next_batch.shown_title(ready[2]), '[observe] k-a.2')
        self.assertEqual(next_batch.shown_title(ready[0]), 'k-a.1')
        observe = [b['id'] for b in next_batch.candidates(ready, 'survey', 'survey-1')]
        self.assertEqual(observe, ['k-a.2'])

    def test_beads_with_two_recent_dispatches_are_held_unless_labelled(self):
        counts = collections.Counter({'f6s0.1': 2, 'f6s0.2': 3, 'f6s0.3': 1})
        kept = [bead('kuluu-next-f6s0.1'), bead('kuluu-next-f6s0.2', labels=['measurable-question']),
                bead('kuluu-next-f6s0.3'), bead('kuluu-next-zzzz')]
        free, held = next_batch.split_held(kept, counts)
        self.assertEqual([b['id'] for b in free], ['kuluu-next-f6s0.2', 'kuluu-next-f6s0.3', 'kuluu-next-zzzz'])
        self.assertEqual([(b['id'], n) for b, n in held], [('kuluu-next-f6s0.1', 2)])
        free, held = next_batch.split_held(kept, counts, landed={'kuluu-next-f6s0.1'})
        self.assertEqual(held, [])

    def test_dispatch_counts_read_recent_workers_and_fail_open(self):
        import json
        import tempfile
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, 'h.state.json').write_text(json.dumps({'agents': {
                'a': {'ids': ['x1'], 'at': 400000, 'type': 'kuluu-worker'},
                'b': {'ids': ['x1', 'y2'], 'at': 400000, 'type': 'kuluu-worker'},
                'r': {'ids': ['x1'], 'at': 400000, 'type': 'general-purpose'}, 'old': {'ids': ['x1'], 'at': 400000},
                'c': {'ids': ['x1'], 'at': 1, 'type': 'kuluu-worker'}}}))
            Path(folder, 'bad.state.json').write_text('{')
            counts = next_batch.dispatch_counts(now=400000 + 86400, directory=folder)
            self.assertEqual(dict(counts), {'x1': 2, 'y2': 1})
        self.assertEqual(dict(next_batch.dispatch_counts(directory='/nonexistent/none')), {})

    def test_a_scope_keeps_the_bead_and_its_descendants(self):
        ready = [bead('k-a.1'), bead('k-a.1.2'), bead('k-ab.1'), bead('k-b.1')]
        kept = [b['id'] for b in next_batch.candidates(ready, 'implement', '', scope='k-a')]
        self.assertEqual(kept, ['k-a.1', 'k-a.1.2'])

    def test_groups_with_unsettled_rows_come_first_then_priority_then_size(self):
        unsettled = collections.Counter({'k-b.1': 3})
        ready = [bead('k-a.1'), bead('k-a.2'), bead('k-b.1'), bead('k-c.1', priority=1),
                 bead('k-solo', priority=0)]
        grouped = next_batch.batches(ready, unsettled)
        self.assertEqual([parent for parent, _ in grouped], ['k-b', 'k-c', 'k-a', ''])

    def test_a_group_ranks_by_the_priority_of_the_beads_that_own_rows(self):
        unsettled = collections.Counter({'k-a.2': 1, 'k-b.1': 1, 'k-solo': 1})
        ready = [bead('k-a.1', priority=0), bead('k-a.2', priority=3), bead('k-b.1'), bead('k-solo', priority=0),
                 bead('k-c.1', priority=0)]
        grouped = next_batch.batches(ready, unsettled)
        self.assertEqual([parent for parent, _ in grouped], ['k-b', 'k-a', '', 'k-c'])

    def test_rows_without_an_open_owner_are_listed(self):
        rows = [{'bead': name, 'status': status, 'family': 'map', 'scenario': f'row of {name}'} for name, status in (
            ('k-closed', 'different'), ('k-open', 'different'), ('k-gone', 'missing'), ('k-closed', 'matched'))]
        rows.append({'status': 'unverified', 'family': 'map', 'scenario': 'row of nobody'})
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            next_batch.print_ownerless(rows, {'k-closed': 'closed', 'k-open': 'open'}, 2)
        text = out.getvalue()
        self.assertIn('without an open owner: 3', text)
        self.assertIn('row of k-closed', text)
        self.assertIn('row of k-gone', text)
        self.assertNotIn('row of k-open', text)
        self.assertIn('... 1 more', text)

    def test_a_group_that_another_session_works_comes_after_the_free_groups(self):
        unsettled = collections.Counter({'k-b.1': 3})
        ready = [bead('k-a.1'), bead('k-b.1'), bead('k-c.1', priority=1), bead('k-solo', priority=0)]
        grouped = next_batch.batches(ready, unsettled, busy={'k-c': {'implement-2'}})
        self.assertEqual([parent for parent, _ in grouped], ['k-b', 'k-a', '', 'k-c'])

    def test_busy_parents_skip_own_workers_and_stale_and_free_claims(self):
        def claim(name, holder, status='in_progress'):
            return bead(name, assignee=holder, status=status, updated_at='2026-12-11T00:00:00Z')
        records = {r['id']: r for r in [
            claim('k-a.1', 'implement-2-i4'), claim('k-b.1', 'implement-1'), claim('k-c.1', 'implement-1-i2'),
            claim('k-d.1', 'implement-3'), claim('k-e.1', 'implement-2', status='open'), claim('k-solo', 'implement-2')]}
        live = {'implement-2-i4', 'implement-1'}
        with mock.patch.object(next_batch.census_wait, 'claim_state',
                               side_effect=lambda record, actor, live: (
                                   'free' if record['status'] != 'in_progress' else
                                   'mine' if record['assignee'] == actor else
                                   'held' if record['assignee'] in live else 'stale')):
            busy = next_batch.busy_parents(records, 'implement-1', live)
        self.assertEqual(busy, {'k-a': {'implement-2-i4'}})

    def test_beads_that_own_rows_lead_their_group_then_priority_orders(self):
        unsettled = collections.Counter({'k-a.3': 2})
        ready = [bead('k-a.1'), bead('k-a.2', priority=1), bead('k-a.3')]
        (_, members), = next_batch.batches(ready, unsettled)
        self.assertEqual([b['id'] for b in members], ['k-a.3', 'k-a.2', 'k-a.1'])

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
        reachable, _, _ = next_batch.split_gaps(gaps)
        grouped = next_batch.gap_batches(reachable)
        self.assertEqual([name for name, _ in grouped], ['urgent', 'solo', 'other', 'staged', 'blocked'])
        self.assertEqual([g['scenario'] for g in grouped[1][1]], ['easy', 'easier'])
        scoped, _, _ = next_batch.split_gaps(gaps, 'k-b')
        self.assertEqual([name for name, _ in next_batch.gap_batches(scoped)], ['other'])

    def test_residual_gaps_come_first_and_waiting_or_held_gaps_leave_the_groups(self):
        def gap(name, group, owner='k-a.1', **extra):
            return {'family': 'f', 'scenario': name, 'state': 'open', 'priority': 3, 'owner_bead': owner,
                    'triage': {'fixture_group': group, 'provider': 'reachable'}, **extra}
        gaps = [gap('plain', 'mixed'), gap('waits', 'mixed', needs='k-tool'),
                gap('branch', 'mixed', residual_of='f: parent'), gap('built', 'mixed', needs='k-done', priority='P3'),
                gap('stuck', 'stuck', needs='k-tool'), gap('whole', 'whole'),
                gap('theirs', 'whole', owner='k-held'), gap('mine', 'whole', owner='k-mine')]
        records = {'k-tool': {'status': 'open'}, 'k-done': {'status': 'closed'},
                   'k-held': {'status': 'in_progress', 'assignee': 'survey-2'},
                   'k-mine': {'status': 'in_progress', 'assignee': 'survey-1'}}
        reachable, blocked, held = next_batch.split_gaps(gaps, records=records, actor='survey-1')
        self.assertEqual([g['scenario'] for g in blocked], ['waits', 'stuck'])
        self.assertEqual([g['scenario'] for g in held], ['theirs'])
        grouped = next_batch.gap_batches(reachable)
        self.assertEqual([name for name, _ in grouped], ['mixed', 'whole'])
        self.assertEqual([g['scenario'] for g in grouped[0][1]], ['branch', 'built', 'plain'])
        self.assertEqual(next_batch.gap_tag(gaps[2]), '[residual] ')
        self.assertEqual(next_batch.gap_tag(gaps[0]), '')
        closed = {gaps[0]['owner_bead']: {'status': 'closed'}}
        self.assertEqual(next_batch.gap_tag(gaps[0], closed), '[owner closed] ')

    def test_resources_list_the_open_beads_that_gaps_wait_for(self):
        def gap(name, **extra):
            return {'family': 'f', 'scenario': name, 'state': 'partial: one branch', 'owner_bead': 'k-a.1', **extra}
        gaps = [gap('a', needs='k-pad'), gap('b', needs='k-crowd'), gap('c', needs='k-crowd'),
                gap('d', needs='k-done'), gap('e'), gap('f', needs='k-crowd', state='scored')]
        found = next_batch.needed_resources(gaps, states={'k-pad': 'open', 'k-crowd': 'in_progress', 'k-done': 'closed'})
        self.assertEqual([(name, [g['scenario'] for g in members]) for name, members in found],
                         [('k-crowd', ['b', 'c']), ('k-pad', ['a'])])

    def test_priority_reads_numbers_and_the_older_p_form(self):
        self.assertEqual([next_batch.gap_priority({'priority': value}) for value in (2, '1', 'P3', None, 'high')],
                         [2, 1, 3, 4, 4])

    def test_lock_bundles_leave_the_normal_groups_and_take_their_children(self):
        ready = [bead('k-b', labels=['lock-bundle']), bead('k-b.1'), bead('k-b.2', priority=1),
                 bead('k-x.1'), bead('k-c', labels=['lock-bundle'], priority=1)]
        kept = [b['id'] for b in next_batch.candidates(ready, 'implement', '')]
        self.assertEqual(kept, ['k-x.1'])
        self.assertEqual(next_batch.candidates(ready, 'survey', ''), [])

    def test_bundles_sort_by_priority_then_ready_scenarios(self):
        ready = [bead('k-a', labels=['lock-bundle']), bead('k-a.1'),
                 bead('k-b', labels=['lock-bundle']), bead('k-b.1'), bead('k-b.2', priority=1),
                 bead('k-c', labels=['lock-bundle'], priority=1),
                 bead('k-d', labels=['lock-bundle'], assignee='other')]
        found = next_batch.lock_bundles(ready, 'me')
        self.assertEqual([b['id'] for b, _ in found], ['k-c', 'k-b', 'k-a'])
        self.assertEqual([c['id'] for c in found[1][1]], ['k-b.2', 'k-b.1'])
        self.assertEqual([b['id'] for b, _ in next_batch.lock_bundles(ready, 'me', 'k-a')], ['k-a'])

    def test_bundles_take_tracked_beads_that_keep_their_parent(self):
        tracks = [{'issue_id': 'k-n', 'depends_on_id': 'k-x.1', 'type': 'tracks'}]
        ready = [bead('k-n', labels=['lock-bundle'], dependencies=tracks), bead('k-x.1'), bead('k-x.2')]
        self.assertEqual([b['id'] for b in next_batch.candidates(ready, 'implement', '')], ['k-x.2'])
        found = next_batch.lock_bundles(ready, 'me')
        self.assertEqual([(b['id'], [m['id'] for m in members]) for b, members in found], [('k-n', ['k-x.1'])])

    def test_a_bundle_that_met_its_acceptance_is_not_offered_again(self):
        ready = [bead('k-a', labels=['lock-bundle']), bead('k-a.1'), bead('k-b', labels=['lock-bundle']), bead('k-b.1')]
        found = next_batch.lock_bundles(ready, 'me', finished={'k-a'})
        self.assertEqual([b['id'] for b, _ in found], ['k-b'])

    def test_a_finished_bundle_that_stays_open_is_listed_with_the_beads_it_hides(self):
        tracks = [{'issue_id': 'k-a', 'depends_on_id': 'k-x.1', 'type': 'tracks'},
                  {'issue_id': 'k-a', 'depends_on_id': 'k-closed', 'type': 'tracks'}]
        ready = [bead('k-a', labels=['lock-bundle'], dependencies=tracks), bead('k-a.1'), bead('k-x.1'), bead('k-x.2'),
                 bead('k-b', labels=['lock-bundle']), bead('k-b.1'), bead('k-c', labels=['lock-bundle'])]
        self.assertEqual([b['id'] for b in next_batch.candidates(ready, 'implement', '')], ['k-x.2'])
        found = next_batch.finished_bundles(ready, {'k-a', 'k-c', 'k-not-ready'})
        self.assertEqual([(b['id'], count) for b, count in found], [('k-a', 2), ('k-c', 0)])
        self.assertEqual(next_batch.finished_bundles(ready, {'k-a'}, 'k-b'), [])
        self.assertEqual(next_batch.finished_bundles(ready, set()), [])

    def test_implementation_blockers_rank_by_gaps_opened(self):
        records = {'k-bug1': {'status': 'open', 'issue_type': 'bug'}, 'k-bug2': {'status': 'open', 'issue_type': 'bug'},
                   'k-tool': {'status': 'open', 'issue_type': 'task', 'labels': ['harness']}}
        def gap(name, needs):
            return {'family': 'f', 'scenario': name, 'state': 'open', 'owner_bead': 'k-a.1', 'needs': needs}
        gaps = [gap('a', 'k-bug1'), gap('b', 'k-bug2'), gap('c', 'k-bug2'), gap('d', 'k-tool'), gap('e', 'k-gone')]
        found = next_batch.implementation_blockers(gaps, records)
        self.assertEqual([(name, len(members)) for name, members in found], [('k-bug2', 2), ('k-bug1', 1)])

    def test_lock_text_reports_holder_and_queue(self):
        self.assertEqual(next_batch.lock_text(None), 'holder unknown')
        self.assertEqual(next_batch.lock_text(({}, 0)), 'free')
        self.assertEqual(next_batch.lock_text(({}, 1)), 'free, 1 waiting')
        self.assertEqual(next_batch.lock_text(({'owner': 'w1'}, 0)), 'held by w1')
        self.assertEqual(next_batch.lock_text(({'owner': 'w1'}, 2)), 'held by w1, 2 waiting')

    def test_lock_state_reads_the_lease_list(self):
        def fake(stdout, code=0):
            return lambda *a, **k: subprocess.CompletedProcess(a, code, stdout, '')
        with mock.patch.object(subprocess, 'run', fake('{"server:lock": {"owner": "w1"}, "queue:server:lock:w2": {"owner": "w2"}}')):
            self.assertEqual(next_batch.lock_state(), ({'owner': 'w1'}, 1))
        with mock.patch.object(subprocess, 'run', fake('{}')):
            self.assertEqual(next_batch.lock_state(), ({}, 0))
        with mock.patch.object(subprocess, 'run', fake('', 1)):
            self.assertIsNone(next_batch.lock_state())
        with mock.patch.object(subprocess, 'run', fake('not json')):
            self.assertIsNone(next_batch.lock_state())

    def test_survey_prints_the_bundle_group(self):
        ready = [bead('k-b', labels=['lock-bundle'], title='Vana 16:00 Selbina'), bead('k-b.1'),
                 bead('k-idle', labels=['lock-bundle'], title='nothing left')]
        records = {b['id']: {**b, 'status': 'open'} for b in ready}
        gaps = [{'family': 'f', 'scenario': 's', 'state': 'open', 'owner_bead': 'k-b.1', 'bundle': 'k-b'}]
        out = io.StringIO()
        with mock.patch.object(next_batch, 'ready_beads', return_value=ready), \
                mock.patch.object(next_batch.scorecard, 'bead_records', return_value=records), \
                mock.patch.object(next_batch.census_gaps_store, 'load_gaps', return_value=gaps), \
                mock.patch.object(next_batch.census_wait, 'live_lease_owners', return_value=set()), \
                mock.patch.object(next_batch, 'lock_state', return_value=({'owner': 'w1'}, 1)), \
                mock.patch.object(next_batch, 'capacity_line', return_value='Capacity: 2 free paired slots'), \
                contextlib.redirect_stdout(out):
            next_batch.main(['--mode', 'survey'])
        text = out.getvalue()
        self.assertIn('Lock bundles: 1 ready', text)
        self.assertIn('fallback server:lock (held by w1, 1 waiting)', text)
        self.assertIn('Bundle k-b: 1 open gaps, 1 ready member Beads', text)
        self.assertNotIn('Bundle k-idle', text)
        self.assertIn('1 ready bundles have no open, unblocked gap', text)
        self.assertIn('k-b.1', text)
        self.assertIn('Reachable open census gaps:', text)

    def test_implement_lists_the_recorded_build_and_next_check_of_a_landed_bead(self):
        notes = 'Build: build/w1/target\nNext check: python3 scripts/pair_drive.py x'
        records = {'k-landed': {'id': 'k-landed', 'status': 'open', 'title': 'landed fix', 'notes': notes}}
        landed = [{'id': 'k-bare', 'commit': 'def5678', 'rows': 0, 'assignee': '', 'title': 'no row'}, {'id': 'k-landed', 'commit': 'abc1234', 'rows': 2, 'assignee': '', 'title': 'landed fix'}]
        out = io.StringIO()
        with mock.patch.object(next_batch, 'ready_beads', return_value=[]), \
                mock.patch.object(next_batch, 'blocked_beads', return_value=[]), \
                mock.patch.object(next_batch, 'open_survey_requests', return_value=[]), \
                mock.patch.object(next_batch.scorecard, 'bead_records', return_value=records), \
                mock.patch.object(next_batch.scorecard, 'cited_beads', return_value={}), \
                mock.patch.object(next_batch.scorecard, 'landed_queue', return_value=landed), \
                mock.patch.object(next_batch.census_gaps_store, 'load_gaps', return_value=[]), \
                mock.patch.object(next_batch.census_wait, 'live_lease_owners', return_value=set()), \
                mock.patch.object(next_batch, 'capacity_line', return_value='Capacity: 2 free paired slots'), \
                contextlib.redirect_stdout(out):
            next_batch.main(['--mode', 'implement'])
        lines = out.getvalue().splitlines()
        at = next(i for i, line in enumerate(lines) if 'k-landed' in line)
        self.assertEqual([line.strip() for line in lines[at + 1:at + 3]],
                         ['Build: build/w1/target', 'Next check: python3 scripts/pair_drive.py x'])
        self.assertLess(at, next(i for i, line in enumerate(lines) if 'Triage:' in line))
        self.assertTrue(any('2 rows on 1 open Beads; 1 more landed Beads have no row' in line for line in lines))


class SurveyDue(unittest.TestCase):
    AUDIT = {'identity': {'reference_commit': 'abc'},
             'surfaces': {'layout-names': {'candidates': [
                 {'label': 'menu1', 'disposition': 'alias', 'binding': []},
                 {'label': 'menu2', 'disposition': 'observed', 'binding': ['witness']},
                 {'label': 'menu3', 'disposition': 'excluded', 'binding': []}]}}}

    def triggers(self, rows=(), gaps=(), records=None, audit=None, pin='abc'):
        found = next_batch.survey_triggers(list(rows), list(gaps), records or {}, audit or self.AUDIT, pin, 'me', set())
        return {label: count for count, label, _ in found}

    def test_each_gate_counts_only_work_that_a_survey_run_can_do(self):
        records = {'k-fix': {'id': 'k-fix', 'status': 'open', 'issue_type': 'bug', 'title': 'Kuluu: draw the glow'},
                   'k-tool': {'id': 'k-tool', 'status': 'open', 'issue_type': 'task', 'labels': ['harness'],
                              'title': 'Fixture for two actors'}}
        gaps = [{'family': 'f', 'scenario': 'free', 'state': 'open'},
                {'family': 'f', 'scenario': 'tool', 'state': 'open', 'needs': 'k-tool'},
                {'family': 'f', 'scenario': 'fix', 'state': 'open', 'needs': 'k-fix'},
                {'family': 'f', 'scenario': 'done', 'state': 'scored 2026-12-01'}]
        rows = [{'family': 'f', 'scenario': 'a', 'status': 'unverified'},
                {'family': 'f', 'scenario': 'b', 'status': 'different', 'reason_class': 'undecided'},
                {'family': 'f', 'scenario': 'c', 'status': 'missing', 'reason_class': 'needs-fix'},
                {'family': 'f', 'scenario': 'd', 'status': 'matched'}]
        counts = self.triggers(rows, gaps, records, pin='def')
        self.assertEqual(counts['reachable open census gaps'], 1)
        self.assertEqual(counts['open census gaps that wait for a survey tool or fixture'], 1)
        self.assertEqual(counts['unverified scorecard rows'], 1)
        self.assertEqual(counts['rows with an undecided reason class'], 1)
        self.assertEqual(counts['needs-fix rows that fail the handoff contract'], 1)
        self.assertEqual(counts['layout names with no reference witness'], 1)
        self.assertEqual(counts['reference pin newer than the discovery audit'], 1)
        self.assertEqual(counts['behaviour Beads with no open row or gap'], 0)
        self.assertEqual(self.triggers(rows, [], records)['behaviour Beads with no open row or gap'], 1)

    def test_no_survey_is_due_when_every_gate_is_clear(self):
        audit = {'identity': {'reference_commit': 'abc'}, 'surfaces': {'layout-names': {'candidates': []}}}
        rows = [{'family': 'f', 'scenario': 'd', 'status': 'matched'}]
        found = next_batch.survey_triggers(rows, [], {}, audit, 'abc')
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertFalse(next_batch.print_survey_due(found))
        self.assertIn('Survey due: no', out.getvalue())
        self.assertTrue(all(count == 0 for count, _, _ in found))

    def test_the_due_view_exits_10_only_when_a_trigger_is_above_zero(self):
        for found, status in (([(0, 'a', 'x')], 0), ([(0, 'a', 'x'), (3, 'b', 'y')], next_batch.SURVEY_DUE_EXIT)):
            with mock.patch.object(next_batch, 'survey_triggers', return_value=found), \
                    mock.patch.object(next_batch.scorecard, 'bead_records', return_value={}), \
                    mock.patch.object(next_batch.census_gaps_store, 'load_gaps', return_value=[]), \
                    mock.patch.object(next_batch.census_wait, 'live_lease_owners', return_value=set()), \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(next_batch.main(['--mode', 'survey', '--due']), status)


class Claims(unittest.TestCase):
    def test_an_expired_claim_without_a_live_lease_does_not_hold_a_gap(self):
        import census_wait
        now = census_wait.parse_time('2026-12-07T12:00:00Z')
        expired = {'status': 'in_progress', 'assignee': 'w1', 'lease_expires_at': '2026-12-07T11:00:00Z'}
        live = {'status': 'in_progress', 'assignee': 'w1', 'lease_expires_at': '2026-12-07T13:00:00Z'}
        quiet = {'status': 'in_progress', 'assignee': 'w1', 'updated_at': '2026-12-05T00:00:00Z'}
        self.assertEqual(census_wait.claim_state(expired, 'me', set(), now), 'stale')
        self.assertEqual(census_wait.claim_state(expired, 'me', {'w1'}, now), 'held')
        self.assertEqual(census_wait.claim_state(expired, 'me', None, now), 'held')
        self.assertEqual(census_wait.claim_state(live, 'me', set(), now), 'held')
        self.assertEqual(census_wait.claim_state(quiet, 'me', set(), now), 'stale')
        self.assertEqual(census_wait.claim_state(expired, 'w1', set(), now), 'mine')

    def test_both_scripts_count_a_held_gap_the_same_way(self):
        import census_wait
        gap = {'family': 'f', 'scenario': 's', 'state': 'open', 'owner_bead': 'k-a'}
        records = {'k-a': {'status': 'in_progress', 'assignee': 'other', 'lease_expires_at': '2999-01-01T00:00:00Z'}}
        self.assertEqual(census_wait.wait_class(gap, records, {}, 'me', set()), 'held')
        _, _, held = next_batch.split_gaps([gap], records=records, actor='me', live=set())
        self.assertEqual(len(held), 1)


if __name__ == '__main__':
    unittest.main()
