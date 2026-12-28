import re
import unittest
from unittest import mock

import parity_dashboard
import parity_scorecard


def charted(**extra):
    return {'family': 'f', 'scenario': 's', 'state': 'charted 2026-12-27', 'owner_bead': 'k-1', 'priority': 3,
            'chart': 'docs/charts/f.md#s', 'chart_game': parity_scorecard.baseline_game(), 'chart_kuluu': 'differs',
            'chart_unknowns': ['the sound'], **extra}


class ParityDashboard(unittest.TestCase):
    def test_a_charted_gap_is_not_open_and_carries_its_chart(self):
        gap = charted()
        unresolved = {id(g) for g in parity_scorecard.open_gaps([gap])}
        record = parity_dashboard.gap_record(gap, unresolved, {}, {})
        self.assertEqual((record['kind'], record['open'], record['wait']), ('charted', False, None))
        self.assertEqual((record['chart_kuluu'], record['chart_unknowns']), ('differs', ['the sound']))

    def test_a_chart_of_another_game_version_counts_as_open(self):
        gap = charted(chart_game='0_0')
        self.assertEqual(parity_scorecard.open_gaps([gap]), [gap])

    def test_the_page_defines_a_colour_for_every_gap_state_and_wait_class(self):
        page = parity_dashboard.TEMPLATE.read_text()
        for name in [f'g-{state}' for state in parity_scorecard.GAP_STATES] + [
                'w-' + re.sub(r'\s+', '-', wait) for wait in parity_dashboard.WAIT_TEXT]:
            self.assertIn(f'--{name}:', page)

    def test_the_page_tells_every_chart_verdict_apart(self):
        page = parity_dashboard.TEMPLATE.read_text()
        for verdict in parity_scorecard.CHART_KULUU:
            self.assertIn(f'.read-{verdict} {{ --read:', page)
            self.assertIn(f"'read-{verdict}': '", page)

    def test_the_landed_queue_reads_notes_that_the_page_leaves_out(self):
        listed = [{'id': 'k-1', 'status': 'open', 'notes': 'w 2026-12-13 landed check: passed.'}]
        with mock.patch.object(parity_dashboard, 'bd_json', side_effect=[[], listed]):
            beads = parity_dashboard.load_beads()
        with mock.patch.object(parity_scorecard, 'cited_beads', return_value={'k-1': 'aaa1'}), \
                mock.patch.object(parity_scorecard, 'commit_dates', return_value={'aaa1': '2026-12-02'}):
            self.assertEqual(parity_dashboard.landed_data([], {'k-1': beads[0]}), [])
        self.assertNotIn('notes', parity_dashboard.page_bead(beads[0]))


if __name__ == '__main__':
    unittest.main()
