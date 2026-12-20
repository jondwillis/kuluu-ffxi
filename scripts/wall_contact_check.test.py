"""Offline tests for wall_contact_check.py: reference traces pass, bounce shapes fail."""
import json
import math
import runpy
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
M = runpy.run_path(str(Path(__file__).with_name("wall_contact_check.py")))
Frame, evaluate, parse_trace = M["Frame"], M["evaluate"], M["parse_trace"]
FIXTURES = json.loads((ROOT / "kuluu-render-actors/src/testdata/motion_facing_wall_contact.json").read_text())


def frames_from(samples, start=0, end=None):
    """Frames from the stored reference samples; the 30 Hz clock stands in for the frame stamps."""
    out = []
    for i, s in enumerate(samples[start:end]):
        heading = round(s["heading"] * 128 / math.pi) % 256
        out.append(Frame(i / 30.0, s["position"][0], s["position"][1], s["heading"], heading,
                         s["requested"][0], s["requested"][1]))
    return out


def run_up(n=10, step=0.17):
    """A free run along +x from x = 10, one step per frame."""
    return [Frame(i / 30.0, 10 + i * step, 0.0, 0.0, 0, step / 2, 0.0) for i in range(n)]


def append(frames, x, yaw=0.0, heading=0, tx=0.085, tz=0.0, z=0.0):
    frames.append(Frame(len(frames) / 30.0, x, z, yaw, heading, tx, tz))


class ReferenceTraces(unittest.TestCase):
    def test_reference_head_on_passes(self):
        m, fails = evaluate(frames_from(FIXTURES[0]["samples"], 0, 132), "headon")
        self.assertEqual(fails, [])
        self.assertGreaterEqual(m["contact_frames"], 50)
        self.assertLess(m["contact_box"], 0.2)

    def test_reference_oblique_passes(self):
        m, fails = evaluate(frames_from(FIXTURES[2]["samples"]), "oblique")
        self.assertEqual(fails, [])
        self.assertGreaterEqual(m["contact_frames"], 30)
        self.assertLess(m["yaw_span"], 0.7)


class BounceShapes(unittest.TestCase):
    def head_on(self, yaw_of):
        fr = run_up()
        for i in range(60):
            append(fr, 11.53 + (0.17 if i % 2 else 0.0), yaw=yaw_of(i))
        return fr

    def test_still_facing_head_on_passes(self):
        m, fails = evaluate(self.head_on(lambda i: 0.0), "headon")
        self.assertEqual(fails, [])
        self.assertEqual(m["contact_yaw_span"], 0.0)

    def test_head_on_facing_flip_fails(self):
        _, fails = evaluate(self.head_on(lambda i: 0.6 if i % 2 else 1.86), "headon")
        self.assertTrue(any("facing" in f for f in fails), fails)

    def test_head_on_bounce_of_two_steps_fails(self):
        fr = run_up()
        for i in range(60):
            append(fr, 11.53 + (0.4 if i % 2 else 0.0))
        _, fails = evaluate(fr, "headon")
        self.assertTrue(any("step" in f or "spread" in f for f in fails), fails)

    def test_start_hitch_and_catch_up_frame_are_skipped(self):
        fr = [Frame(0.0, 10.0, 0.0, 0.0, 0, 0.085, 0.0), Frame(0.164, 10.545, 0.0, 0.0, 0, 0.085, 0.0),
              Frame(0.197, 11.158, 0.0, 0.0, 0, 0.085, 0.0)]
        for i in range(60):
            append(fr, 11.158 + (0.17 if i % 2 else 0.0))
            fr[-1].t = 0.197 + (i + 1) / 30.0
        _, fails = evaluate(fr, "headon")
        self.assertEqual(fails, [])

    def test_free_run_never_reached_the_wall(self):
        _, fails = evaluate(run_up(80), "headon")
        self.assertTrue(any("wall not reached" in f for f in fails), fails)

    def test_published_heading_change_fails_head_on(self):
        fr = run_up()
        for i in range(60):
            append(fr, 11.53 + (0.17 if i % 2 else 0.0), heading=0 if i < 30 else 4)
        _, fails = evaluate(fr, "headon")
        self.assertTrue(any("published heading" in f for f in fails), fails)

    def test_oblique_slide_stepping_backward_fails(self):
        fr = []
        for i in range(10):
            append(fr, 10 + i * 0.12, z=i * 0.12, tx=0.06, tz=0.06)
        z = 1.08
        for i in range(60):
            z += 0.26 if i % 2 else -0.17
            append(fr, 11.1, z=z, tx=0.06, tz=0.06)
        _, fails = evaluate(fr, "oblique")
        self.assertTrue(any("backward" in f for f in fails), fails)

    def test_no_held_key_is_reported(self):
        fr = [Frame(i / 30.0, 1.0, 1.0, 0.0, 0, 0.0, 0.0) for i in range(5)]
        _, fails = evaluate(fr, "headon")
        self.assertTrue(fails)


class Parsing(unittest.TestCase):
    LINE = ("\x1b[2m2026-12-15T09:43:07.649Z\x1b[0m TRACE kuluu_render::self_facing: rendered self facing "
            "elapsed=8.314 x=17.19 z=142.0 yaw=-1.006 travel_x=0.083 travel_z=-0.0 heading=215 moving=true free=true")

    def test_parses_a_trace_line_and_skips_others(self):
        fr = parse_trace("noise\n" + self.LINE + "\nrendered self facing broken\n")
        self.assertEqual(len(fr), 1)
        self.assertEqual((fr[0].heading, fr[0].z), (215, 142.0))


if __name__ == "__main__":
    unittest.main()
