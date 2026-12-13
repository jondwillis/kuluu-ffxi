"""Checks for the K.O. and timed-restore GM fixture line."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ko_revive_fixture as fixture  # noqa: E402


class KoReviveFixtureTests(unittest.TestCase):
    def test_line_arms_the_timer_before_hp_zero(self):
        line = fixture.ko_revive_line(800)
        self.assertTrue(line.startswith('!exec player:timer(800,'))
        self.assertTrue(line.endswith('player:setHP(0)'))
        self.assertLessEqual(len(line.encode()), fixture.GM_LINE_LIMIT)

    def test_negative_delay_is_refused(self):
        with self.assertRaises(ValueError):
            fixture.ko_revive_line(-1)


if __name__ == '__main__':
    unittest.main()
