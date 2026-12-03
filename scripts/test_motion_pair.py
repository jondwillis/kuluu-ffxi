import json, os, sys, tempfile, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
try:
    import numpy as np
    from PIL import Image
    import motion_pair
except ImportError:
    np = None


def load(p):
    with open(p) as fh:
        return json.load(fh)


def write_seq(d, n, start, dx, size=(120, 90), step=1):
    os.makedirs(d, exist_ok=True)
    for i in range(n):
        im = np.zeros((size[1], size[0], 3), dtype=np.uint8)
        if i >= start:
            x = 10 + (i - start) * dx
            im[40:46, x:x + 6] = 255
        Image.fromarray(im).save(os.path.join(d, f"f{i:03d}.png"))


@unittest.skipIf(np is None, "numpy or Pillow missing")
class MotionPairTest(unittest.TestCase):
    def test_aligns_on_start_and_traces_path(self):
        with tempfile.TemporaryDirectory() as t:
            write_seq(f"{t}/ref", 14, 4, 8)
            write_seq(f"{t}/kul", 12, 2, 8)
            motion_pair.main(["--ref", f"{t}/ref", "--kuluu", f"{t}/kul", "--out", f"{t}/o", "--size", "120x90"])
            s = load(f"{t}/o/summary.json")
            self.assertEqual((s["ref"]["start"], s["kuluu"]["start"]), (4, 2))
            self.assertEqual(len(s["pairs"]), 10)
            self.assertAlmostEqual(s["ref_path"]["mean_step"], 8.0, delta=0.6)
            self.assertAlmostEqual(s["blob_gap_px_mean"], 0.0, delta=0.6)
            self.assertTrue(os.path.getsize(f"{t}/o/sheet.png") > 0)
            self.assertTrue(os.path.exists(f"{t}/o/trace.png"))

    def test_speed_difference_shows_in_path(self):
        with tempfile.TemporaryDirectory() as t:
            write_seq(f"{t}/ref", 10, 1, 8)
            write_seq(f"{t}/kul", 10, 1, 4)
            motion_pair.main(["--ref", f"{t}/ref", "--kuluu", f"{t}/kul", "--out", f"{t}/o", "--size", "120x90"])
            s = load(f"{t}/o/summary.json")
            self.assertGreater(s["ref_path"]["length"], 1.7 * s["kuluu_path"]["length"])

    def test_time_pairing_across_frame_rates(self):
        t_ref = [i * 0.2 for i in range(6)]
        t_kul = [i * 0.1 for i in range(12)]
        self.assertEqual(motion_pair.pair_indices(t_ref, t_kul, 1, 2)[:3], [(1, 2), (2, 4), (3, 6)])

    def test_no_start_exits(self):
        with tempfile.TemporaryDirectory() as t:
            write_seq(f"{t}/ref", 5, 99, 4)
            write_seq(f"{t}/kul", 5, 99, 4)
            with self.assertRaises(SystemExit):
                motion_pair.main(["--ref", f"{t}/ref", "--kuluu", f"{t}/kul", "--out", f"{t}/o"])


if __name__ == "__main__":
    unittest.main()
