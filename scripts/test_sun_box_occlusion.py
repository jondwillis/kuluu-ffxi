import sys, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import sun_box_occlusion as sbo

SKY, DARK, SUN = (200, 200, 220), (30, 40, 30), (255, 255, 255)


def frame(width, height, edge_x=None, edge_y=None):
    """Sky with dark scenery left of edge_x or above edge_y, and a bright sun disc."""
    def get(x, y):
        if edge_x is not None and x < edge_x:
            return DARK
        if edge_y is not None and y < edge_y:
            return DARK
        return SUN if abs(x - 100) < 6 and abs(y - 60) < 6 else SKY
    return get, [width, height]


class OcclusionTest(unittest.TestCase):
    BOX = [60, 38, 140, 83]  # 80x45 around (100, 60)

    def test_fractions(self):
        for edge, want in ((None, 0.0), (80, 0.25), (100, 0.5), (140, 1.0)):
            get, size = frame(200, 120, edge_x=edge)
            got = sbo.measure(get, size, self.BOX, size, sky_luma=sbo.luma(SKY))["hidden"]
            self.assertAlmostEqual(got, want, delta=0.02, msg=f"edge {edge}")

    def test_sun_disc_not_hidden(self):
        get, size = frame(200, 120)
        self.assertEqual(sbo.measure(get, size, self.BOX, size, sky_luma=sbo.luma(SKY))["hidden"], 0.0)

    def test_ring_sky_estimate(self):
        get, size = frame(200, 120, edge_x=100)
        got = sbo.measure(get, size, self.BOX, size)
        self.assertAlmostEqual(got["sky_luma"], sbo.luma(SKY), delta=1)
        self.assertAlmostEqual(got["hidden"], 0.5, delta=0.02)

    def test_scaling_and_offscreen(self):
        get, size = frame(400, 240, edge_x=200)
        got = sbo.measure(get, size, self.BOX, [200, 120], sky_luma=sbo.luma(SKY))
        self.assertAlmostEqual(got["hidden"], 0.5, delta=0.02)
        top = sbo.measure(*frame(200, 120), [60, -30, 140, 15], [200, 120], sky_luma=sbo.luma(SKY))
        self.assertAlmostEqual(top["hidden"], 2 / 3, delta=0.02)
        gone = sbo.measure(*frame(200, 120), [300, 10, 380, 55], [200, 120], sky_luma=1)
        self.assertEqual(gone["hidden"], 1.0)

    def test_classes_with_sea_and_dim_sky(self):
        # dim sky (second side): ridge is not 40 luma below it, sea is brighter than the midpoint
        sky, ridge, sea = (60, 70, 90), (40, 55, 50), (50, 120, 130)
        def get(x, y):
            return ridge if x < 80 else (sea if y > 70 else sky)
        size = [200, 120]
        patches = {"sky": [0.8, 0.05, 0.1, 0.1], "ridge": [0.05, 0.4, 0.1, 0.1], "sea": [0.8, 0.8, 0.1, 0.1]}
        got = sbo.measure_classes(get, size, self.BOX, size, patches)
        self.assertAlmostEqual(got["hidden"], 0.25 + 0.75 * (83 - 70) / 45, delta=0.03)
        self.assertEqual(sbo.measure(get, size, self.BOX, size, sky_luma=sbo.luma(sky))["hidden"], 0.0)  # fixed margin misses the dim ridge

    def test_normalized_patches_scale_with_frame(self):
        sky = (200, 200, 220)
        def get(x, y):
            return DARK if y > 100 else sky
        a = sbo.mean_rgb(get, [0.1, 0.1, 0.2, 0.2], [200, 120])
        b = sbo.mean_rgb(get, [0.1, 0.1, 0.2, 0.2], [400, 240])
        self.assertEqual(a, b)
        c = sbo.mean_rgb(get, [20, 12, 40, 24], [400, 240], patch_frame=(200, 120))
        self.assertEqual(a, c)

    def test_load_frame_and_cli(self):
        import json, tempfile
        from PIL import Image
        with tempfile.TemporaryDirectory() as d:
            img = Image.new("RGB", (200, 120), SKY)
            img.paste(DARK, (0, 0, 100, 120))
            png = Path(d) / "f_ref.png"
            img.save(png)
            get, size = sbo.load_frame(png)
            self.assertEqual(get(10, 10), DARK)
            box = {"left": 60, "top": 38, "right": 140, "bottom": 83, "matches_sun": True}
            (Path(d) / "sun_box.json").write_text(json.dumps(
                {"ref": {"samples": [{"box": box, "sun": {"target_size_px": [200, 120]}}]}}))
            args = sbo.argparse.Namespace(dir=d, sky_patch=[0.8, 0.05, 0.1, 0.1], ridge_patch=[0.05, 0.4, 0.1, 0.1],
                                          sea_patch=None, sky_rgb=None, patch_frame=None, margin=40.0)
            results, missing = sbo.run_capture(args)
            self.assertFalse(missing)
            self.assertAlmostEqual(results["f_ref.png"]["hidden"], 0.5, delta=0.02)

    def test_live_frames_if_present(self):
        """w407 frames (host-local) must reproduce the scored fractions within 0.03."""
        root = Path(__file__).parent.parent / "build/survey-131d-w407"
        cases = (("r2_20", "ref", 0.326), ("r2_20", "kuluu", 0.296), ("r2_22", "ref", 0.493),
                 ("r2_23", "kuluu", 0.529), ("r2_42", "ref", 0.999), ("r2_50", "kuluu", 0.942))
        if not (root / "r2_20" / "f_ref.png").exists():
            self.skipTest("w407 frames not on this host")
        import json
        patches = {"sky": [740, 80, 60, 40], "ridge": [850, 290, 60, 25], "sea": [820, 430, 80, 30]}
        for d, side, want in cases:
            data = json.loads((root / d / "sun_box.json").read_text())
            box, tsize = sbo.box_sample(data, side)
            get, size = sbo.load_frame(root / d / f"f_{side}.png")
            got = sbo.measure_classes(get, size, box, tsize, patches, (1280, 720))["hidden"]
            self.assertAlmostEqual(got, want, delta=0.03, msg=f"{d} {side}")


if __name__ == "__main__":
    unittest.main()
