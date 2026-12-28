#!/usr/bin/env python3
"""Run: python3 docs/runsheet-scripts/test_crowd_depth_survey_b64a_w34.py"""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import crowd_depth_survey_b64a_w34 as c  # noqa: E402


class CrowdDepthTest(unittest.TestCase):
    def test_the_bodies_past_the_limit_are_the_middle_ones(self):
        bodies = c.layout()
        self.assertEqual(len(bodies), 26)
        near, far = bodies[:c.NEAR_COUNT], bodies[c.NEAR_COUNT:]
        self.assertLess(max(d for d, _ in near), min(d for d, _ in far))
        self.assertGreater(min(abs(side) for _, side in near), max(abs(side) for _, side in far))
        self.assertEqual(len(set(bodies)), len(bodies))

    def test_a_packet_holds_its_own_place(self):
        files = dict(c.packets((100.0, -2.0, 50.0)))
        self.assertEqual(len(files), 52)
        # Wire order is x, height, north: the live reference read the bodies back this way.
        x, height, north = struct.unpack_from('<fff', files['c24.bin'], 12)
        self.assertEqual((x, height, north), (107.5, -2.0, 50.0))


if __name__ == '__main__':
    unittest.main()
