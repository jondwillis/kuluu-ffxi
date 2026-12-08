"""Synthetic-frame tests for scripts/region_motion.py (run with a Python that has numpy and Pillow)."""
import json
import os
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(__file__))
import region_motion as rm

W, H = 160, 120
RECT = [40, 30, 64, 48]


def texture(seed=1):
    return np.random.RandomState(seed).randint(0, 256, (H, 3 * W)).astype(np.uint8)


def write_frames(directory, count, shift, noise=0.0, base=None, seed=2):
    """Frames of a wide texture scrolled `shift` px per frame; the outer 30 px stay fixed."""
    base = texture() if base is None else base
    rng = np.random.RandomState(seed)
    fixed = texture(9)[:, :W]
    for i in range(count):
        view = np.roll(base, -shift * i, axis=1)[:, :W].astype(np.float64)
        frame = fixed.astype(np.float64).copy()
        frame[30:90, 40:120] = view[30:90, 40:120]
        if noise:
            frame += rng.normal(0, noise, frame.shape)
        Image.fromarray(np.clip(frame, 0, 255).astype(np.uint8)).save(
            os.path.join(directory, f"f{i:03d}.png"))
    return sorted(os.path.join(directory, n) for n in os.listdir(directory) if n.endswith(".png"))


class RegionMotionTest(unittest.TestCase):
    def run_case(self, shift, noise=0.0):
        with tempfile.TemporaryDirectory() as d:
            paths = write_frames(d, 8, shift, noise)
            times = [i * 0.5 for i in range(8)]
            return rm.measure(paths, RECT, [0, 0, 30, 30], times)

    def test_known_shift_is_recovered(self):
        res = self.run_case(5)
        self.assertTrue(res["moving"])
        self.assertTrue(all(p["dx"] == -5 and p["dy"] == 0 for p in res["pairs"]))
        self.assertAlmostEqual(res["rate_px_s"]["dx"], -10.0)
        self.assertAlmostEqual(res["rate_frac_s"]["dx"], -10.0 / 64)
        self.assertEqual(res["direction"], "left")

    def test_opposite_direction(self):
        res = self.run_case(-3)
        self.assertEqual(res["direction"], "right")
        self.assertAlmostEqual(res["rate_px_s"]["dx"], 6.0)

    def test_static_region_is_not_moving(self):
        res = self.run_case(0)
        self.assertFalse(res["moving"])
        self.assertEqual(res["direction"], "none")

    def test_noise_alone_is_not_moving_and_motion_survives_noise(self):
        self.assertFalse(self.run_case(0, noise=3.0)["moving"])
        res = self.run_case(4, noise=3.0)
        self.assertTrue(res["moving"])
        self.assertAlmostEqual(res["rate_px_s"]["dx"], -8.0, delta=0.5)

    def test_fractional_rect_matches_pixel_rect(self):
        self.assertEqual(rm.rect_pixels([0.25, 0.25, 0.4, 0.4], 160, 120), (40, 30, 64, 48))

    def test_compare(self):
        fast, slow, still = self.run_case(5), self.run_case(4), self.run_case(0)
        self.assertTrue(rm.compare(fast, fast)["within_tolerance"])
        self.assertFalse(rm.compare(fast, still)["motion_presence_agrees"])
        res = rm.compare(fast, slow)
        self.assertAlmostEqual(res["rate_ratio"], 0.8)
        self.assertFalse(res["within_tolerance"])

    def test_timestamps_json(self):
        with tempfile.TemporaryDirectory() as d:
            write_frames(d, 4, 2)
            with open(os.path.join(d, "timestamps.json"), "w") as fh:
                json.dump({"frames": [{"t_mono": 100 + i} for i in range(4)]}, fh)
            times, src = rm.frame_times(rm.expand_frames([d]))
            self.assertEqual(times, [0, 1, 2, 3])
            self.assertIn("t_mono", src)


if __name__ == "__main__":
    unittest.main()
