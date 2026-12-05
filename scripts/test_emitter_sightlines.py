import argparse
import math
import unittest

import collision_obstacles as co
import emitter_sightlines as es


def floor(x0, z0, x1, z1, y):
    return [((x0, y, z0), (x1, y, z0), (x1, y, z1)), ((x0, y, z0), (x1, y, z1), (x0, y, z1))]


def wall_x(x, z0, z1, y_floor, height):
    """A vertical wall in the plane x = const, rising `height` above the floor (up is -y)."""
    top = y_floor - height
    return [((x, y_floor, z0), (x, y_floor, z1), (x, top, z1)),
            ((x, y_floor, z0), (x, top, z1), (x, top, z0))]


def opts(**kw):
    base = dict(band=(10.0, 14.0), standoff=4.0, anchor=1.3, pitch_min=-0.36, pitch_max=0.0,
                yaw_offset=12.0, min_offset=8.0, max_dy=6.0, step=1.0, top=3, prefer_sky=False)
    base.update(kw)
    return argparse.Namespace(**base)


class Geometry(unittest.TestCase):
    def test_segment_hit_both_faces_and_bounds(self):
        tri = ((0, -5, -5), (0, -5, 5), (0, 5, 0))
        self.assertAlmostEqual(es.segment_hit((-1, 0, 0), (2, 0, 0), tri), 0.5)
        self.assertAlmostEqual(es.segment_hit((1, 0, 0), (-2, 0, 0), tri), 0.5)
        self.assertIsNone(es.segment_hit((-3, 0, 0), (2, 0, 0), tri))  # stops short
        self.assertIsNone(es.segment_hit((-1, 0, 9), (2, 0, 0), tri))  # passes beside

    def test_grid_walk_covers_every_crossed_cell(self):
        grid = es.TriGrid([])
        a, b = (0.5, 0, 0.5), (9.7, 0, 3.1)
        cells = set(grid.cells_on(a, b))
        for k in range(1001):
            f = k / 1000
            x, z = a[0] + (b[0] - a[0]) * f, a[2] + (b[2] - a[2]) * f
            self.assertIn((math.floor(x / es.CELL), math.floor(z / es.CELL)), cells)

    def test_wall_blocks_and_gap_clears(self):
        grid = es.TriGrid(wall_x(5.0, -2.0, 2.0, 0.0, 3.0))
        self.assertTrue(grid.blocked((0, -1, 0), (10, -1, 0)))
        self.assertFalse(grid.blocked((0, -1, 5), (10, -1, 5)))
        self.assertFalse(grid.blocked((0, -4, 0), (10, -4, 0)))  # over the top

    def test_eye_geometry_follows_pitch_and_byte(self):
        anchor = (0.0, -1.3, 0.0)
        eye = es.eye_for(anchor, 0, 0.0, 4.0)  # looking east: eye sits west
        self.assertAlmostEqual(eye[0], -4.0)
        self.assertAlmostEqual(eye[1], -1.3)
        eye = es.eye_for(anchor, 64, -math.atan2(1.5, 4.0), 4.0)  # south, looking down
        self.assertAlmostEqual(eye[2], 4.0)
        self.assertAlmostEqual(eye[1], -1.3 - 1.5)  # 1.5 higher, so more negative
        eye = es.eye_for(anchor, 0, 0.6, 4.0)  # looking up: floor caps the drop
        self.assertAlmostEqual(eye[1], -1.3 + es.EYE_FLOOR_BELOW_ANCHOR)
        yaw, elev = es.angles_to((0, 0, 0), (10, -10, 0), 0)
        self.assertAlmostEqual(yaw, 0.0)
        self.assertAlmostEqual(elev, math.pi / 4)

    def test_body_clearance(self):
        feet = (0.0, 0.0, 0.0)
        self.assertLess(es.body_clearance((-4, -2, 0), (10, -1, 0), feet), 0.1)
        self.assertGreater(es.body_clearance((-4, -2, 3), (10, -1, 3), feet), 2.9)


class Solve(unittest.TestCase):
    def test_pose_avoids_the_blocked_side(self):
        # Flat ground; a tall wall 3 yalms west of the target hides it from the west.
        tris = floor(-40, -40, 40, 40, 0.0) + wall_x(-3.0, -40.0, 40.0, 0.0, 6.0)
        target = (0.0, -1.0, 0.0)
        poses, n, _ = es.solve(target, tris, [], opts())
        self.assertGreater(n, 0)
        for p in poses:
            x, h, z = p["stand"]
            self.assertGreater(x, -3.0)
            self.assertAlmostEqual(h, 0.0)
            self.assertTrue(10.0 <= p["eye_distance"] <= 14.0)
            self.assertGreaterEqual(abs(p["yaw_offset_deg"]), 8.0)
            self.assertEqual(p["clear_rays"], "5/5")
            eye = p["eye"]
            self.assertFalse(es.TriGrid(tris).blocked(eye, target))

    def test_visual_mesh_occludes_too(self):
        # A visual-only screen ring around the target leaves no pose at all.
        tris = floor(-40, -40, 40, 40, 0.0)
        screen = []
        for k in range(16):
            a0, a1 = k * math.tau / 16, (k + 1) * math.tau / 16
            p0 = (2 * math.cos(a0), 2 * math.sin(a0))
            p1 = (2 * math.cos(a1), 2 * math.sin(a1))
            screen += [((p0[0], 0.0, p0[1]), (p1[0], 0.0, p1[1]), (p1[0], -8.0, p1[1])),
                       ((p0[0], 0.0, p0[1]), (p1[0], -8.0, p1[1]), (p0[0], -8.0, p0[1]))]
        poses, n, _ = es.solve((0.0, -1.0, 0.0), tris, screen, opts())
        self.assertEqual(n, 0)
        self.assertEqual(poses, [])

    def test_lines_use_pos_and_camera_view_arguments(self):
        tris = floor(-40, -40, 40, 40, 0.0)
        poses, _, _ = es.solve((0.0, -1.0, 0.0), tris, [], opts())
        p = poses[0]
        out = es.lines(p, 250, (0.0, -1.0, 0.0), 4.0)
        x, h, z = p["stand"]
        self.assertEqual(out["pos"], f"!pos {x} {h} {z} 250 {p['rot']}")
        self.assertIn(f"--look-rot {p['rot']}", out["camera_view_kuluu"])
        self.assertIn(f"--pitch {p['pitch']}", out["camera_view_reference"])
        self.assertEqual(out["render_marker"], "0.00,1.00,-0.00")
        diff = (p["rot"] - co.rotation_byte(-x, -z)) % 256
        self.assertLessEqual(min(diff, 256 - diff), 24)


if __name__ == "__main__":
    unittest.main()
