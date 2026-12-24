import json, math, random, sys, tempfile, unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import pair_drive
import waypoint_walk as ww

# The Port Jeuno quay route from the landing (survey-0a90-w41 waypoints).
LANDING = (-67.7, 75.5)
ROUTE = [[-74.0, 77.0], [-89.0, 100.0], [-88.0, 112.0]]
FPS = 30.0


class World:
    """Kinematic model: a point that walks along the camera heading, with optional walls.

    `cam` is the true walk heading (math angle in the state x/y plane). The reference camera turns
    with held arrows; `arrow_sign` +1 means Arrow Left raises the heading, 0 means arrows do nothing.
    The model's key latency and tap differ from the walker's constants, so the loop must correct.
    """

    def __init__(self, x, y, cam, speed=5.3, arrow_sign=1, blocked=None, noise=0.0, seed=0,
                 latency_frames=3, tap_frames=2, lag_yd=0.15):
        self.x, self.y, self.cam = x, y, cam
        self.speed, self.sign, self.blocked = speed, arrow_sign, blocked or (lambda x, y: False)
        self.rng, self.noise = random.Random(seed), noise
        self.latency, self.tap, self.lag = latency_frames, tap_frames, lag_yd
        self.t = 0.0

    def rotate(self, key, frames):
        rate = ww.ARROW_RAD_PER_FRAME * (1 + self.rng.uniform(-self.noise, self.noise))
        direction = {"left": 1, "right": -1}.get(key, 0) * self.sign
        self.cam = ww.wrap(self.cam + direction * rate * frames)

    def advance(self, seconds):
        self.t += seconds

    def walk(self, seconds, heading=None):
        heading = self.cam if heading is None else heading
        heading += self.rng.uniform(-self.noise, self.noise) * 0.2
        dist = self.speed * seconds + self.lag
        steps = max(1, int(dist / 0.05))
        dx, dy = math.cos(heading) * dist / steps, math.sin(heading) * dist / steps
        for _ in range(steps):
            if not self.blocked(self.x + dx, self.y + dy):
                self.x, self.y = self.x + dx, self.y + dy
            elif not self.blocked(self.x + dx, self.y):
                self.x += dx
            elif not self.blocked(self.x, self.y + dy):
                self.y += dy
        self.advance(seconds)


class FakeControl:
    """The reference control commands the walker uses, on top of a World."""

    def __init__(self, world, motionlog=None, fail_on=None):
        self.world, self.motionlog, self.fail_on = world, motionlog, fail_on
        self.held, self.held_frames, self.calls = None, 0, []
        self.log()  # the real log has rows from the first frame

    def log(self):
        if self.motionlog:
            w = self.world
            ex, ez = w.x - 4 * math.cos(w.cam), w.y - 4 * math.sin(w.cam)
            Path(self.motionlog).write_text(f"1 0.033 {w.x} 11 {w.y} {ex} 9 {ez} {w.x} 11 {w.y} 1\n")

    def call(self, cmd, **args):
        self.calls.append((cmd, args))
        if cmd == self.fail_on:
            raise ConnectionError("control port closed")
        w = self.world
        if cmd == "state":
            w.advance(0.05)
            # A state heading that never matches the walk heading: the walker must not steer by it.
            return {"player": {"position": {"x": w.x, "y": w.y, "z": 11.0, "heading": w.rng.uniform(-3, 3)}}}
        if cmd == "key":
            if args["down"]:
                self.held, self.held_frames = args["key"], 0
            else:
                frames = (self.held_frames + w.latency) if self.held_frames else w.tap
                w.rotate(self.held, frames)
                self.held = None
        elif cmd == "wait":
            if self.held:
                self.held_frames += args["frames"]
            w.advance(args["frames"] / FPS)
        elif cmd == "keys":
            w.walk(args["hold_ms"] / 1000.0)
        elif cmd == "release_keys":
            self.held = None
        self.log()
        return True


class FakeDrive:
    """Kuluu key-drive on top of a World: chase_yaw is the walk heading minus pi/2."""

    key_port = 9999

    def __init__(self, world):
        self.world, self.held, self.resets, self.lines = world, None, 0, []

    def query(self, name):
        w = self.world
        w.advance(0.02)
        return {"query": name, "published_self_pose": {"pos": {"x": w.x, "y": w.y, "z": 11.0}},
                "camera": {"chase_yaw": ww.wrap(w.cam - math.pi / 2)}}

    def drive(self, msgs, sleep=None):
        for m in msgs:
            if isinstance(m, (int, float)):
                if self.held:
                    self.world.walk(m)
                continue
            self.lines.append(m)
            if "camera" in m:
                self.world.cam = ww.wrap(m["camera"]["yaw"] + math.pi / 2)
            elif m.get("down"):
                self.held = m["key"]
            elif m.get("up"):
                self.held = None
        return []

    def reset(self):
        self.resets += 1
        self.held = None


def reference_walker(world, motionlog=None, **kw):
    ctl = FakeControl(world, motionlog, kw.pop("fail_on", None))
    walker = ww.ReferenceWalker(ctl, motionlog, clock=lambda: world.t, **kw)
    return walker, ctl


def kuluu_walker(world):
    drive = FakeDrive(world)
    return ww.KuluuWalker(drive, clock=lambda: world.t, sleep=world.advance), drive


class PlanTests(unittest.TestCase):
    def test_turns_outside_deadband(self):
        kind, value = ww.plan(0, 0, 0.0, (0, 10), 1.0, ww.Params(), 5.0)
        self.assertEqual(kind, "turn")
        self.assertAlmostEqual(value, math.pi / 2)

    def test_walks_inside_deadband_with_capped_step(self):
        kind, value = ww.plan(0, 0, 0.1, (20, 0), 1.0, ww.Params(), 5.0)
        self.assertEqual((kind, value), ("walk", ww.Params().max_step_s))

    def test_deadband_widens_near_target(self):
        # 0.4 rad is outside the 0.15 deadband, but at 1.5 yd it misses by about 0.6 yd: walk it.
        far = ww.plan(0, 0, 0.4, (15, 0), 1.0, ww.Params(), 5.0)
        near = ww.plan(0, 0, 0.4, (1.5, 0), 1.0, ww.Params(), 5.0)
        self.assertEqual(far[0], "turn")
        self.assertEqual(near[0], "walk")

    def test_step_slows_near_target(self):
        _, far = ww.plan(0, 0, 0.0, (4, 0), 1.0, ww.Params(), 5.0)
        _, near = ww.plan(0, 0, 0.0, (1.2, 0), 1.0, ww.Params(), 5.0)
        self.assertAlmostEqual(far, 0.8)
        self.assertLess(near, far)
        self.assertGreaterEqual(near, ww.Params().min_step_s)

    def test_params_refuse_a_step_that_overshoots(self):
        with self.assertRaises(ww.WalkError):
            ww.Params(radius=0.2, min_step_s=0.2).check()


class TrackerTests(unittest.TestCase):
    def test_turn_the_wrong_way_flips(self):
        t = ww.HeadingTracker(estimate=0.0)
        t.after_turn(1.0, absolute=False)
        verdict = t.after_walk(ww.Pose(0, 0), ww.Pose(math.cos(-1.0), math.sin(-1.0)), None, 0.4)
        self.assertEqual(verdict, "flip")
        self.assertAlmostEqual(t.estimate, -1.0)

    def test_turn_that_does_not_steer_counts(self):
        t = ww.HeadingTracker(estimate=0.0)
        t.after_turn(1.0, absolute=False)
        self.assertEqual(t.after_walk(ww.Pose(0, 0), ww.Pose(1, 0), None, 0.4), "ineffective")
        self.assertEqual(t.ineffective, 1)

    def test_camera_reading_skips_the_lagging_step_after_a_turn(self):
        # Live 2026-12-05: the character turns toward the camera over a step, so a walk after
        # a turn drifts from the camera heading. It is not a steer failure and teaches no offset.
        t = ww.HeadingTracker(estimate=2.0)
        t.after_turn(-0.78, True)
        verdict = t.after_walk(ww.Pose(0, 0), ww.Pose(math.cos(2.9), math.sin(2.9)), 2.1, 0.4)
        self.assertIsNone(verdict)
        self.assertFalse(t.offset_known)
        self.assertAlmostEqual(t.estimate, 2.1)

    def test_absolute_offset_is_learned_from_a_clean_step(self):
        t = ww.HeadingTracker()
        t.observe_pose(ww.Pose(0, 0, cam=0.0))
        t.after_walk(ww.Pose(0, 0), ww.Pose(0, 1), 0.0, 0.4)
        self.assertAlmostEqual(t.offset, math.pi / 2)
        t.observe_pose(ww.Pose(0, 1, cam=0.5))
        self.assertAlmostEqual(t.estimate, 0.5 + math.pi / 2)

    def test_short_step_does_not_update(self):
        t = ww.HeadingTracker(estimate=1.0)
        self.assertIsNone(t.after_walk(ww.Pose(0, 0), ww.Pose(0.1, 0), None, 0.4))
        self.assertEqual(t.estimate, 1.0)


class ReferenceWalkTests(unittest.TestCase):
    def test_reaches_the_quay_from_the_landing_three_of_three(self):
        for run, cam in enumerate((0.3, 2.6, -2.0)):
            world = World(*LANDING, cam=cam, noise=0.15, seed=run)
            walker, ctl = reference_walker(world)
            trace = ww.walk_route(walker, ROUTE, ww.Params())
            self.assertEqual(trace["result"]["status"], "arrived", (run, trace["result"]))
            self.assertLessEqual(trace["result"]["final_dist"], 1.0)
            self.assertEqual(trace["result"]["waypoints_reached"], 3)
            self.assertEqual(ctl.calls[-1][0], "release_keys")
            self.assertEqual(trace["steps"][0]["action"], "probe")
            self.assertEqual(trace["heading_source"], "displacement")

    def test_motionlog_heading_needs_no_probe(self):
        with tempfile.TemporaryDirectory() as tmp:
            log = str(Path(tmp) / "motion.log")
            world = World(*LANDING, cam=2.6, noise=0.1, seed=4)
            walker, _ = reference_walker(world, log)
            trace = ww.walk_route(walker, ROUTE, ww.Params())
        self.assertEqual(trace["result"]["status"], "arrived", trace["result"])
        self.assertNotIn("probe", [s["action"] for s in trace["steps"]])
        self.assertEqual(trace["heading_source"], "motionlog")

    def test_inverted_arrow_keys_are_learned(self):
        world = World(*LANDING, cam=0.3, arrow_sign=-1, seed=2)
        walker, _ = reference_walker(world)
        trace = ww.walk_route(walker, ROUTE, ww.Params())
        self.assertEqual(trace["result"]["status"], "arrived", trace["result"])
        self.assertIn("flip", [e["event"] for e in trace["result"]["heading_events"]])
        self.assertEqual(walker.positive, "right")

    def test_arrows_that_do_not_steer_stop_with_steer_failed(self):
        world = World(*LANDING, cam=-2.0, arrow_sign=0)
        walker, _ = reference_walker(world)
        trace = ww.walk_route(walker, ROUTE, ww.Params())
        self.assertEqual(trace["result"]["status"], "steer_failed")
        self.assertEqual(ww.exit_code(trace), ww.EXIT_STUCK)

    def test_turn_uses_counted_frames_and_releases_the_arrow(self):
        world = World(0, 0, cam=0.0)
        walker, ctl = reference_walker(world)
        achieved, info = walker.turn(1.0)
        self.assertEqual(info, {"key": "left", "frames": 14})
        self.assertEqual([c[0] for c in ctl.calls], ["key", "wait", "key", "wait"])
        self.assertEqual(ctl.calls[2][1], {"key": "left", "down": False})
        self.assertAlmostEqual(achieved, 18 * ww.ARROW_RAD_PER_FRAME)
        achieved, info = walker.turn(-0.12)
        self.assertEqual((info["frames"], achieved), (0, -ww.TAP_RAD))

    def test_turn_holds_half_the_frames_at_half_the_frame_rate(self):
        walker, _ctl = reference_walker(World(0, 0, cam=0.0), fps=15)
        achieved, info = walker.turn(1.0)
        self.assertEqual(info["frames"], 5)
        self.assertAlmostEqual(achieved, 9 * 2 * ww.ARROW_RAD_PER_FRAME)

    def test_error_mid_walk_releases_keys_and_reports(self):
        world = World(*LANDING, cam=0.3)
        walker, ctl = reference_walker(world, fail_on="keys")
        trace = ww.walk_route(walker, ROUTE, ww.Params())
        self.assertEqual(trace["result"]["status"], "error")
        self.assertIn("release_keys", [c[0] for c in ctl.calls])
        self.assertEqual(ww.exit_code(trace), ww.EXIT_ERROR)


class KuluuWalkTests(unittest.TestCase):
    def test_reaches_the_quay(self):
        world = World(*LANDING, cam=1.0, speed=5.0, lag_yd=0.0)
        walker, drive = kuluu_walker(world)
        trace = ww.walk_route(walker, ROUTE, ww.Params())
        self.assertEqual(trace["result"]["status"], "arrived", trace["result"])
        self.assertEqual(drive.resets, 1)
        self.assertTrue(any("camera" in line for line in drive.lines))

    def test_collision_short_of_the_berth_reports_stuck_with_the_stop_pose(self):
        # A quay edge at y = 118 west of x = -84.1, as Kuluu met it in w41.
        world = World(-88.0, 112.0, cam=math.pi / 2, blocked=lambda x, y: y > 118 and x < -84.1)
        walker, _ = kuluu_walker(world)
        trace = ww.walk_route(walker, [[-86.0, 122.0]], ww.Params())
        result = trace["result"]
        self.assertEqual(result["status"], "stuck", result)
        self.assertAlmostEqual(result["final_pos"][1], 118.0, delta=0.1)
        self.assertEqual(ww.exit_code(trace), ww.EXIT_STUCK)

    def test_timeout(self):
        world = World(*LANDING, cam=1.0)
        walker, drive = kuluu_walker(world)
        trace = ww.walk_route(walker, ROUTE, ww.Params(timeout_s=1.0))
        self.assertEqual(trace["result"]["status"], "timeout")
        self.assertEqual(drive.resets, 1)


class TraceTests(unittest.TestCase):
    def test_motionlog_yaw_maps_game_xz_to_state_xy(self):
        with tempfile.NamedTemporaryFile("w", suffix=".log", delete=False) as f:
            f.write("partial row\n1 0.03 0 0 0 0 9 0 0 11 2 1\n")
        try:
            self.assertAlmostEqual(ww.motionlog_yaw(f.name), math.pi / 2)
        finally:
            Path(f.name).unlink()

    def test_follow_path_spaces_visited_positions(self):
        trace = {"steps": [{"pos": [0, 0, 0]}, {"pos": [1, 0, 0]}, {"pos": [3.5, 0, 0]}, {"pos": [4, 0, 0]}],
                 "result": {"final_pos": [6.2, 0, 0]}}
        self.assertEqual(ww.follow_path(trace, 3.0), [[3.5, 0.0], [6.2, 0.0]])

    def test_trace_replays_its_route(self):
        world = World(*LANDING, cam=0.3, seed=1)
        walker, _ = reference_walker(world)
        trace = ww.walk_route(walker, ROUTE, ww.Params())
        replay_world = World(*LANDING, cam=1.0)
        replay, _ = kuluu_walker(replay_world)
        again = ww.walk_route(replay, trace["route"]["waypoints"], ww.Params(**trace["params"]))
        self.assertEqual(again["result"]["status"], "arrived")
        followed = ww.walk_route(kuluu_walker(World(*LANDING, cam=1.0))[0], ww.follow_path(trace, 3.0), ww.Params())
        self.assertEqual(followed["result"]["status"], "arrived")
        json.dumps(trace)


class PairDriveStepTests(unittest.TestCase):
    def test_walk_step_runs_each_side_and_writes_traces(self):
        worlds = {"ref": World(*LANDING, cam=0.3), "kuluu": World(*LANDING, cam=1.0)}

        def fake_run_side(side, conn, route, params, emit=None):
            w = worlds[side]
            walker = reference_walker(w)[0] if side == "ref" else kuluu_walker(w)[0]
            return ww.walk_route(walker, route, params)

        pair = pair_drive.Pair(pair_drive.Reference(1), pair_drive.Kuluu(None, 2))
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(ww, "run_side", fake_run_side):
            out = pair_drive.run_step(pair, {"do": "walk", "waypoints": ROUTE, "out": tmp, "name": "q"})
            self.assertEqual({s: r["status"] for s, r in out["walk"].items()}, {"ref": "arrived", "kuluu": "arrived"})
            self.assertTrue(Path(tmp, "q_ref.json").is_file() and Path(tmp, "q_kuluu.json").is_file())

    def test_require_arrival_fails_the_step(self):
        def fake_run_side(side, conn, route, params, emit=None):
            return {"result": {"status": "stuck"}}

        pair = pair_drive.Pair(None, pair_drive.Kuluu(None, 2))
        with mock.patch.object(ww, "run_side", fake_run_side):
            with self.assertRaises(pair_drive.StateMismatch):
                pair.walk(ROUTE, "kuluu", require_arrival=True)
            self.assertEqual(pair.walk(ROUTE, "kuluu")["kuluu"]["status"], "stuck")


if __name__ == "__main__":
    unittest.main()
