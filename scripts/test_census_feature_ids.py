import json
from pathlib import Path
import tempfile
import unittest

import census_feature_ids as ids
import census_gaps_store as gaps_store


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

    def test_long_explicit_slug_is_accepted(self):
        long_id = 'npc.event-actor-head-look-talk-start-turns-the-speaker-head-toward-the-listener-0x79-sub-2'
        gaps = [{'family': 'npc', 'scenario': 'x', 'state': 'open', 'feature_id': long_id}]
        features, errors = ids.build(gaps, [])
        self.assertEqual(errors, [])
        self.assertEqual(list(features), [long_id])

    def test_explicit_id_must_name_its_family(self):
        gaps = [{'family': 'npc', 'scenario': 'x', 'state': 'open', 'feature_id': 'audio.sound-1a2b3c'}]
        self.assertIn("does not name family 'npc'", ids.build(gaps, [])[1][0])


def candidate(cid, *links, disposition='observed'):
    return {'id': cid, 'label': cid, 'disposition': disposition,
            'links': [{'kind': kind, 'ref': ref} for kind, ref in links]}


class CandidateMapping(unittest.TestCase):
    def test_candidate_maps_to_every_linked_feature(self):
        gaps = [{'family': 'a', 'scenario': 'g1', 'state': 'open', 'scorecard_rows': ['a: r1']}]
        rows = [{'family': 'a', 'scenario': 'r1', 'status': 'matched'},
                {'family': 'a', 'scenario': 'r2', 'status': 'different'}]
        audit = {'surfaces': {'s': {'candidates': [candidate(
            'cmd.one', ('scorecard_row', 'a: r1'), ('scorecard_row', 'a: r2'), ('census_gap', 'a: g1'))]}}}
        features, mapping, errors = ids.analyze(gaps, rows, audit)
        self.assertEqual(errors, [])
        self.assertEqual(len(mapping['cmd.one']), 2)
        self.assertEqual(mapping['cmd.one'], sorted(mapping['cmd.one']))
        self.assertEqual(len(features), 2)

    def test_unlinked_candidates_are_classified_by_disposition(self):
        audit = {'surfaces': {'s': {'candidates': [
            candidate('packet.one', disposition='excluded'),
            candidate('packet.two', disposition='shared-mechanism'),
            candidate('packet.three', disposition='unresolved')]}}}
        features, mapping, errors = ids.analyze([], [], audit)
        self.assertEqual(errors, [])
        self.assertEqual(len(features), 3)
        self.assertTrue(all(len(fids) == 1 and fids[0].startswith('packet.') for fids in mapping.values()))
        report = ids.report(features, [])
        self.assertEqual(ids.totals(report), {'excluded': 1, 'shared-mechanism': 1, 'unresolved': 1})

    def test_stale_candidate_link_is_an_error(self):
        audit = {'surfaces': {'s': {'candidates': [candidate('cmd.one', ('scorecard_row', 'a: gone'))]}}}
        features, mapping, errors = ids.analyze([], [], audit)
        self.assertEqual(len(errors), 1)
        self.assertIn('does not resolve', errors[0])
        self.assertEqual(len(mapping['cmd.one']), 1)

    def test_duplicate_candidate_id_is_an_error(self):
        audit = {'surfaces': {'s': {'candidates': [candidate('cmd.one'), candidate('cmd.one')]}}}
        self.assertTrue(ids.analyze([], [], audit)[2])


class StoredIds(unittest.TestCase):
    def test_missing_and_mismatched_ids_are_reported(self):
        gaps = [{'family': 'a', 'scenario': 'g', 'state': 'open', 'scorecard_rows': ['a: r'],
                 'feature_id': 'a.first'},
                {'family': 'a', 'scenario': 'h', 'state': 'open', 'scorecard_rows': ['a: r'],
                 'feature_id': 'a.second'},
                {'family': 'a', 'scenario': 'm', 'state': 'open'}]
        rows = [{'family': 'a', 'scenario': 'r', 'status': 'matched'}]
        audit = {'surfaces': {'s': {'candidates': [candidate('cmd.one'), candidate('cmd.two')]}}}
        features, mapping, errors = ids.analyze(gaps, rows, audit)
        self.assertEqual(errors, [])
        audit['surfaces']['s']['candidates'][1]['feature_ids'] = ['a.not-the-id']
        found = ids.stored_errors(gaps, rows, audit, features, mapping)
        self.assertTrue(any("gap 'a: m' has no feature_id" in line for line in found))
        self.assertTrue(any("gap 'a: g' feature_id 'a.first'" in line for line in found))
        self.assertTrue(any("'cmd.one' has no feature_ids" in line for line in found))
        self.assertTrue(any("'cmd.two' feature_ids" in line for line in found))

    def test_alias_must_be_wellformed_and_retired(self):
        live = 'a.live-1a2b3c'
        gaps = [{'family': 'a', 'scenario': 'g', 'state': 'open', 'feature_id': live,
                 'feature_id_aliases': ['a.old-name']}]
        features, errors = ids.build(gaps, [])
        self.assertEqual(ids.stored_errors(gaps, [], None, features, {}), [])
        gaps[0]['feature_id_aliases'] = ['Bad Alias']
        self.assertTrue(ids.stored_errors(gaps, [], None, features, {}))
        gaps[0]['feature_id_aliases'] = [live]
        self.assertIn('is also a live feature ID', ids.stored_errors(gaps, [], None, features, {})[0])

    def test_pin_writes_ids_and_is_idempotent(self):
        with tempfile.TemporaryDirectory() as folder:
            docs = Path(folder)
            gaps_store.save({'bead': 'b', 'gaps': [
                {'family': 'a', 'scenario': 'g', 'state': 'open', 'scorecard_rows': ['a: r']}]}, docs)
            rows = [{'family': 'a', 'scenario': 'r', 'status': 'matched'}]
            audit_path = docs / 'audit.json'
            audit = {'surfaces': {'s': {'candidates': [candidate('cmd.one', ('census_gap', 'a: g'))]}}}
            audit_path.write_text(json.dumps(audit, indent=1), encoding='utf-8')
            doc = gaps_store.load(docs)
            self.assertEqual(ids.pin(doc, rows, audit, docs, audit_path), (1, 1, []))
            pinned_gap = gaps_store.load_gaps(docs)[0]
            self.assertRegex(pinned_gap['feature_id'], ids.ID_SHAPE)
            pinned_audit = json.loads(audit_path.read_text(encoding='utf-8'))
            cand = pinned_audit['surfaces']['s']['candidates'][0]
            self.assertEqual(cand['feature_ids'], [pinned_gap['feature_id']])
            features, mapping, errors = ids.analyze([pinned_gap], rows, pinned_audit)
            self.assertEqual(ids.stored_errors([pinned_gap], rows, pinned_audit, features, mapping), [])
            self.assertEqual(ids.pin(gaps_store.load(docs), rows, pinned_audit, docs, audit_path), (0, 0, []))

    def test_pin_refuses_when_a_link_is_stale(self):
        with tempfile.TemporaryDirectory() as folder:
            docs = Path(folder)
            gaps_store.save({'bead': 'b', 'gaps': [{'family': 'a', 'scenario': 'g', 'state': 'open'}]}, docs)
            audit_path = docs / 'audit.json'
            before = json.dumps({'surfaces': {'s': {'candidates': [candidate('cmd.one', ('scorecard_row', 'a: gone'))]}}})
            audit_path.write_text(before, encoding='utf-8')
            audit = json.loads(before)
            changed_gaps, changed_cands, errors = ids.pin(gaps_store.load(docs), [], audit, docs, audit_path)
            self.assertEqual((changed_gaps, changed_cands), (0, 0))
            self.assertTrue(errors)
            self.assertEqual(audit_path.read_text(encoding='utf-8'), before)
            self.assertNotIn('feature_id', gaps_store.load_gaps(docs)[0])

    def test_summary_reports_coverage_and_pin_counts(self):
        gaps = [{'family': 'a', 'scenario': 'g', 'state': 'open', 'scorecard_rows': ['a: r'],
                 'feature_id': 'a.g-000000'}]
        rows = [{'family': 'a', 'scenario': 'r', 'status': 'matched'}]
        audit = {'surfaces': {'s': {'candidates': [candidate('cmd.one', disposition='excluded')]}}}
        data = ids.summary(gaps, rows, audit)
        self.assertEqual(data['features'], 2)
        self.assertEqual(data['coverage'], {'matched': 1, 'excluded': 1})
        self.assertEqual((data['gaps'], data['gaps_pinned'], data['candidates'], data['candidates_pinned']),
                         (1, 1, 1, 0))
        self.assertEqual(data['candidate_only'], 1)
        self.assertEqual(data['row_only'], 0)
        self.assertEqual(len(data['errors']), 1)


if __name__ == '__main__':
    unittest.main()
