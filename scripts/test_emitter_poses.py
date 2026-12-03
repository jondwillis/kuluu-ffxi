import math
import unittest

import collision_obstacles as co
import emitter_poses as ep

GEN = [
    "#FILE\t202\tROM/0/115.DAT\tabc",
    "/f_la/effe/wata/wta2\twta2\twat1\t0x0E\t10.000\t5.000\t10.000\t0x00000000",
    "/f_la/effe/wata/wta2\twta2\twat1\t0x0E\t10.000\t5.000\t10.000\t0x00000000",
    "/h_gu/effe/ekn1/wave\twave\twave\t0x2C\t-40.000\t5.000\t0.000\t0x00000000",
]


def floor(x0, z0, x1, z1, y):
    return [((x0, y, z0), (x1, y, z0), (x1, y, z1)), ((x0, y, z0), (x1, y, z1), (x0, y, z1))]


class EmitterPoses(unittest.TestCase):
    def test_parse_collapses_duplicates_and_filters(self):
        info, gens = ep.read_generators(GEN)
        self.assertEqual(info["sha256"], "abc")
        self.assertEqual(len(gens), 2)
        self.assertEqual(gens[0]["copies"], 2)
        self.assertEqual([g["name"] for g in ep.select(gens, names={"wta2"})], ["wta2"])
        self.assertEqual([g["name"] for g in ep.select(gens, kinds={0x2C})], ["wave"])
        self.assertEqual(len(ep.select(gens, dirs={"wata"})), 1)

    def test_pose_is_on_floor_facing_emitter(self):
        info, gens = ep.read_generators(GEN[:2])
        doc = ep.build(102, info, gens, floor(-30, -30, 30, 30, 6.0))
        e = doc["emitters"][0]
        x, y, z = e["stand"]["pos"]
        self.assertAlmostEqual(y, 6.0)
        self.assertTrue(3.9 <= math.hypot(x - 10, z - 10) <= 14.1)
        self.assertEqual(e["stand"]["rotation"], co.rotation_byte(10 - x, 10 - z))
        self.assertTrue(e["pos_line"].startswith("!pos "))

    def test_no_floor_gives_no_pose(self):
        info, gens = ep.read_generators(GEN[:2])
        doc = ep.build(102, info, gens, floor(-30, -30, 30, 30, 60.0))
        self.assertIsNone(doc["emitters"][0]["stand"])


if __name__ == "__main__":
    unittest.main()
