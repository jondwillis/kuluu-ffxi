import unittest

import discovery_audit_totals as totals


def _audit():
    return {
        'totals': {'candidates': 3, 'by_disposition': {'gap': 1, 'observed': 2}},
        'unresolved_owner_beads': [],
        'surfaces': {
            'commands': {
                'source': 'docs/commands.json',
                'candidate_count': 3,
                'counts_by_disposition': {'gap': 1, 'observed': 2},
                'candidates': [{'disposition': 'observed'}, {'disposition': 'observed'}, {'disposition': 'gap'}],
            },
        },
    }


def _completeness():
    return {'coverage_units': {'discovery_audit': {
        'candidates': 3, 'by_disposition': {'gap': 1, 'observed': 2},
        'by_surface': {'commands': 3}, 'unresolved_owner_beads': []}}}


MD = '| [Commands](commands.json) | 3 names | note | 2 observed, 1 gap (`/?`) |\n'


class Totals(unittest.TestCase):
    def test_consistent_copies_pass(self):
        self.assertEqual(totals.problems(_audit(), _completeness(), MD), [])

    def test_promotion_makes_every_copy_stale(self):
        audit = _audit()
        audit['surfaces']['commands']['candidates'][2]['disposition'] = 'observed'
        found = totals.problems(audit, _completeness(), MD)
        self.assertTrue(any('totals' in p for p in found))
        self.assertTrue(any('counts_by_disposition' in p for p in found))
        self.assertTrue(any('feature-census-completeness' in p for p in found))
        self.assertTrue(any('feature-census.md' in p for p in found))

    def test_apply_rewrites_every_copy(self):
        audit = _audit()
        audit['surfaces']['commands']['candidates'][2]['disposition'] = 'observed'
        audit, completeness, md = totals.apply(audit, _completeness(), MD)
        self.assertEqual(totals.problems(audit, completeness, md), [])
        self.assertTrue(md.startswith('| [Commands](commands.json) | 3 names | note | 3 observed |'))

    def test_missing_table_row_is_reported(self):
        found = totals.problems(_audit(), _completeness(), '')
        self.assertEqual(found, [f'{totals.CENSUS_MD} has no Discovery coverage row for surface commands'])

    def test_cell_parses_hyphenated_dispositions(self):
        self.assertEqual(totals.parse_cell('1,166 shared mechanism, 3 excluded host-only'),
                         {'shared-mechanism': 1166, 'excluded': 3})


if __name__ == '__main__':
    unittest.main()
