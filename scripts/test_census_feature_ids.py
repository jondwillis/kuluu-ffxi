import unittest

import census_feature_ids as ids


class FeatureIds(unittest.TestCase):
    def test_alias_gaps_share_a_feature(self):
        gaps = [{'family': 'a', 'scenario': 'x', 'state': 'alias', 'scorecard_rows': ['a: r']},
                {'family': 'a', 'scenario': 'y', 'state': 'alias', 'scorecard_rows': ['a: r']}]
        rows = [{'family': 'a', 'scenario': 'r', 'status': 'matched'}]
        features, errors = ids.build(gaps, rows)
        self.assertEqual(errors, [])
        self.assertEqual(len(features), 1)
        self.assertEqual(len(next(iter(features.values()))['gaps']), 2)

    def test_id_is_stable_and_shaped(self):
        fid = ids.derive_id('world-render: Sun flare!')
        self.assertEqual(fid, ids.derive_id('world-render: Sun flare!'))
        self.assertRegex(fid, ids.ID_SHAPE)

    def test_same_key_gap_and_row_do_not_collide(self):
        gaps = [{'family': 'a', 'scenario': 'x', 'state': 'open'}]
        rows = [{'family': 'a', 'scenario': 'x', 'status': 'matched'}]
        features, errors = ids.build(gaps, rows)
        self.assertEqual(errors, [])
        self.assertEqual(len(features), 2)

    def test_explicit_id_merges(self):
        gaps = [{'family': 'a', 'scenario': 'x', 'state': 'open', 'feature_id': 'a.shared'}]
        rows = [{'family': 'a', 'scenario': 'r', 'status': 'matched', 'feature_id': 'a.shared'}]
        features, errors = ids.build(gaps, rows)
        self.assertEqual(list(features), ['a.shared'])

    def test_malformed_explicit_id(self):
        gaps = [{'family': 'a', 'scenario': 'x', 'state': 'open', 'feature_id': 'Bad ID'}]
        self.assertTrue(ids.build(gaps, [])[1])


if __name__ == '__main__':
    unittest.main()
