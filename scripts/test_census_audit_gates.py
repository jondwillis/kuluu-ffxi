import unittest

import census_audit_gates as gates


def _gap(family, scenario, state, **extra):
    return {'family': family, 'scenario': scenario, 'state': state, **extra}


class Gate3(unittest.TestCase):
    def test_residual_link_by_bare_scenario_counts_as_linked(self):
        reg = gates.Register([
            _gap('chat', 'Parent', 'scored 2026-12-08: A paired; B split to a residual gap.'),
            _gap('chat', 'Child', 'open: B', residual_of='Parent'),
            _gap('chat', 'Orphan', 'scored: x', residual_of='chat: Renamed parent'),
            _gap('chat', 'Prose', 'scored: A paired; B not observed | Earlier: residual'),
            _gap('chat', 'Quiet', 'scored: all paired | Earlier: residual'),
            _gap('chat', 'Reviewed', 'scored: B unobserved', branch_review='2026-12-09 w: Kuluu-side'),
        ])
        out = gates.gate3(reg)
        self.assertEqual(out['open gaps'], ['chat: Child'])
        self.assertEqual(out['dangling residual_of'], ['chat: Orphan -> chat: Renamed parent'])
        self.assertEqual(out['scored states naming a branch with no linked residual gap'], ['chat: Prose'])


class Gate6(unittest.TestCase):
    def test_all_resolved_candidates_are_queued(self):
        reg = gates.Register([_gap('npc', 'A', 'scored'), _gap('npc', 'B', 'partial: x')])
        audit = {'surfaces': {'s': {'candidates': [
            {'id': 'one', 'disposition': 'gap', 'links': [{'kind': 'census_gap', 'ref': 'npc: A'}]},
            {'id': 'two', 'disposition': 'gap', 'links': [{'kind': 'census_gap', 'ref': 'B'}]},
            {'id': 'three', 'disposition': 'observed', 'links': []},
        ]}}}
        out = gates.gate6(reg, audit)
        self.assertEqual(out['gap candidates'], 2)
        self.assertEqual(out['gap candidates whose linked gaps are all resolved (re-read queue)'], ['s: one'])


class Layouts(unittest.TestCase):
    def test_september_only_witness(self):
        sept = {'binding': ['witness'], 'evidence': 'Witnessed: feature-census-menu-telemetry.json#September. Lobby.'}
        both = {'binding': ['witness'],
                'evidence': 'Witnessed: a-observations.json, feature-census-menu-telemetry.json#September. X.'}
        self.assertTrue(gates.september_only_witness(sept))
        self.assertFalse(gates.september_only_witness(both))
        self.assertFalse(gates.september_only_witness({'binding': [], 'evidence': sept['evidence']}))

    def test_later_t2n_witness_files_are_not_september(self):
        t2 = {'binding': ['witness'], 'evidence': 'Witnessed: feature-census-layout-witnesses-t2.json. X.'}
        t20 = {'binding': ['witness'], 'evidence': 'Witnessed: feature-census-layout-witnesses-t20.json. X.'}
        self.assertTrue(gates.september_only_witness(t2))
        self.assertFalse(gates.september_only_witness(t20))


if __name__ == '__main__':
    unittest.main()


class WindowsField(unittest.TestCase):
    def test_names_come_from_the_windows_list(self):
        text = b'{"menu": "x", "windows": [{"name": "equip", "hud": false}, {"name": "hpbar", "hud": true}]}'
        self.assertEqual(gates.window_field_names(text), {"equip", "hpbar"})
        self.assertEqual(gates.window_field_names(b'{"name": "other"}'), set())
