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


if __name__ == "__main__":
    unittest.main()
