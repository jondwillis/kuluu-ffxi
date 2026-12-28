import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import scorecard_store as store


def row(family, scenario, pad=0):
    return {'family': family, 'scenario': scenario, 'status': 'matched', 'evidence': 'x' * pad or 'e'}


def git(root, *args, check=True):
    return subprocess.run(['git', '-C', str(root), '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                           '-c', 'core.hooksPath=/dev/null', '-c', 'commit.gpgsign=false', *args],
                          check=check, capture_output=True)


def commit(root, doc):
    store.save(doc, root=root)
    git(root, 'add', '-A')
    git(root, 'commit', '-q', '-m', 'fixture')


class ScorecardStoreTest(unittest.TestCase):
    def test_round_trip_keeps_meta_and_rows(self):
        doc = {'schema_version': 1, 'method': 'm', 'rows': [row('a', '1'), row('b', '2'), row('a', '3')]}
        with tempfile.TemporaryDirectory() as tmp:
            store.save(doc, Path(tmp) / 'sc')
            loaded = store.load(Path(tmp) / 'sc')
        self.assertEqual(loaded['schema_version'], 1)
        self.assertEqual(sorted(r['scenario'] for r in loaded['rows']), ['1', '2', '3'])
        self.assertEqual([r['scenario'] for r in loaded['rows'] if r['family'] == 'a'], ['1', '3'])

    def test_save_is_idempotent_and_drops_stale_shards(self):
        doc = {'rows': [row('a', '1'), row('b', '2')]}
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'sc'
            self.assertTrue(store.save(doc, target))
            self.assertEqual(store.save(doc, target), [])
            doc['rows'].pop()
            self.assertIn('b.json', store.save(doc, target))
            self.assertFalse((target / 'b.json').exists())

    def test_save_leaves_the_files_of_unchanged_families(self):
        doc = {'rows': [row('a', '1'), row('big', '2'), row('big', '3')]}
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'sc'
            store.save(doc, target)
            other = json.dumps({'rows': doc['rows'][1:2]}, indent=4) + '\n'
            (target / 'big.json').write_text(other, encoding='utf-8')
            (target / 'big.2.json').write_text(store.dumps({'rows': doc['rows'][2:]}), encoding='utf-8')
            doc['rows'][0]['evidence'] = 'changed'
            self.assertEqual(store.save(doc, target), ['a.json'])
            self.assertEqual((target / 'big.json').read_text(encoding='utf-8'), other)
            self.assertTrue((target / 'big.2.json').exists())

    def test_large_family_splits_with_stable_suffix(self):
        doc = {'rows': [row('big', str(n), 400) for n in range(10)]}
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'sc'
            store.save(doc, target, split_bytes=1500)
            names = sorted(p.name for p in target.glob('big*.json'))
            self.assertGreater(len(names), 1)
            self.assertIn('big.json', names)
            self.assertIn('big.2.json', names)
            self.assertEqual([r['scenario'] for r in store.load(target)['rows']], [str(n) for n in range(10)])

    def test_rows_stay_in_their_part_until_it_is_too_large(self):
        doc = {'rows': [row('big', str(n), 400) for n in range(6)]}
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'sc'

            def save():
                return store.save(doc, target, split_bytes=1300, keep_bytes=1900)

            def parts():
                return [[r['scenario'] for r in json.loads((target / name).read_text(encoding='utf-8'))['rows']]
                        for name in sorted((p.name for p in target.glob('big*.json')), key=store.family_of)]

            save()
            before = parts()
            self.assertEqual(before, [['0', '1'], ['2', '3'], ['4', '5']])
            doc['rows'][0]['evidence'] = 'x' * 900
            self.assertEqual(save(), ['big.json'])
            self.assertEqual(parts(), before)
            doc['rows'][0]['evidence'] = 'x'
            self.assertEqual(save(), ['big.json'])
            self.assertEqual(parts(), before)

            doc['rows'].append(row('big', 'new', 400))
            self.assertEqual(save(), ['big.4.json'])

            conflicted = (target / 'big.2.json').read_text(encoding='utf-8')
            (target / 'big.2.json').write_text('<<<<<<< ours\n' + conflicted, encoding='utf-8')
            self.assertEqual(save(), ['big.2.json'])
            self.assertEqual(parts(), before + [['new']])

            doc['rows'][0]['evidence'] = 'x' * 1900
            save()
            self.assertEqual([r['scenario'] for r in store.load(target)['rows']],
                             ['0', '1', '2', '3', '4', '5', 'new'])

    def test_family_names_survive_file_names(self):
        self.assertEqual(store.family_of(store.shard_file('a b/c.d', 3)), ('a b/c.d', 3))
        self.assertIsNone(store.family_of('_meta.json'))

    def test_scorecard_paths(self):
        self.assertTrue(store.is_scorecard_path('docs/parity-scorecard.json'))
        self.assertTrue(store.is_scorecard_path('docs/parity-scorecard/npc.json'))
        self.assertFalse(store.is_scorecard_path('docs/feature-census-gaps.json'))

    def test_load_accepts_monolithic_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'old.json'
            path.write_text(json.dumps({'rows': [row('a', '1')]}), encoding='utf-8')
            self.assertEqual(len(store.load(path)['rows']), 1)

    def test_merge_rows_takes_each_sides_change_and_keeps_new_rows(self):
        base = [row('a', '1'), row('a', '2'), row('b', '3')]
        ours = [row('a', '1'), dict(row('a', '2'), status='different'), row('b', '3'), row('a', 'ours-new')]
        theirs = [dict(row('a', '1'), status='missing'), row('a', '2'), row('a', 'theirs-new')]
        rows, conflicts = store.merge_rows(base, ours, theirs)
        self.assertEqual(conflicts, [])
        self.assertEqual([(r['scenario'], r['status']) for r in rows],
                         [('1', 'missing'), ('2', 'different'), ('ours-new', 'matched'), ('theirs-new', 'matched')])

    def test_merge_rows_reports_rows_both_sides_changed(self):
        base = [row('a', '1'), row('a', '2')]
        ours = [dict(row('a', '1'), status='different'), dict(row('a', '2'), status='missing')]
        theirs = [dict(row('a', '1'), status='missing')]
        rows, conflicts = store.merge_rows(base, ours, theirs)
        self.assertEqual(conflicts, [('a', '1'), ('a', '2')])
        self.assertEqual([r['status'] for r in rows], ['different', 'missing'])

    def test_merge_meta_takes_each_sides_keys_and_reports_a_value_both_changed(self):
        base = {'method': 'm', 'identities': {'old': {'game': 'g'}, 'gone': {}}}
        ours = {'method': 'ours', 'identities': {'old': {'game': 'g', 'note': 'n'}, 'gone': {}, 'mine': {}}}
        theirs = {'method': 'theirs', 'identities': {'old': {'game': 'g'}, 'probe': {}}, 'limits': []}
        merged, conflicts = store.merge_meta(base, ours, theirs)
        self.assertEqual(conflicts, ['method'])
        self.assertEqual(merged, {'method': 'ours', 'limits': [],
                                  'identities': {'old': {'game': 'g', 'note': 'n'}, 'mine': {}, 'probe': {}}})
        self.assertEqual(list(merged['identities']), ['old', 'mine', 'probe'])
        self.assertEqual(store.merge_meta(base, ours, theirs, take_theirs=True)[0]['method'], 'theirs')

    def test_resolve_merge_keeps_an_identity_that_the_other_side_added(self):
        # Git merges the metadata file cleanly in the first case and leaves conflict markers in the second.
        for our_identities in ({'old': {}}, {'old': {}, 'mine': {}}):
            with self.subTest(ours=sorted(our_identities)), tempfile.TemporaryDirectory() as tmp:
                subprocess.run(['git', 'init', '-q', '-b', 'main', tmp], check=True)
                commit(tmp, {'identities': {'old': {}}, 'rows': [row('a', '1')]})
                git(tmp, 'checkout', '-q', '-b', 'worker')
                commit(tmp, {'identities': {'old': {}, 'probe': {}},
                             'rows': [row('a', '1'), dict(row('a', 'theirs-new'), identity='probe')]})
                git(tmp, 'checkout', '-q', 'main')
                commit(tmp, {'identities': our_identities, 'rows': [row('a', '1'), row('a', 'ours-new')]})
                self.assertNotEqual(git(tmp, 'merge', 'worker', check=False).returncode, 0)
                _, conflicts = store.resolve_merge(root=tmp)
                merged = store.load(root=tmp)
                self.assertEqual(conflicts, [])
                self.assertEqual(set(merged['identities']), {*our_identities, 'probe'})
                self.assertEqual([r['scenario'] for r in merged['rows']], ['1', 'ours-new', 'theirs-new'])

    def test_resolve_merge_takes_only_the_picked_commit_of_a_cherry_pick(self):
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(['git', 'init', '-q', '-b', 'main', tmp], check=True)
            commit(tmp, {'identities': {}, 'rows': [row('a', '1')]})
            git(tmp, 'checkout', '-q', '-b', 'worker')
            commit(tmp, {'identities': {}, 'rows': [row('a', '1'), row('a', 'not-picked')]})
            commit(tmp, {'identities': {}, 'rows': [row('a', '1'), row('a', 'not-picked'), row('a', 'picked')]})
            git(tmp, 'checkout', '-q', 'main')
            commit(tmp, {'identities': {'mine': {}}, 'rows': [row('a', '1')]})
            self.assertNotEqual(git(tmp, 'cherry-pick', 'worker', check=False).returncode, 0)
            self.assertEqual(store.resolve_merge(root=tmp)[1], [])
            self.assertEqual([r['scenario'] for r in store.load(root=tmp)['rows']], ['1', 'picked'])


class SetRowTest(unittest.TestCase):
    def test_sets_fields_by_exact_scenario_and_removes_empty_values(self):
        doc = {'rows': [dict(row('a', 'x'), reason='old'), row('b', 'y')]}
        changed = store.set_row(doc, 'x', status='different', reason_class='needs-fix', reason='', bead='k-1')
        self.assertEqual(changed['status'], 'different')
        self.assertEqual(changed['bead'], 'k-1')
        self.assertNotIn('reason', changed)
        self.assertEqual(doc['rows'][1], row('b', 'y'))

    def test_a_new_owner_drops_the_old_fix_beads(self):
        doc = {'rows': [dict(row('a', 'x'), bead='k-1', needs=['k-9'])]}
        self.assertEqual(store.set_row(doc, 'x', bead='k-1', status='different')['needs'], ['k-9'])
        self.assertEqual(store.set_row(doc, 'x', bead='k-2', needs=['k-3'])['needs'], ['k-3'])
        self.assertNotIn('needs', store.set_row(doc, 'x', bead='k-4'))
        self.assertNotIn('needs', store.set_row(doc, 'x', needs=[]))

    def test_shared_scenario_needs_a_family(self):
        doc = {'rows': [row('a', 'x'), row('b', 'x')]}
        with self.assertRaisesRegex(ValueError, 'pass --family'):
            store.set_row(doc, 'x', status='missing')
        self.assertEqual(store.set_row(doc, 'x', family='b', status='missing')['family'], 'b')

    def test_unknown_scenario_needs_add_and_family(self):
        doc = {'rows': [row('a', 'x')]}
        with self.assertRaisesRegex(ValueError, 'no row'):
            store.set_row(doc, 'z', status='matched')
        with self.assertRaisesRegex(ValueError, 'needs --family'):
            store.set_row(doc, 'z', add=True, status='matched')
        added = store.set_row(doc, 'z', family='a', add=True, status='matched', evidence='e')
        self.assertEqual(added, {'family': 'a', 'scenario': 'z', 'status': 'matched', 'evidence': 'e'})
        self.assertEqual(len(doc['rows']), 2)


class EvidenceCheckTest(unittest.TestCase):
    def test_bead_ids_commits_and_existing_docs_pass(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / 'docs').mkdir()
            (Path(tmp) / 'docs/obs.json').write_text('{}')
            for text in ('kuluu-next-2jj0.17', 'Kuluu 51b30938c, ref pin 4cb22de1 baseline',
                         'docs/obs.json#cases.a (survey-131d-w534)', 'REVIEW.md section Scope'):
                self.assertIsNone(store.evidence_problem(text, tmp), text)

    def test_a_scratch_or_worktree_path_is_refused_with_the_fix(self):
        problem = store.evidence_problem('frames build/impl-w1/f/ref.png and .claude/worktrees/impl-w1/build/a.png')
        self.assertIn('build/impl-w1/f/ref.png: under build/', problem)
        self.assertIn('.claude/worktrees/impl-w1/build/a.png: inside a worktree', problem)
        self.assertIn('artifact_store.py evidence-dir', problem)
        self.assertIn('artifact_store.py locate', problem)

    def test_set_refuses_before_it_loads_or_saves(self):
        with mock.patch.object(store, 'load', side_effect=AssertionError('loaded')), \
                mock.patch.object(store, 'save', side_effect=AssertionError('saved')):
            with self.assertRaises(SystemExit) as stop:
                store._set_cli(['scenario', '--status', 'matched', '--evidence', 'build/impl-w1/f.png'])
        self.assertIn('not saved', str(stop.exception.code))


if __name__ == '__main__':
    unittest.main()
