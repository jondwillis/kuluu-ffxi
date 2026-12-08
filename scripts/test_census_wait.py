#!/usr/bin/env python3
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import census_blockers  # noqa: E402
import census_wait  # noqa: E402

RECORDS = {
    'k-bundle': {'status': 'open', 'labels': ['lock-bundle'], 'issue_type': 'task'},
    'k-bug': {'status': 'open', 'labels': [], 'issue_type': 'bug'},
    'k-tool': {'status': 'open', 'labels': ['harness'], 'issue_type': 'task', 'title': 'Harness: read rumble'},
    'k-fix': {'status': 'open', 'labels': ['survey', 'needs-fix'], 'issue_type': 'task'},
    'k-plain': {'status': 'open', 'labels': [], 'issue_type': 'task', 'title': 'Observe something'},
    'k-done': {'status': 'closed', 'labels': [], 'issue_type': 'bug'},
    'k-owner': {'status': 'open', 'labels': [], 'issue_type': 'task'},
}


def gap(name, **extra):
    return {'family': 'f', 'scenario': name, 'owner_bead': 'k-owner', 'state': 'open', **extra}


class ClassTests(unittest.TestCase):
    def test_a_bead_is_classed_from_its_type_labels_and_title(self):
        self.assertEqual([census_wait.bead_class(RECORDS[n]) for n in
                          ('k-bundle', 'k-bug', 'k-tool', 'k-fix', 'k-plain')],
                         ['lock bundle', 'implementation', 'survey resource', 'implementation', 'other'])
        self.assertEqual(census_wait.bead_class({'title': 'Fixture: held mob', 'issue_type': 'task'}), 'survey resource')
        self.assertEqual(census_wait.bead_class({'labels': ['implement', 'harness'], 'issue_type': 'bug'}), 'survey resource')

    def test_a_gap_is_classed_by_its_blocker(self):
        def cls(**extra):
            return census_wait.wait_class(gap('a', **extra), RECORDS, {})
        self.assertEqual(cls(), 'reachable')
        self.assertEqual(cls(needs='k-done'), 'reachable')
        self.assertEqual(cls(needs='k-bug'), 'implementation')
        self.assertEqual(cls(needs='k-tool'), 'survey resource')
        self.assertEqual(cls(needs='k-bundle'), 'lock bundle')
        self.assertEqual(cls(needs='unknown-blocker:k-bundle'), 'unknown blocker')

    def test_a_bundle_field_never_blocks_and_ends_with_the_bundle(self):
        served = gap('a', bundle='k-bundle')
        self.assertEqual(census_wait.wait_class(served, RECORDS, {}), 'lock bundle')
        met = {'k-bundle': {'acceptance_met': '2026-12-02'}}
        self.assertEqual(census_wait.wait_class(served, RECORDS, met), 'reachable')
        closed = {**RECORDS, 'k-bundle': {'status': 'closed', 'labels': ['lock-bundle']}}
        self.assertEqual(census_wait.wait_class(served, closed, {}), 'reachable')
        blocked = gap('a', bundle='k-bundle', needs='k-bug')
        self.assertEqual(census_wait.wait_class(blocked, RECORDS, {}), 'implementation')

    def test_counts_and_ranking(self):
        gaps = [gap('a', needs='k-bug'), gap('b', needs='k-bug'), gap('c', needs='k-fix'), gap('d'), gap('e', needs='k-tool')]
        counts = census_wait.wait_counts(gaps, RECORDS)
        self.assertEqual((counts['implementation'], counts['reachable'], counts['survey resource']), (3, 1, 1))
        ranking = census_wait.blocker_ranking(gaps, RECORDS, 'implementation')
        self.assertEqual([(name, len(members)) for name, members in ranking], [('k-bug', 2), ('k-fix', 1)])


class WarningTests(unittest.TestCase):
    def warnings(self, gaps, bundles=None):
        return census_wait.census_warnings(gaps, gaps, RECORDS, bundles)

    def test_needs_naming_a_bundle_warns_and_a_met_bundle_says_close_it(self):
        found = self.warnings([gap('a', needs='k-bundle')])
        self.assertIn('not a blocker', found[0])
        found = self.warnings([gap('a', needs='k-bundle')], {'k-bundle': {'acceptance_met': '2026-12-02'}})
        self.assertIn('acceptance is met', found[0])
        self.assertEqual(self.warnings([gap('a', needs='k-bug', bundle='k-bundle')]), [])
        self.assertEqual(self.warnings([gap('a', needs='unknown-blocker:k-bundle')]), [])

    def test_needs_naming_the_owner_warns(self):
        self.assertIn('own owner', self.warnings([gap('a', needs='k-owner')])[0])

    def test_residuals_warn_on_a_repeated_blocker_and_on_deep_chains(self):
        parent = gap('p', needs='k-bug')
        child = gap('c', needs='k-bug', residual_of='f: p')
        self.assertIn('repeats the blocker', self.warnings([parent, child])[0])
        chain = [gap('r0'), gap('r1', residual_of='f: r0'), gap('r2', residual_of='f: r1'), gap('r3', residual_of='f: r2')]
        found = self.warnings(chain)
        self.assertEqual(len(found), 1)
        self.assertIn('3 deep', found[0])

    def test_a_resolved_ancestor_still_counts_toward_depth(self):
        chain = [gap('r0', state='scored'), gap('r1', residual_of='f: r0', state='scored'),
                 gap('r2', residual_of='f: r1', state='scored'), gap('r3', residual_of='f: r2')]
        found = census_wait.census_warnings(chain, [chain[3]], RECORDS)
        self.assertIn('3 deep', found[0])


class DanglingResidualTests(unittest.TestCase):
    def test_a_residual_naming_no_gap_warns_and_both_link_forms_resolve(self):
        parent = gap('p')
        found = census_wait.dangling_residual_warnings(
            [parent, gap('a', residual_of='f: p'), gap('b', residual_of='p'), gap('c', residual_of='f: gone')])
        self.assertEqual(len(found), 1)
        self.assertIn("'f: gone' names no gap", found[0])


class PeriodTests(unittest.TestCase):
    def test_period_counts_new_scores_and_new_residuals(self):
        then = [gap('a'), gap('b', state='scored 2026-12-01')]
        now = [gap('a', state='scored 2026-12-04'), gap('b', state='scored 2026-12-01'),
               gap('c', residual_of='f: a'), gap('d', state='scored 2026-12-04')]
        self.assertEqual(census_wait.period_counts(now, then), (2, 1))


class BlockerTableTests(unittest.TestCase):
    def test_the_table_applies_only_to_a_gap_that_still_has_the_old_needs(self):
        gaps = [gap('a', needs='k-bundle'), gap('b', needs='k-other'), gap('c', needs='k-bug', bundle='k-bundle'),
                gap('d', state='scored 2026-12-04', needs='k-bundle')]
        def entry(name, **extra):
            return {'gap': f'f: {name}', 'from_needs': 'k-bundle', 'needs': 'k-bug', 'bundle': 'k-bundle',
                    'reason': 'r', **extra}
        changes, skipped = census_blockers.plan([entry('a'), entry('b'), entry('c', blocker_note=None), entry('d'), entry('gone')], gaps)
        self.assertEqual([key for key, _ in changes], ['f: a', 'f: c'])
        self.assertEqual(changes[0][1], {'needs': 'k-bug', 'bundle': 'k-bundle', 'blocker_note': 'r'})
        self.assertEqual(sorted(key for key, _ in skipped), ['f: b', 'f: d', 'f: gone'])

    def test_a_gap_already_at_the_target_is_left_alone(self):
        done = gap('a', needs='k-bug', bundle='k-bundle', blocker_note='r')
        entry = {'gap': 'f: a', 'from_needs': 'k-bundle', 'needs': 'k-bug', 'bundle': 'k-bundle', 'reason': 'r'}
        self.assertEqual(census_blockers.plan([entry], [done]), ([], []))

    def test_the_committed_table_names_only_known_shapes(self):
        import json
        table = json.loads(census_blockers.MAP_FILE.read_text(encoding='utf-8'))['entries']
        self.assertTrue(table)
        for item in table:
            self.assertTrue(item['reason'])
            needs = item['needs']
            self.assertTrue(needs is None or needs.startswith('kuluu-next-') or needs.startswith('unknown-blocker:kuluu-next-'))


if __name__ == '__main__':
    unittest.main()
