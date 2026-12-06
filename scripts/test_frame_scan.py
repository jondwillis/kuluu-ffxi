import json, os, sys, tempfile, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
try:
    import numpy as np
    from PIL import Image
    import frame_scan as fs
except ImportError:
    np = None


def scene(white_box=None, text=False, sky=False, seed=0):
    rng = np.random.default_rng(seed)
    im = rng.integers(20, 120, (90, 160, 3), dtype=np.uint8)
    if sky:
        im[:20, :] = 250
    if text:
        im[40:42, 10:100:2] = 255
    if white_box:
        x0, y0, x1, y1 = white_box
        im[y0:y1, x0:x1] = 255
    return im


def write(d, arrays):
    os.makedirs(d, exist_ok=True)
    for i, a in enumerate(arrays):
        Image.fromarray(a).save(os.path.join(d, f"f{i:06d}.png"))


@unittest.skipIf(np is None, "numpy or Pillow missing")
class FrameScan(unittest.TestCase):
    def run_scan(self, arrays, **kw):
        with tempfile.TemporaryDirectory() as t:
            write(t, arrays)
            return fs.scan_dir(t, **kw)

    def test_flags_solid_white_region_only(self):
        frames = [scene(seed=i) for i in range(8)]
        frames[3] = scene(white_box=(40, 20, 90, 70), seed=3)
        frames[4] = scene(white_box=(40, 20, 90, 70), seed=4)
        r = self.run_scan(frames)
        self.assertEqual(r["white_frames"], [3, 4])
        self.assertEqual(r["white_runs"][0]["frames"], 2)

    def test_thin_text_and_static_sky_do_not_flag(self):
        frames = [scene(text=True, sky=True, seed=i) for i in range(8)]
        r = self.run_scan(frames)
        self.assertEqual(r["white_frames"], [])

    def test_duplicates_make_the_capture_stale(self):
        a = scene(seed=1)
        r = self.run_scan([a, a, a, a, scene(seed=2), scene(seed=3)])
        self.assertEqual(r["duplicate_frames"], 3)
        self.assertTrue(r["stale"])
        self.assertLess(r["effective_fps"], 30)

    def test_blank_frames_are_counted(self):
        r = self.run_scan([np.zeros((90, 160, 3), np.uint8)] + [scene(seed=i) for i in range(5)])
        self.assertEqual(r["blank_frames"], 1)

    def test_times_come_from_timestamps_json(self):
        with tempfile.TemporaryDirectory() as t:
            write(t, [scene(seed=i) for i in range(3)])
            json.dump({"frames": [{"t_mono": 10.0}, {"t_mono": 10.5}, {"t_mono": 11.0}]},
                      open(os.path.join(t, "timestamps.json"), "w"))
            r = fs.scan_dir(t)
            self.assertEqual(r["time_source"], "t_mono")
            self.assertEqual(r["effective_fps"], 2.0)

    def test_crop_fractions_and_pixels(self):
        self.assertEqual(fs.parse_crop("0.5,0,1,1", (100, 40)), (50, 0, 100, 40))
        self.assertEqual(fs.parse_crop("10,5,60,30", (100, 40)), (10, 5, 60, 30))

    def test_sheet_writes_labelled_tiles(self):
        with tempfile.TemporaryDirectory() as t:
            write(t, [scene(seed=i) for i in range(6)])
            r = fs.sheet(t, os.path.join(t, "s.png"), every=2, cols=3)
            self.assertEqual(r["tiles"], 3)
            self.assertTrue(os.path.exists(os.path.join(t, "s.png")))

    def test_subject_height_fraction(self):
        bg = scene(seed=0)
        fg = bg.copy()
        fg[30:60, 70:80] = 255
        self.assertAlmostEqual(fs.subject_height(fg, bg), 30 / 90, places=2)


if __name__ == "__main__":
    unittest.main()
