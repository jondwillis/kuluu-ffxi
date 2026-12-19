import json
from pathlib import Path
import tempfile
import unittest

import scorecard_store as store


def row(family, scenario, pad=0):
    return {'family': family, 'scenario': scenario, 'status': 'matched', 'evidence': 'x' * pad or 'e'}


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


if __name__ == '__main__':
    unittest.main()
