import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import census_gaps_store as cgs


def gap(family, scenario, **extra):
    return {'family': family, 'scenario': scenario, 'owner_bead': 'b-1', 'state': 'open', **extra}


def legacy_doc():
    return {'bead': 'b-0', 'date': '2026-01-01', 'method': 'm', 'gaps': [
        gap('a', '1', triage={'fixture_group': 'g', 'provider': 'p', 'static_pass': 'long prose', 'route_w1': 'r'},
            observation_2026_12_02='saw it', owner_history=['x']),
        gap('b', '2', evidence='e'),
        gap('a', '3', triage={}),
    ]}


def write_legacy(docs, doc):
    (docs / 'feature-census-gaps.json').write_text(json.dumps(doc), encoding='utf-8')


def snapshot(docs):
    return {str(p.relative_to(docs)): p.read_text() for p in (docs / 'feature-census-gaps').rglob('*') if p.is_file()}


def by_key(gaps):
    return {cgs.key_of(g): g for g in gaps}


def git(root, *args, check=True):
    return subprocess.run(['git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', *args],
                          cwd=root, check=check, capture_output=True)


def commit(root, *gaps):
    cgs.save({'bead': 'b-0', 'gaps': list(gaps)}, root=root)
    git(root, 'add', '-A')
    git(root, 'commit', '-q', '-m', 'x')


class ResolveMergeTest(unittest.TestCase):
    def merge(self, tmp, ours, theirs):
        git(tmp, 'init', '-q', '-b', 'main')
        commit(tmp, gap('a', '1'), gap('a', '2'))
        git(tmp, 'checkout', '-q', '-b', 'worker')
        commit(tmp, *theirs)
        git(tmp, 'checkout', '-q', 'main')
        commit(tmp, *ours)
        self.assertNotEqual(git(tmp, 'merge', 'worker', check=False).returncode, 0)

    def test_gaps_that_both_sides_append_are_both_kept(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.merge(tmp, [gap('a', '1'), gap('a', '2'), gap('a', 'ours')],
                       [gap('a', '1', state='scored'), gap('a', '2'), gap('a', 'theirs')])
            self.assertEqual(cgs.resolve_merge(root=tmp)[1], [])
            merged = by_key(cgs.load_gaps(root=tmp))
            self.assertEqual(sorted(merged), ['a: 1', 'a: 2', 'a: ours', 'a: theirs'])
            self.assertEqual(merged['a: 1']['state'], 'scored')

    def test_a_gap_that_both_sides_changed_needs_a_side(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.merge(tmp, [gap('a', '1', state='excluded'), gap('a', '2')],
                       [gap('a', '1', state='scored'), gap('a', '2')])
            self.assertEqual(cgs.resolve_merge(root=tmp), ([], [('a', '1')]))
            cgs.resolve_merge(root=tmp, take='theirs')
            self.assertEqual(by_key(cgs.load_gaps(root=tmp))['a: 1']['state'], 'scored')


class CensusGapsStoreTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.docs = Path(self._tmp.name)

    def test_migrate_round_trips_and_removes_legacy(self):
        doc = legacy_doc()
        write_legacy(self.docs, doc)
        self.assertTrue(cgs.migrate(self.docs))
        self.assertFalse((self.docs / 'feature-census-gaps.json').exists())
        full = cgs.load(self.docs, full=True)
        self.assertEqual(by_key(full['gaps']), by_key(doc['gaps']))
        self.assertEqual({k: full[k] for k in ('bead', 'date', 'method')},
                         {k: doc[k] for k in ('bead', 'date', 'method')})

    def test_hot_load_omits_history(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        first = cgs.load(self.docs)['gaps'][0]
        self.assertEqual(first['triage'], {'fixture_group': 'g', 'provider': 'p', 'route_w1': 'r'})
        self.assertNotIn('observation_2026_12_02', first)
        self.assertNotIn('owner_history', first)

    def test_migrate_is_idempotent(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        before = snapshot(self.docs)
        self.assertIsNone(cgs.migrate(self.docs))
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        self.assertEqual(before, snapshot(self.docs))

    def test_loader_reads_legacy_alone(self):
        write_legacy(self.docs, legacy_doc())
        self.assertEqual(len(cgs.load_gaps(self.docs)), 3)
        self.assertIn('owner_history', cgs.load_gaps(self.docs, full=True)[0])

    def test_union_of_shards_and_legacy_and_conflict(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        newer = legacy_doc()
        newer['gaps'].append(gap('c', '9'))
        write_legacy(self.docs, newer)
        self.assertEqual(len(cgs.load_gaps(self.docs)), 4)
        newer['gaps'][1]['state'] = 'scored'
        write_legacy(self.docs, newer)
        with self.assertRaisesRegex(ValueError, 'different'):
            cgs.load(self.docs)
        with self.assertRaises(ValueError):
            cgs.migrate(self.docs)
        cgs.migrate(self.docs, prefer='legacy')
        two = next(g for g in cgs.load_gaps(self.docs) if g['scenario'] == '2')
        self.assertEqual(two['state'], 'scored')

    def test_compact_moves_hand_added_history(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        shard = self.docs / 'feature-census-gaps/b.json'
        data = json.loads(shard.read_text())
        data['gaps'][0]['observation_2026_12_03'] = 'new'
        shard.write_text(json.dumps(data))
        self.assertTrue(cgs.problems(self.docs))
        cgs.compact(self.docs)
        self.assertEqual(cgs.problems(self.docs), [])
        two = next(g for g in cgs.load_gaps(self.docs, full=True) if g['scenario'] == '2')
        self.assertEqual(two['observation_2026_12_03'], 'new')

    def test_history_last_line_wins_and_appends_only_changes(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        doc = cgs.load(self.docs, full=True)
        doc['gaps'][0]['observation_2026_12_02'] = 'changed'
        cgs.save(doc, self.docs)
        cgs.save(doc, self.docs)
        lines = (self.docs / 'feature-census-gaps/history/a.jsonl').read_text().splitlines()
        self.assertEqual(sum('observation_2026_12_02' in line for line in lines), 2)
        self.assertEqual(cgs.load_gaps(self.docs, full=True)[0]['observation_2026_12_02'], 'changed')

    def test_set_fields_and_removal(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        cgs.set_fields('b: 2', {'state': 'scored', 'evidence': None, 'observation_2026_12_09': 'o'}, self.docs)
        gap_b = next(g for g in cgs.load_gaps(self.docs, full=True) if g['family'] == 'b')
        self.assertEqual((gap_b['state'], 'evidence' in gap_b, gap_b['observation_2026_12_09']),
                         ('scored', False, 'o'))
        with self.assertRaises(KeyError):
            cgs.set_fields('b: nope', {}, self.docs)

    def test_add_gap_appends_an_open_gap_and_refuses_a_duplicate(self):
        cgs.save({'bead': 'b', 'gaps': [gap('a', '1')]}, self.docs)
        cgs.add_gap('a: shop: target is held', {'owner_bead': 'k-1', 'basis': 'seen live'}, self.docs)
        added = by_key(cgs.load_gaps(self.docs))['a: shop: target is held']
        self.assertEqual((added['state'], added['owner_bead'], added['priority'], added['basis']),
                         ('open', 'k-1', 3, 'seen live'))
        for key, fields in (('a: 1', {'owner_bead': 'k-1'}), ('a: new', {}), ('no family', {'owner_bead': 'k-1'})):
            with self.assertRaises(ValueError):
                cgs.add_gap(key, fields, self.docs)

    def test_add_gap_pins_the_feature_id_of_its_feature(self):
        cgs.save({'bead': 'b', 'gaps': [gap('a', '1', feature_id='a.first-123456',
                                             scorecard_rows=['a: r'])]}, self.docs)
        cgs.add_gap('a: shop: target is held', {'owner_bead': 'k-1', 'scorecard_rows': ['a: r']}, self.docs)
        cgs.add_gap('a: alone', {'owner_bead': 'k-1'}, self.docs)
        gaps = by_key(cgs.load_gaps(self.docs))
        self.assertEqual(gaps['a: shop: target is held']['feature_id'], 'a.first-123456')
        self.assertRegex(gaps['a: alone']['feature_id'], r'^a\.alone-[0-9a-f]{6}$')

    def test_large_family_splits_and_loads_in_order(self):
        doc = {'bead': 'b', 'gaps': [gap('big', str(n), evidence='x' * 400) for n in range(10)]}
        cgs.save(doc, self.docs, split_bytes=1500)
        names = sorted(p.name for p in (self.docs / 'feature-census-gaps').glob('big*.json'))
        self.assertGreater(len(names), 1)
        self.assertEqual([g['scenario'] for g in cgs.load_gaps(self.docs)], [str(n) for n in range(10)])

    def test_verify_detects_lost_gap(self):
        doc = legacy_doc()
        write_legacy(self.docs, doc)
        cgs.migrate(self.docs)
        against = by_key(doc['gaps'])
        self.assertEqual(cgs.problems(self.docs, against=against), [])
        against['z: gone'] = gap('z', 'gone')
        self.assertIn("lost gap 'z: gone'", cgs.problems(self.docs, against=against))

    def test_family_names_with_unsafe_characters(self):
        doc = {'bead': 'b', 'gaps': [gap('a/b.c', '1', observation_2026_01_01='o')]}
        cgs.save(doc, self.docs)
        self.assertEqual(cgs.load_gaps(self.docs, full=True), doc['gaps'])

    def test_repository_register_is_consistent(self):
        if (Path(__file__).resolve().parent.parent / 'docs/feature-census-gaps').is_dir():
            self.assertEqual(cgs.problems(), [])

    def test_removed_history_field_is_tombstoned(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        newer = legacy_doc()
        del newer['gaps'][0]['observation_2026_12_02']
        newer['gaps'][0]['needs'] = 'n'
        write_legacy(self.docs, newer)
        cgs.migrate(self.docs, prefer='legacy')
        full = by_key(cgs.load(self.docs, full=True)['gaps'])
        self.assertNotIn('observation_2026_12_02', full['a: 1'])
        self.assertEqual(full['a: 1']['needs'], 'n')

    def test_set_null_removes_history_field(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        cgs.set_fields('a: 1', {'observation_2026_12_02': None}, self.docs)
        full = by_key(cgs.load(self.docs, full=True)['gaps'])
        self.assertNotIn('observation_2026_12_02', full['a: 1'])

    def test_problems_can_ignore_extra_gaps(self):
        write_legacy(self.docs, legacy_doc())
        cgs.migrate(self.docs)
        cgs.save({'gaps': [gap('z', '9')]}, self.docs)
        self.assertTrue(cgs.problems(self.docs, against={}))
        self.assertEqual(cgs.problems(self.docs, against={}, ignore_extra=True), [])


class ChartFieldsTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.docs = Path(self._tmp.name)
        cgs.save({'bead': 'b-0', 'gaps': [gap('a', '1')]}, self.docs)

    def test_a_charted_gap_needs_unknowns_and_verdict(self):
        before = snapshot(self.docs)
        with self.assertRaisesRegex(ValueError, 'chart_unknowns, chart_kuluu'):
            cgs.set_fields('a: 1', {'state': 'charted 2027-01-01'}, docs=self.docs)
        with self.assertRaisesRegex(ValueError, 'needs chart_unknowns$'):
            cgs.set_fields('a: 1', {'state': 'charted', 'chart_unknowns': [' '], 'chart_kuluu': 'same'},
                           docs=self.docs)
        self.assertEqual(snapshot(self.docs), before)
        cgs.set_fields('a: 1', {'state': 'charted', 'chart_unknowns': ['x'], 'chart_kuluu': 'unknown'},
                       docs=self.docs)
        with self.assertRaisesRegex(ValueError, 'needs chart_kuluu$'):
            cgs.set_fields('a: 1', {'chart_kuluu': None}, docs=self.docs)

    def test_a_scored_gap_with_a_chart_needs_chart_held(self):
        with self.assertRaisesRegex(ValueError, 'needs chart_held$'):
            cgs.set_fields('a: 1', {'state': 'scored', 'chart': 'docs/charts/x.md'}, docs=self.docs)
        cgs.set_fields('a: 1', {'state': 'scored', 'chart': 'docs/charts/x.md', 'chart_held': False},
                       docs=self.docs)

    def test_a_scored_gap_without_a_chart_needs_nothing(self):
        cgs.set_fields('a: 1', {'state': 'scored'}, docs=self.docs)

    def test_add_refuses_an_incomplete_charted_gap(self):
        before = snapshot(self.docs)
        with self.assertRaisesRegex(ValueError, 'chart_unknowns, chart_kuluu'):
            cgs.add_gap('a: 2', {'owner_bead': 'b-1', 'state': 'charted'}, docs=self.docs)
        self.assertEqual(snapshot(self.docs), before)


class ValueTest(unittest.TestCase):
    def test_a_list_needs_the_json_prefix(self):
        self.assertEqual(cgs._value('json:["a"]'), ['a'])
        self.assertEqual(cgs._value('[observe] text'), '[observe] text')
        with self.assertRaisesRegex(SystemExit, 'json:'):
            cgs._value('["a"]')


if __name__ == '__main__':
    unittest.main()
