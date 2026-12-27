#!/usr/bin/env python3
"""Run: python3 docs/runsheet-scripts/test_displacement_sample_survey_b64a_w33.py"""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import displacement_sample_survey_b64a_w33 as d  # noqa: E402


class SummarizeTest(unittest.TestCase):
    def test_motion_bounds_and_distance(self):
        rows = [(0.0, 0, 0, 0), (0.1, 0, 0, 0), (0.2, 0.5, 0, 0), (0.3, 1.4, 0, 0), (0.4, 1.4, 0, 0)]
        out = d.summarize(rows)
        self.assertEqual((out['distance'], out['start_s'], out['seconds']), (1.4, 0.1, 0.2))
        self.assertEqual(out['max_gap_s'], 0.1)

    def test_still_character(self):
        self.assertFalse(d.summarize([(0.0, 1, 2, 3), (0.1, 1, 2, 3)])['moved'])


if __name__ == '__main__':
    unittest.main()
