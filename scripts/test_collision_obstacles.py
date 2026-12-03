import math
import unittest

import collision_obstacles as co


def cylinder(cx, cz, r, y0, y1, n=24):
    tris = []
    for i in range(n):
        a0, a1 = 2 * math.pi * i / n, 2 * math.pi * (i + 1) / n
        p0 = (cx + r * math.cos(a0), cz + r * math.sin(a0))
        p1 = (cx + r * math.cos(a1), cz + r * math.sin(a1))
        tris.append(((p0[0], y0, p0[1]), (p1[0], y0, p1[1]), (p1[0], y1, p1[1])))
        tris.append(((p0[0], y0, p0[1]), (p1[0], y1, p1[1]), (p0[0], y1, p0[1])))
    return tris


def floor(x0, z0, x1, z1, y):
    return [
        ((x0, y, z0), (x1, y, z0), (x1, y, z1)),
        ((x0, y, z0), (x1, y, z1), (x0, y, z1)),
    ]


class CollisionObstacles(unittest.TestCase):
    def test_cylinder_centre_and_radius(self):
        tris = cylinder(12.0, -7.0, 4.0, 0.0, 2.0) + floor(-40, -40, 40, 40, 0.0)
        cands = co.find_candidates(tris)
        self.assertEqual(len(cands), 1)
        c = cands[0]
        self.assertAlmostEqual(c["center"][0], 12.0, places=1)
        self.assertAlmostEqual(c["center"][1], -7.0, places=1)
        self.assertAlmostEqual(c["radius"], 4.0, places=1)
        px, _, pz = c["walk_in"]["pos"]
        self.assertAlmostEqual(math.hypot(px - 12.0, pz + 7.0), 10.0, delta=0.1)

    def test_png_map_is_written(self):
        import os, tempfile
        tris = cylinder(12.0, -7.0, 4.0, 0.0, 2.0) + floor(-40, -40, 40, 40, 0.0)
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "m.png")
            co.write_png(path, tris, co.find_candidates(tris), size=128)
            with open(path, "rb") as f:
                self.assertEqual(f.read(8), b"\x89PNG\r\n\x1a\n")

    def test_flat_wall_is_not_a_candidate(self):
        wall = [
            ((0, 0, 0), (10, 0, 0), (10, 3, 0)),
            ((0, 0, 0), (10, 3, 0), (0, 3, 0)),
        ]
        self.assertEqual(co.find_candidates(wall * 5), [])


if __name__ == "__main__":
    unittest.main()
