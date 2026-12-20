"""Control port selection for run-reference.py, tested without launching anything."""
from pathlib import Path
import runpy
import unittest

REFERENCE = runpy.run_path(str(Path(__file__).with_name('run-reference.py')))
choose = REFERENCE['choose_control_port']


class ControlPortSelection(unittest.TestCase):
    def test_an_explicit_port_is_kept_and_a_bad_one_is_refused(self):
        self.assertEqual(choose({'XI_CONTROL_PORT': '54311'}, free=lambda p: False), (54311, None))
        port, error = choose({'XI_CONTROL_PORT': 'abc'})
        self.assertIsNone(port)
        self.assertIn('not a port', error)

    def test_an_unset_port_skips_busy_and_leased_ports(self):
        self.assertEqual(choose({}, free=lambda p: True, leased=lambda a: (set(), set())), (54300, None))
        self.assertEqual(choose({}, free=lambda p: p != 54300, leased=lambda a: (set(), set())), (54301, None))
        self.assertEqual(choose({}, free=lambda p: True, leased=lambda a: (set(), {54300, 54301})), (54302, None))

    def test_two_launches_get_distinct_ports_when_the_first_listens(self):
        busy = set()
        first, _ = choose({}, free=lambda p: p not in busy, leased=lambda a: (set(), set()))
        busy.add(first)
        second, _ = choose({}, free=lambda p: p not in busy, leased=lambda a: (set(), set()))
        self.assertNotEqual(first, second)

    def test_the_actors_own_leased_port_comes_first(self):
        seen = []
        leased = lambda actor: seen.append(actor) or ({54311}, {54300})
        self.assertEqual(choose({'BEADS_ACTOR': 'a-w1'}, free=lambda p: True, leased=leased), (54311, None))
        self.assertEqual(seen, ['a-w1'])

    def test_a_busy_own_port_falls_back_and_no_free_port_is_refused(self):
        self.assertEqual(choose({}, free=lambda p: p != 54311, leased=lambda a: ({54311}, set())), (54300, None))
        port, error = choose({}, free=lambda p: False, leased=lambda a: (set(), set()))
        self.assertIsNone(port)
        self.assertIn('no free control port', error)


if __name__ == '__main__':
    unittest.main()
