"""Tests for ink_metrics.py on images drawn here. Run: python3 scripts/test_ink_metrics.py"""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

try:
    from PIL import Image, ImageDraw

    import ink_metrics
except ImportError:
    ink_metrics = None

SIZE = (60, 60)
BACKGROUND = (20, 20, 40)
INK = (240, 240, 240)
CROP = (0, 0, 60, 60)


def canvas(*boxes, color=INK):
    """An image with filled [x0, x1) by [y0, y1) boxes."""
    image = Image.new("RGB", SIZE, BACKGROUND)
    draw = ImageDraw.Draw(image)
    for x0, y0, x1, y1 in boxes:
        draw.rectangle((x0, y0, x1 - 1, y1 - 1), fill=color)
    return image


def text_row(top, height=10, stem=2, left=10, count=5, step=8):
    """Vertical bars of a known thickness, as the letters of one row."""
    return [(left + i * step, top, left + i * step + stem, top + height) for i in range(count)]


@unittest.skipIf(ink_metrics is None, "Pillow missing")
class Measure(unittest.TestCase):
    def test_width_cap_and_stem_of_known_bars(self):
        got = ink_metrics.measure(canvas(*text_row(20, height=12, stem=3)), CROP)
        self.assertEqual((got["width"], got["cap"], got["x"], got["y"]), (35, 12, 10, 20))
        self.assertAlmostEqual(got["stem"], 3.0)
        self.assertIsNone(got["pitch"])
        self.assertFalse(got["touches_edge"])

    def test_partial_coverage_adds_to_the_stem(self):
        image = canvas(*text_row(20, stem=2))
        half = (110, 110, 120)
        ImageDraw.Draw(image).line((12, 20, 12, 29), fill=half)
        got = ink_metrics.measure(image, CROP)
        partial = (ink_metrics.luma(half) - ink_metrics.luma(BACKGROUND)) / (
            ink_metrics.luma(INK) - ink_metrics.luma(BACKGROUND))
        self.assertAlmostEqual(got["stem"], 2.0 + partial / 5)

    def test_wide_runs_are_not_stems(self):
        self.assertIsNone(ink_metrics.measure(canvas((10, 20, 40, 30)), CROP)["stem"])

    def test_pitch_of_known_rows(self):
        image = canvas(*text_row(8), *text_row(26), *text_row(44))
        got = ink_metrics.measure(image, CROP)
        self.assertEqual((got["rows"], got["pitch"], got["cap"]), (3, 18, 10))

    def test_descender_is_not_part_of_the_cap_or_the_baseline(self):
        image = canvas(*text_row(8), (10, 18, 11, 21), *text_row(26))
        got = ink_metrics.measure(image, CROP)
        self.assertEqual((got["cap"], got["pitch"]), (10, 18))

    def test_parted_dot_joins_its_row(self):
        got = ink_metrics.measure(canvas(*text_row(20), (10, 17, 12, 19)), CROP)
        self.assertEqual((got["rows"], got["cap"]), (1, 13))

    def test_ink_on_the_crop_edge_is_reported(self):
        self.assertTrue(ink_metrics.measure(canvas(*text_row(20)), (10, 0, 60, 60))["touches_edge"])

    def test_crop_without_ink(self):
        for image in (canvas(), canvas(*text_row(20), color=(35, 35, 55))):
            with self.assertRaisesRegex(ink_metrics.InkError, "holds no ink"):
                ink_metrics.measure(image, CROP)

    def test_crop_outside_the_frame(self):
        for crop in ((0, 0, 61, 60), (-1, 0, 10, 10), (10, 10, 10, 20)):
            with self.assertRaisesRegex(ink_metrics.InkError, "outside"):
                ink_metrics.measure(canvas(*text_row(20)), crop)


@unittest.skipIf(ink_metrics is None, "Pillow missing")
class Cli(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.ref = str(self.root / "ref.png")
        self.frame = str(self.root / "kuluu.png")
        canvas(*text_row(8, stem=2, step=10), *text_row(28, stem=2, step=10)).save(self.ref)
        canvas(*text_row(8, height=9, stem=3), *text_row(26, height=9, stem=3)).save(self.frame)

    def run_cli(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = ink_metrics.main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def test_json_ratios(self):
        code, out, _ = self.run_cli(self.frame, "--crop", "0,0,60,60", "--ref", self.ref, "--json")
        self.assertEqual(code, 0)
        ratio = json.loads(out)["crops"][0]["ratio"]
        self.assertEqual(ratio, {"width": round(35 / 42, 2), "cap": 0.9, "pitch": 0.9, "stem": 1.5})

    def test_text_names_the_rule_and_the_ratios(self):
        code, out, _ = self.run_cli(self.frame, "--crop", "0,0,60,60", "--ref", self.ref)
        self.assertEqual(code, 0)
        self.assertIn("background = crop median luma", out)
        self.assertIn("ratio width 0.83 cap 0.90 pitch 0.90 stem 1.50", out)

    def test_crop_list(self):
        listing = self.root / "crops.json"
        listing.write_text(json.dumps({"crops": [
            {"name": "first", "crop": [0, 0, 60, 22], "ref_crop": [0, 0, 60, 24]},
            {"name": "alone", "crop": [0, 22, 60, 60], "frame": self.ref},
        ]}))
        code, out, _ = self.run_cli(self.frame, "--list", str(listing), "--json")
        self.assertEqual(code, 1)
        code, out, _ = self.run_cli(self.frame, "--list", str(listing), "--ref", self.ref, "--json")
        self.assertEqual(code, 0)
        crops = json.loads(out)["crops"]
        self.assertEqual([crop["name"] for crop in crops], ["first", "alone"])
        self.assertIsNone(crops[0]["ratio"]["pitch"])

    def test_failures_print_no_values(self):
        for argv, message in (
            (["--crop", "50,48,60,60"], "holds no ink"),
            (["--crop", "0,0,200,60"], "outside"),
            (["--crop", "0,0,60"], "four integers"),
            (["--crop", "0,0,60,60", "--ref-crop", "0,0,60,60"], "no reference frame"),
        ):
            code, out, err = self.run_cli(self.frame, *argv)
            self.assertEqual((code, out), (1, ""), argv)
            self.assertIn(message, err)

    def test_missing_frame(self):
        code, _, err = self.run_cli(str(self.root / "none.png"), "--crop", "0,0,8,8")
        self.assertEqual(code, 1)
        self.assertIn("cannot read frame", err)


if __name__ == "__main__":
    unittest.main()
