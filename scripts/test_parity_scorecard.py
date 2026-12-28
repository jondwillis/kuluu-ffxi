#!/usr/bin/env python3
import contextlib
import io
import json
import runpy
from pathlib import Path
import tempfile
import unittest

SCORECARD = runpy.run_path(str(Path(__file__).with_name('parity_scorecard.py')))


def row(**extra):
    return {'family': 'f', 'scenario': 's', 'status': 'matched', 'evidence': 'e', 'identity_pending': 'b', **extra}


class IdentityTests(unittest.TestCase):
    def test_rows_without_identity_count_as_unrecorded(self):
        doc = {'identities': {'november': {}}, 'rows': [row(identity='november'), row()]}
        self.assertEqual(SCORECARD['identity_mix'](doc), {'november': 1, 'unrecorded': 1})
        self.assertEqual(SCORECARD['validate'](doc), [])

    def test_a_row_needs_an_identity_or_a_named_retrial(self):
        doc = {'identities': {'november': {}}, 'rows': [row(identity_pending=None), row(identity='november')]}
        errors = SCORECARD['validate'](doc)
        self.assertEqual(len(errors), 1)
        self.assertIn('no evidence identity', errors[0])

    def test_an_identity_must_be_declared(self):
        doc = {'identities': {'november': {}}, 'rows': [row(identity='december')]}
        self.assertEqual(len(SCORECARD['validate'](doc)), 1)


class ScenarioPrefixTests(unittest.TestCase):
    def test_a_scenario_must_not_repeat_its_family_prefix(self):
        doc = {'rows': [row(family='transport', scenario='transport: spline gap')]}
        errors = SCORECARD['validate'](doc)
        self.assertEqual(len(errors), 1)
        self.assertIn("drop 'transport: '", errors[0])

    def test_a_scenario_with_the_family_name_alone_is_accepted(self):
        doc = {'rows': [row(family='transport', scenario='transporter berth')]}
        self.assertEqual(SCORECARD['validate'](doc), [])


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

    def test_rows_whose_needed_fixes_all_closed_join_the_retrial_queue_under_an_open_owner(self):
        rows = [self.different(reason_class='needs-fix', bead='epic', needs=['fix1']),
                self.different(reason_class='needs-fix', bead='epic', needs=['fix1', 'fix2']),
                self.different(reason_class='needs-fix', bead='epic')]
        queue, _ = SCORECARD['retrial_queue'](rows, {'epic': 'open', 'fix1': 'closed', 'fix2': 'open'})
        self.assertEqual([r['needs'] for r in queue], [['fix1']])

    def test_cited_open_beads_form_the_landed_queue_with_their_unsettled_rows(self):
        rows = [self.different(reason_class='needs-fix', bead='kuluu-next-work'),
                self.different(reason_class='needs-fix', bead='kuluu-next-work'),
                row(bead='kuluu-next-work')]
        records = {'kuluu-next-work': {'status': 'open', 'issue_type': 'bug', 'assignee': 'implement-1'},
                   'kuluu-next-bare.2': {'status': 'in_progress', 'issue_type': 'task'},
                   'kuluu-next-group': {'status': 'open', 'issue_type': 'epic'},
                   'kuluu-next-done': {'status': 'closed', 'issue_type': 'task'}}
        cited = SCORECARD['cited_in'](['abc1234 Fix the row (kuluu-next-work, kuluu-next-bare.2)',
                                       'def5678 Earlier fix (kuluu-next-work)',
                                       '0123abc Group and finished work (kuluu-next-group, kuluu-next-done)'])
        self.assertEqual(cited['kuluu-next-work'], 'abc1234')
        queue = SCORECARD['landed_queue'](cited, records, rows)
        self.assertEqual([(item['id'], item['rows']) for item in queue], [('kuluu-next-work', 2), ('kuluu-next-bare.2', 0)])
        self.assertEqual(queue[0]['assignee'], 'implement-1')

    def test_each_open_row_waits_for_one_thing(self):
        rows = [self.different(reason_class='needs-fix', bead='done', status='unverified'),
                self.different(reason_class='needs-fix', bead='landed', status='unverified'),
                self.different(reason_class='needs-fix', bead='landed', needs=['done']),
                self.different(reason_class='undecided', bead='open', status='unverified'),
                self.different(reason_class='undecided', bead='open'),
                self.different(reason_class='needs-fix', bead='open'),
                self.different(reason_class='intentional', bead='open'), row(bead='open')]
        waits = SCORECARD['row_waits'](rows, {'done': 'closed', 'landed': 'open', 'open': 'open'}, {'landed'})
        self.assertEqual([waits.get(id(r)) for r in rows],
                         ['retrial', 'check', 'retrial', 'trial', 'ruling', 'fix', None, None])
        self.assertEqual(set(waits.values()), set(SCORECARD['ROW_WAITS']))

    def test_the_landed_queue_leaves_out_rows_that_the_retrial_queue_holds(self):
        rows = [self.different(reason_class='needs-fix', bead='kuluu-next-a'),
                self.different(reason_class='needs-fix', bead='kuluu-next-a', needs=['fix1']),
                self.different(reason_class='needs-fix', bead='kuluu-next-b', needs=['fix1'])]
        records = {'kuluu-next-a': {'status': 'open'}, 'kuluu-next-b': {'status': 'open'}, 'fix1': {'status': 'closed'}}
        landed = SCORECARD['landed_queue']({'kuluu-next-a': 'aaa1', 'kuluu-next-b': 'bbb2'}, records, rows)
        check, triage = SCORECARD['split_landed'](landed)
        self.assertEqual([(i['id'], i['rows']) for i in check], [('kuluu-next-a', 1)])
        self.assertEqual([i['id'] for i in triage], ['kuluu-next-b'])

    def test_a_commit_older_than_the_row_evidence_is_not_landed(self):
        rows = [self.different(reason_class='needs-fix', bead='kuluu-next-old', evidence='trial 2026-12-04',
                               reason='Re-trial docs/x-20261203.json still different'),
                self.different(reason_class='needs-fix', bead='kuluu-next-new', evidence='docs/y-20261203.json')]
        records = {name: {'status': 'open', 'issue_type': 'task'} for name in ('kuluu-next-old', 'kuluu-next-new', 'kuluu-next-bare')}
        cited = {'kuluu-next-old': 'aaa1', 'kuluu-next-new': 'bbb2', 'kuluu-next-bare': 'ccc3'}
        dates = {'aaa1': '2026-12-02', 'bbb2': '2026-12-03', 'ccc3': '2026-11-01'}
        self.assertEqual(SCORECARD['latest_evidence_date'](rows, 'kuluu-next-old'), '2026-12-04')
        queue = SCORECARD['landed_queue'](cited, records, rows, dates)
        self.assertEqual([item['id'] for item in queue], ['kuluu-next-new', 'kuluu-next-bare'])

    def test_an_excluded_row_gives_no_evidence_date(self):
        rows = [self.different(bead='b', evidence='trial 2026-12-04'), row(bead='b', status='excluded', evidence='2026-12-20')]
        self.assertEqual(SCORECARD['latest_evidence_date'](rows, 'b'), '2026-12-04')

    def test_a_landed_check_after_the_commit_leaves_the_bead_out(self):
        records = {
            'kuluu-next-later': {'status': 'open', 'issue_type': 'task',
                                 'notes': 'w-1 2026-12-13 landed check at main 9f9f: 40 passed. Waits on child .2.'},
            'kuluu-next-same': {'status': 'open', 'issue_type': 'task',
                                'notes': 'w-2 2026-12-02 landed check of bbb2: tests pass.'},
            'kuluu-next-other': {'status': 'open', 'issue_type': 'task',
                                 'notes': 'w-3 2026-12-03 landed check of an older commit.'},
            'kuluu-next-before': {'status': 'open', 'issue_type': 'task',
                                  'notes': 'w-4 2026-12-01 Landed check: passed.'}}
        cited = {'kuluu-next-later': 'aaa1', 'kuluu-next-same': 'bbb2', 'kuluu-next-other': 'ccc3',
                 'kuluu-next-before': 'ddd4'}
        dates = {'aaa1': '2026-12-02', 'bbb2': '2026-12-02', 'ccc3': '2026-12-03', 'ddd4': '2026-12-02'}
        queue = SCORECARD['landed_queue'](cited, records, [], dates)
        self.assertEqual([item['id'] for item in queue], ['kuluu-next-before', 'kuluu-next-other'])

    def test_a_commit_that_only_scores_rows_does_not_land_its_beads(self):
        log = ('\x01abc1234 Fix the row (kuluu-next-work)\x02\x02\nkuluu/src/a.rs\ndocs/parity-scorecard.json\n'
               '\x01def5678 Score the row (kuluu-next-scored)\x02\x02\ndocs/parity-scorecard.json\n')
        self.assertEqual(SCORECARD['implementation_subjects'](log), ['abc1234 Fix the row (kuluu-next-work)'])

    def test_a_docs_only_commit_does_not_land_its_beads(self):
        log = ('\x01abc1234 Research (kuluu-next-doc)\x02\x02\ndocs/research.md\ndocs/obs.json\n'
               '\x01def5678 Fix (kuluu-next-src)\x02\x02\nkuluu/src/a.rs\ndocs/obs.json\n')
        self.assertEqual(SCORECARD['implementation_subjects'](log), ['def5678 Fix (kuluu-next-src)'])
    def test_a_bead_line_lands_its_bead_with_or_without_a_blank_line_before_the_next_trailer(self):
        log = ('\x01a1 Fix one\x02Why.\n\nBead: kuluu-next-one\nCo-Authored-By: A <a@b.c>\n\x02\nkuluu/src/a.rs\n'
               '\x01b2 Fix two\x02Bead: kuluu-next-two.3\nBead: kuluu-next-three\n\nCo-Authored-By: A <a@b.c>\n\x02\n'
               'kuluu/src/b.rs\n'
               '\x01c3 Fix four\x02After kuluu-next-prose lands.\n\x02\nkuluu/src/c.rs\n')
        subjects = SCORECARD['implementation_subjects'](log)
        self.assertEqual(subjects, ['a1 Fix one kuluu-next-one', 'b2 Fix two kuluu-next-two.3 kuluu-next-three', 'c3 Fix four'])
        self.assertEqual(SCORECARD['cited_in'](subjects),
                         {'kuluu-next-one': 'a1', 'kuluu-next-two.3': 'b2', 'kuluu-next-three': 'b2'})

    def test_only_client_source_paths_land_beads(self):
        log = ('\x01a1 Tooling (kuluu-next-t)\x02\x02\nscripts/x.py\n.agents/skills/a.py\n.github/w.yml\n'
               '\x01b2 Shader (kuluu-next-s)\x02\x02\nkuluu-render/assets/a.wesl\n'
               '\x01c3 Vendor (kuluu-next-v)\x02\x02\nvendor/bevy_ui/x.rs\n'
               '\x01d4 Crate test (kuluu-next-x)\x02\x02\nkuluu/tests/a.rs\n')
        self.assertEqual(SCORECARD['implementation_subjects'](log),
                         ['b2 Shader (kuluu-next-s)', 'c3 Vendor (kuluu-next-v)'])

class CensusTests(unittest.TestCase):
    def errors(self, **fields):
        gap = {'family': 'f', 'scenario': 's', 'owner_bead': 'coverage', **fields}
        rows = [row(), row(scenario='pending', status='unverified')]
        return SCORECARD['census_errors']([gap], rows, {'coverage': 'open'})

    def test_open_gaps_are_worklist_entries_not_register_errors(self):
        self.assertEqual(self.errors(state='open'), [])
        gaps = [{'family': 'f', 'scenario': name, 'state': state} for name, state in
                [('a', 'open 2026-11-27'), ('b', 'partly scored'), ('c', 'scored'), ('d', 'excluded'), ('e', '')]]
        self.assertEqual([g['scenario'] for g in SCORECARD['open_gaps'](gaps)], ['a', 'b', 'e'])

    def test_an_open_gap_still_needs_a_known_owner(self):
        self.assertIn('no known owning Bead', self.errors(state='open', owner_bead='gone')[0])

    def test_fixture_group_comes_from_triage(self):
        self.assertEqual(SCORECARD['fixture_group']({'triage': {'fixture_group': 'two-client'}}), 'two-client')
        self.assertEqual(SCORECARD['fixture_group']({'triage': 'free text'}), '(no fixture group)')

    def test_scored_gap_needs_exact_or_explicit_coverage(self):
        self.assertEqual(self.errors(state='scored 2026-11-15'), [])
        errors = self.errors(state='scored', scenario='other', existing_row='f: s')
        self.assertIn('no classified scorecard coverage', errors[0])
        self.assertEqual(self.errors(state='scored', scenario='other', scorecard_rows=['f: s']), [])
        errors = self.errors(state='scored', scorecard_rows=['f: s', 'f: pending'])
        self.assertIn('f: pending', errors[0])

    def test_alias_and_exclusion_require_explicit_dispositions(self):
        self.assertIn('needs scorecard_rows', self.errors(state='alias')[0])
        self.assertEqual(self.errors(state='alias', scorecard_rows=['f: s'], alias_sample='f: s'), [])
        self.assertIn('needs a reason', self.errors(state='excluded')[0])
        self.assertEqual(self.errors(state='excluded', reason='Background diagnostic only'), [])

    def test_an_alias_names_one_paired_sample_among_its_rows(self):
        self.assertIn('needs alias_sample', self.errors(state='alias', scorecard_rows=['f: s'])[0])
        self.assertIn('needs alias_sample',
                      self.errors(state='alias', scorecard_rows=['f: s'], alias_sample='f: other')[0])

    def test_a_retail_only_gap_needs_a_reason_and_is_not_survey_work(self):
        self.assertIn('needs a reason', self.errors(state='retail-only')[0])
        self.assertEqual(self.errors(state='retail-only 2026-12-02', reason='Needs the retail prize reply'), [])
        gaps = [{'family': 'f', 'scenario': name, 'state': state} for name, state in
                [('a', 'retail-only: prize reply'), ('b', 'partial: one branch'), ('c', 'open; queued')]]
        self.assertEqual([g['scenario'] for g in SCORECARD['open_gaps'](gaps)], ['b', 'c'])
        self.assertEqual([g['scenario'] for g in SCORECARD['retail_only_gaps'](gaps)], ['a'])

    def charted(self, **over):
        return {'state': 'charted 2026-12-27', 'chart': 'docs/feature-census.md#completion-audit',
                'chart_game': SCORECARD['baseline_game'](), 'chart_unknowns': ['fade length'], 'chart_kuluu': 'same', **over}

    def test_a_charted_gap_needs_its_chart_game_unknowns_and_kuluu_verdict(self):
        self.assertEqual(self.errors(**self.charted()), [])
        for field, bad in (('chart', None), ('chart', 'docs/no-such-chart.md'), ('chart', 'build/x.md'),
                           ('chart_game', None), ('chart_game', '2026-11-02'), ('chart_unknowns', []), ('chart_unknowns', [' ']),
                           ('chart_unknowns', 'fade length'), ('chart_kuluu', 'matched')):
            with self.subTest(field=field, bad=bad):
                self.assertIn(f'needs {field}', self.errors(**self.charted(**{field: bad}))[0])

    def test_a_charted_gap_leaves_the_survey_list_until_the_pinned_game_changes(self):
        now = {'family': 'f', 'scenario': 'now', **self.charted(chart_kuluu='differs')}
        old = {'family': 'f', 'scenario': 'old', **self.charted(chart_game='30250101_0')}
        self.assertEqual(SCORECARD['open_gaps']([now, old]), [old])
        self.assertEqual(SCORECARD['charted_gaps']([now, old]), [now])
        self.assertEqual(len(SCORECARD['chart_warnings']([now, old])), 1)
        self.assertNotIn('charted', SCORECARD['RESOLVED_GAP_STATES'])
        self.assertIn('not matched: 1 (Kuluu same 0, differs 1, missing 0, unknown 0)', SCORECARD['chart_summary']([now, old]))

    def test_a_trial_of_a_charted_gap_records_whether_the_chart_held(self):
        self.assertIn('needs chart_held', self.errors(**self.charted(state='scored 2026-12-28'))[0])
        self.assertEqual(self.errors(**self.charted(state='scored 2026-12-28', chart_held=False)), [])
        gaps = [{'family': 'f', 'scenario': str(n), 'state': 'scored', 'chart_held': held}
                for n, held in enumerate((True, True, False))]
        self.assertTrue(SCORECARD['chart_summary'](gaps).endswith('confirmed: 2 of 3'))

    def test_needs_names_a_known_bead(self):
        self.assertEqual(self.errors(state='open', needs='coverage'), [])
        self.assertIn('needs must name a known Bead', self.errors(state='open', needs='gone')[0])

    def test_needs_may_name_an_unknown_blocker_of_a_known_bundle(self):
        self.assertEqual(self.errors(state='open', needs='unknown-blocker:coverage'), [])
        self.assertIn('needs must name', self.errors(state='open', needs='unknown-blocker:gone')[0])

    def test_a_resolved_gap_requires_a_known_owner(self):
        self.assertIn('no known owning Bead', self.errors(state='scored', owner_bead='gone')[0])


class MainTests(unittest.TestCase):
    def run_main(self, *argv):
        out = io.StringIO()
        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(out), \
                contextlib.redirect_stderr(io.StringIO()):
            register = Path(folder) / 'register.json'
            register.write_text(json.dumps({'identities': {}, 'rows': []}))
            return SCORECARD['main']([*argv, str(register)]), out.getvalue()

    def test_a_mistyped_check_is_refused_instead_of_skipped(self):
        with self.assertRaises(SystemExit) as caught:
            self.run_main('--check-bead')
        self.assertEqual(caught.exception.code, 2)

    def test_the_result_names_the_checks_that_did_not_run(self):
        code, text = self.run_main('--summary')
        self.assertEqual(code, 0)
        self.assertIn('result: PASS (checked rows; not checked: Beads, census, trials)', text)


class RankedTests(unittest.TestCase):
    def test_ties_sort_by_name_whatever_the_insertion_order(self):
        import collections
        forward = collections.Counter({'b': 2, 'a': 2, 'c': 5})
        backward = collections.Counter({'c': 5, 'a': 2, 'b': 2})
        self.assertEqual(SCORECARD['ranked'](forward), [('c', 5), ('a', 2), ('b', 2)])
        self.assertEqual(SCORECARD['top_counts'](forward, 2), SCORECARD['top_counts'](backward, 2))


class StaleTrialTests(unittest.TestCase):
    LOG = ('\x01ccc3333 Fix lines\x02See kuluu-next-ab for the cause.\n\x02\nkuluu-session/src/a.rs\n'
           '\x01bbb2222 Notes for kuluu-next-ab\x02\x02\ndocs/x.md\n'
           '\x01aaa1111 First pass\x02Why.\n\nBead: kuluu-next-ab\n\nCo-Authored-By: A <a@b.c>\n\x02\nkuluu-render/src/b.rs\n')

    def test_newest_code_commit_reads_bead_lines_and_skips_prose_and_docs_only_commits(self):
        self.assertEqual(SCORECARD['newest_code_commits'](self.LOG), {'kuluu-next-ab': 'aaa1111'})

    def test_a_matched_row_on_a_build_without_the_code_commit_is_stale(self):
        rows = [row(bead='kuluu-next-ab', evidence='Kuluu commit 1234567 on 2026-12-01'),
                row(bead='kuluu-next-ab', evidence='Kuluu commit 7654321'),
                row(bead='kuluu-next-ab', evidence='no build named'),
                row(bead='kuluu-next-ab', status='different', evidence='Kuluu commit 1234567')]
        resolve = {'1234567': 'old', '7654321': 'new'}
        stale = SCORECARD['stale_trials'](rows, {'kuluu-next-ab': 'aaa1111'}, resolve,
                                          lambda code, build: build == 'new')
        self.assertEqual([found for found, _ in stale], [rows[0]])

    def test_only_trials_that_went_stale_after_the_base_are_new(self):
        old, moved, retried = (row(scenario=name, evidence='Kuluu commit 1234567') for name in ('a', 'b', 'c'))
        stale = [(old, 'aaa1111'), (moved, 'bbb2222'), (retried, 'aaa1111')]
        base = [old, moved, dict(retried, evidence='Kuluu commit 7654321')]
        new = SCORECARD['newly_stale'](stale, base, lambda code: code == 'aaa1111')
        self.assertEqual([found for found, _ in new], [moved, retried])

    def test_the_last_review_is_the_newest_row_not_the_newest_head(self):
        text = ('{"time":"2026-12-15T06:24:34+00:00","head":"abc","cost_usd":0}\n'
                '{"time":"2026-12-22T23:30:00-08:00","cost_usd":1}\n'
                '{"time":"2026-12-23T04:57:28+00:00","cost_usd":1}\n')
        ledger = SCORECARD['review_ledger']
        self.assertEqual(ledger.last_review_time(text), '2026-12-22T23:30:00-08:00')
        self.assertIsNone(ledger.last_review_time(''))


if __name__ == '__main__':
    unittest.main()
