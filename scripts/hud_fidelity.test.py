#!/usr/bin/env python3
"""Controls for the HUD fidelity measures in hud_fidelity.py."""
import importlib.util
import unittest
from pathlib import Path

from PIL import Image, ImageDraw

SPEC = importlib.util.spec_from_file_location('hud_fidelity', Path(__file__).with_name('hud_fidelity.py'))
hf = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hf)


def label(background, outlined):
    image = Image.new('RGB', (60, 20), background)
    draw = ImageDraw.Draw(image)
    if outlined:
        for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            draw.text((5 + dx, 4 + dy), 'Solo', fill=(10, 10, 25))
    draw.text((5, 4), 'Solo', fill=(255, 255, 255))
    return image


class EdgeContrast(unittest.TestCase):
    BOX = [3, 2, 41, 17]

    def test_plain_light_text_on_light_background_fails(self):
        self.assertLess(hf.surround_contrast(label((200, 200, 200), False), self.BOX, 1.0), hf.SURROUND_MIN)

    def test_outline_makes_light_text_readable_on_light_background(self):
        self.assertGreater(hf.surround_contrast(label((200, 200, 200), True), self.BOX, 1.0), hf.SURROUND_MIN)

    def test_light_text_on_dark_fill_passes(self):
        self.assertGreater(hf.surround_contrast(label((40, 40, 80), False), self.BOX, 1.0), hf.SURROUND_MIN)

    def test_percentile_ratio_passes_a_drop_shadow_the_edge_measure_judges(self):
        # Why the edge measure exists: the percentile ratio counts a 1 px drop
        # shadow as background, so it passes text the eye reads poorly.
        image = Image.new('RGB', (60, 20), (200, 200, 200))
        draw = ImageDraw.Draw(image)
        draw.text((6, 5), 'Solo', fill=(10, 10, 25))
        draw.text((5, 4), 'Solo', fill=(255, 255, 255))
        self.assertGreater(hf.text_contrast(image, self.BOX, 1.0), hf.CONTRAST_MIN)
        self.assertLess(
            hf.surround_contrast(image, self.BOX, 1.0),
            hf.surround_contrast(label((200, 200, 200), True), self.BOX, 1.0),
        )

    def test_foreground_mask_ignores_a_bright_colored_bar(self):
        image = label((200, 200, 200), True)
        ImageDraw.Draw(image).rectangle((5, 15, 41, 17), fill=(50, 255, 50))
        self.assertGreater(hf.surround_contrast(image, self.BOX, 1.0, [255, 255, 255]), hf.SURROUND_MIN)

    def test_expected_color_does_not_excuse_unoutlined_text(self):
        self.assertLess(hf.surround_contrast(label((200, 200, 200), False), self.BOX, 1.0,
                                            [255, 255, 255]), hf.SURROUND_MIN)

    def test_absent_expected_glyphs_fail(self):
        image = Image.new('RGB', (60, 20), (50, 255, 50))
        self.assertEqual(hf.surround_contrast(image, self.BOX, 1.0, [255, 255, 255]), 0.0)

    def test_colored_foreground_is_supported(self):
        image = Image.new('RGB', (60, 20), (30, 30, 30))
        ImageDraw.Draw(image).text((5, 4), 'Solo', fill=(255, 255, 0))
        self.assertGreater(hf.surround_contrast(image, self.BOX, 1.0, [255, 255, 0]), hf.SURROUND_MIN)


class Similarity(unittest.TestCase):
    def test_identical_crops_score_one_and_different_crops_lower(self):
        a = [[(x * 7 + y * 3) % 256 for x in range(16)] for y in range(16)]
        self.assertAlmostEqual(hf.ssim(a, a), 1.0, places=6)
        b = [[255 - v for v in row] for row in a]
        self.assertLess(hf.ssim(a, b), 0.5)


class OpaqueBand(unittest.TestCase):
    def test_band_keeps_the_lower_forty_percent_of_a_panel(self):
        self.assertEqual(hf.opaque_band([0, 100, 50, 200]), [0, 160.0, 50, 200])


class Geometry(unittest.TestCase):
    def test_center_spanning_box_stretches_and_corner_box_keeps_size(self):
        chat = hf.project([16, 539, 1149, 702], (1280, 720), (1920, 1080), 1.0)
        self.assertEqual(chat, [16, 899, 1789, 1062])
        solo = hf.project([1152, 671, 1263, 702], (1280, 720), (1920, 1080), 1.0)
        self.assertEqual(solo, [1792, 1031, 1903, 1062])


if __name__ == '__main__':
    unittest.main()
