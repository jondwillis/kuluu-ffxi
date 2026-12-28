import contextlib, io, json, math, re, runpy, socket, sys, tempfile, threading, unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import camera_view as cv


class FakeReference:
    """Control port with a toy camera: arrows turn the yaw, pointer motion moves the pitch."""

    def __init__(self, logfile=None, arrow_sign=1, pitch_gain=cv.PITCH_RAD_PER_PX, nonlinear=0.0, fps=cv.ARROW_RATE_FPS):
        self.pitch_gain, self.nonlinear = pitch_gain, nonlinear
        self.per_frame = cv.ARROW_RAD_PER_FRAME * cv.ARROW_RATE_FPS / fps
        self.yaw, self.pitch = 0.0, cv.RESET_PITCH
        self.held, self.drag, self.seen, self.logfile = None, False, [], logfile
        self.sign = arrow_sign
        self.srv = socket.socket()
        self.srv.bind(("127.0.0.1", 0))
        self.srv.listen(1)
        self.port = self.srv.getsockname()[1]
        threading.Thread(target=self.run, daemon=True).start()

    def log(self):
        if self.logfile:
            ex, ez = -math.cos(self.yaw) * 4, math.sin(self.yaw) * 4
            ey = math.tan(self.pitch) * 4  # eye above (smaller y) the look when pitch < 0
            Path(self.logfile).write_text(f"1 0.03 0 0 0 {ex} {ey} {ez} 0 0 0 1\n")

    def handle(self, req):
        cmd, a = req["cmd"], req["args"]
        self.seen.append((cmd, a))
        if cmd == "key":
            if self.held and not a.get("down"):
                self.yaw += self.sign * (1 if self.held == "right" else -1) * self.per_frame * cv.KEY_LATENCY_FRAMES
            self.held = (a["key"] if a.get("down") else None)
        elif cmd == "wait":
            if self.held:
                self.yaw += self.sign * (1 if self.held == "right" else -1) * self.per_frame * a["frames"]
        elif cmd == "lua":
            code = a["code"]
            act = re.search(r"local act = '(\w+)'", code).group(1)
            if act == "down":
                self.drag = True
            elif act == "up":
                self.drag = False
            else:
                dy = float(re.search(r"return \{ ok = motion\(([^,]+), ([^)]+)\)", code).group(2))
                if self.drag:
                    self.pitch = max(-1.05, min(1.05, self.pitch + dy * self.pitch_gain * (1 + self.nonlinear * abs(self.pitch))))
            self.log()
            return {"ok": True}
        self.log()
        return True

    def run(self):
        c, _ = self.srv.accept()
        buf = b""
        while True:
            d = c.recv(65536)
            if not d:
                return
            buf += d
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                req = json.loads(line)
                c.sendall((json.dumps({"id": req["id"], "ok": True, "result": self.handle(req)}) + "\n").encode())


class CameraView(unittest.TestCase):
    def test_pointer_code_uses_only_sdl_event_calls(self):
        for act in ("down", "move", "up"):
            code = cv.pointer_code(act, 3, -9)
            self.assertNotIn("@", code)
            used = set(re.findall(r"ffi\.C\.(\w+)", code))
            self.assertTrue(used <= set(cv.SDL_SYMBOLS), used)
        with self.assertRaises(cv.CameraError):
            cv.pointer_code("os.exit()")

    def test_kuluu_angles(self):
        p, y = cv.kuluu_angles(-0.359, 0)
        self.assertAlmostEqual(p, 0.359)
        self.assertAlmostEqual(y, -math.pi / 2)  # yaw_for_heading(0)
        self.assertAlmostEqual(cv.kuluu_angles(0, 64)[1], wrapped(-math.pi))

    def test_open_loop_reaches_horizon_and_yaw(self):
        fake = FakeReference()
        ctl = cv.Reference(fake.port)
        rep = cv.set_reference(ctl, 0.0, 64, start_rot=0)
        self.assertTrue(rep["assumed_open_loop"])
        self.assertAlmostEqual(fake.pitch, 0.0, delta=0.03)
        self.assertAlmostEqual(fake.yaw, math.pi / 2, delta=0.06)
        self.assertEqual(fake.held, None)
        self.assertFalse(fake.drag)

    def test_open_loop_yaw_at_15_fps(self):
        fake = FakeReference(fps=15)
        cv.set_reference(cv.Reference(fake.port), cv.RESET_PITCH, 64, start_rot=0, fps=15)
        self.assertAlmostEqual(fake.yaw, math.pi / 2, delta=cv.ARROW_RAD_PER_FRAME)

    def test_reference_fps_prefers_the_argument_then_the_launch_record(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.object(cv.client_pacing, "ROOT", Path(d)):
            self.assertEqual(cv.reference_fps(54300), (cv.LAUNCH_DEFAULT_FPS, "default"))
            cv.client_pacing.record(54300, "reference", 30)
            self.assertEqual(cv.reference_fps(54300), (30, "launch record"))
            self.assertEqual(cv.reference_fps(54300, 60), (60, "--fps"))
        with self.assertRaises(cv.CameraError):
            cv.reference_fps(54300, 0)

    def test_default_fps_matches_the_launcher(self):
        launcher = runpy.run_path(str(Path(__file__).with_name("run-reference.py")))
        self.assertEqual(cv.LAUNCH_DEFAULT_FPS, 60 // launcher["pacing_default"]({}))

    def test_open_loop_repeat_from_reported_pitch_is_idempotent(self):
        fake = FakeReference()
        ctl = cv.Reference(fake.port)
        first = cv.set_reference(ctl, -1.0, 0, start_rot=0)
        self.assertEqual(first["start_pitch"], cv.RESET_PITCH)
        pitch_after = fake.pitch
        second = cv.set_reference(ctl, -1.0, 0, start_rot=0, start_pitch=first["estimated_pitch"])
        self.assertEqual(second["passes"][0]["dpitch"], 0)
        self.assertAlmostEqual(fake.pitch, pitch_after, delta=0.01)

    def test_closed_loop_flips_a_wrong_arrow_key(self):
        with tempfile.TemporaryDirectory() as d:
            log = str(Path(d) / "m.log")
            fake = FakeReference(log, arrow_sign=-1)
            fake.log()
            ctl = cv.Reference(fake.port)
            rep = cv.set_reference(ctl, 0.0, 64, motionlog=log, sleep=lambda s: None, passes=4)
            self.assertTrue(any(p.get("flipped_key") for p in rep["passes"]))
            self.assertAlmostEqual(cv.wrap(fake.yaw - math.pi / 2), 0.0, delta=0.08)
            self.assertAlmostEqual(fake.pitch, 0.0, delta=0.04)

    def test_positive_dy_raises_the_view(self):
        fake = FakeReference()
        cv.drag_dy(cv.Reference(fake.port), 20)
        self.assertGreater(fake.pitch, cv.RESET_PITCH)

    def test_closed_loop_pitch_converges_with_wrong_gain(self):
        for gain, target in ((0.0075, 0.0), (0.0130, 0.4), (0.0097, -0.8)):
            with tempfile.TemporaryDirectory() as d:
                log = str(Path(d) / "m.log")
                fake = FakeReference(log, pitch_gain=gain)
                fake.log()
                rep = cv.set_reference(cv.Reference(fake.port), target, 0, motionlog=log, sleep=lambda s: None, start_rot=0)
                self.assertAlmostEqual(fake.pitch, target, delta=cv.PITCH_TOL, msg=rep)

    def test_closed_loop_probes_the_drag_sign_and_nonlinear_gain(self):
        for gain, nonlinear, target in ((0.0097, 0.0, 0.0), (-0.0097, 0.0, 0.0), (-0.0055, 0.8, -0.8),
                                        (-0.011, 0.5, 0.4), (0.0092, 0.6, -0.9), (0.0055, 0.9, 0.2)):
            with tempfile.TemporaryDirectory() as d:
                log = str(Path(d) / "m.log")
                fake = FakeReference(log, pitch_gain=gain, nonlinear=nonlinear)
                fake.log()
                rep = cv.set_reference(cv.Reference(fake.port), target, 0, motionlog=log, sleep=lambda s: None, start_rot=0)
                self.assertAlmostEqual(fake.pitch, target, delta=cv.PITCH_TOL, msg=(gain, nonlinear, rep))
                self.assertLessEqual(abs(fake.pitch), cv.PITCH_LIMIT + 0.02)
                self.assertIn("probe_px", rep["passes"][0])
                self.assertTrue(rep["pitch_within_tolerance"])

    def test_closed_loop_converges_when_the_drag_gain_varies_and_flips_once(self):
        class Drifter(FakeReference):
            """Each drag has its own gain, up to 3x apart, and the third one moves the view the wrong way."""
            drags, factors = 0, (1.0, 2.6, -0.9, 0.9, 2.2, 1.0, 3.0, 1.2)

            def handle(self, req):
                if req["cmd"] == "lua" and "local act = 'down'" in req["args"]["code"]:
                    self.pitch_gain = 0.0055 * self.factors[self.drags % len(self.factors)]
                    self.drags += 1
                return super().handle(req)

        for target in (0.4, -0.9, 0.0):
            with tempfile.TemporaryDirectory() as d:
                log = str(Path(d) / "m.log")
                fake = Drifter(log)
                fake.log()
                rep = cv.set_reference(cv.Reference(fake.port), target, 64, motionlog=log, sleep=lambda s: None)
                self.assertTrue(rep["converged"], (target, rep))
                self.assertAlmostEqual(fake.pitch, target, delta=cv.PITCH_TOL, msg=rep)
                self.assertLessEqual(abs(cv.wrap(fake.yaw - math.pi / 2)), cv.YAW_ACCEPT)

    def test_a_loop_that_cannot_converge_exits_with_the_final_error(self):
        class Stuck(FakeReference):
            def handle(self, req):
                self.pitch_gain = 0.0
                return super().handle(req)

        with tempfile.TemporaryDirectory() as d:
            log = str(Path(d) / "m.log")
            fake = Stuck(log)
            fake.log()
            out, err = io.StringIO(), io.StringIO()
            argv = ["reference", "--port", str(fake.port), "--pitch", "0.0", "--look-rot", "0", "--motionlog", log,
                    "--fps", "30"]
            with mock.patch.object(cv.time, "sleep"), contextlib.redirect_stdout(out), \
                    contextlib.redirect_stderr(err):
                self.assertEqual(cv.main(argv), 2)
        report = json.loads(out.getvalue())
        self.assertFalse(report["converged"])
        self.assertAlmostEqual(report["final_error"]["pitch"], -cv.RESET_PITCH, delta=0.001)
        self.assertIn("did not converge", err.getvalue())

    def test_the_stated_kuluu_clamp_matches_the_chase_camera(self):
        source = (Path(__file__).parents[1] / "kuluu-render-world/src/camera.rs").read_text()
        self.assertIn("const PITCH_MAX: f32 = std::f32::consts::FRAC_PI_2 - 0.05;", source)
        self.assertIn(f"const FLOOR_PITCH: f32 = {cv.KULUU_FLOOR_PITCH};", source)

    def test_diverging_loop_aborts(self):
        class Flipper(FakeReference):
            """Every drag moves the view the opposite way from the one before, so no gain estimate holds."""
            def handle(self, req):
                if req["cmd"] == "lua" and "motion(" in req["args"]["code"]:
                    self.pitch_gain = -self.pitch_gain * 1.3
                return super().handle(req)

        with tempfile.TemporaryDirectory() as d:
            log = str(Path(d) / "m.log")
            fake = Flipper(log, pitch_gain=0.0097)
            fake.log()
            with self.assertRaises(cv.CameraError):
                cv.set_reference(cv.Reference(fake.port), 0.0, 0, motionlog=log, sleep=lambda s: None, start_rot=0)
        self.assertGreater(fake.pitch, -cv.PITCH_LIMIT - 0.06)

    def test_target_beyond_the_limit_is_clamped(self):
        with tempfile.TemporaryDirectory() as d:
            log = str(Path(d) / "m.log")
            fake = FakeReference(log)
            fake.log()
            cv.set_reference(cv.Reference(fake.port), -1.5, 0, motionlog=log, sleep=lambda s: None)
            self.assertGreater(fake.pitch, -1.04)

    def test_needs_a_start_view(self):
        fake = FakeReference()
        with self.assertRaises(cv.CameraError):
            cv.set_reference(cv.Reference(fake.port), 0.0, 64)

    def test_kuluu_line_and_readback(self):
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        got = []

        def run():
            c, _ = srv.accept()
            f = c.makefile("rwb")
            for line in f:
                req = json.loads(line)
                got.append(req)
                if req.get("query") == "world_input":
                    cam = got[0]["camera"]
                    f.write((json.dumps({"camera": {"chase_pitch": cam["pitch"], "chase_yaw": cam["yaw"]}}) + "\n").encode())
                    f.flush()
                    return

        threading.Thread(target=run, daemon=True).start()
        out = cv.set_kuluu(srv.getsockname()[1], 0.0, 64)
        self.assertEqual(got[0]["camera"]["pitch"], 0.0)
        self.assertAlmostEqual(out["readback"]["yaw"], cv.wrap(-math.pi))


class WheelReference(FakeReference):
    """Adds a wheel that moves the logged eye standoff by -0.4 yalm per notch."""

    def __init__(self, logfile, standoff=5.0):
        self.standoff = standoff
        super().__init__(logfile)

    def log(self):
        Path(self.logfile).write_text(f"1 0.03 0 0 0 {self.standoff} 1 0 0 0 0 1\n")

    def handle(self, req):
        if req["cmd"] == "lua":
            code = req["args"]["code"]
            m = re.search(r"local act = '(\w+)'", code)
            if m.group(1) == "wheel":
                notches = float(re.search(r"f32\[6\], f32\[7\] = 0, ([-\d.]+)", code).group(1))
                self.standoff += -0.4 * notches
                self.log()
                return {"ok": True}
        return super().handle(req)


class DistanceTests(unittest.TestCase):
    def test_wheel_template_is_sdl_only(self):
        code = cv.pointer_code("wheel", 0, 3)
        self.assertNotIn("@", code)
        self.assertTrue(set(re.findall(r"ffi\.C\.(\w+)", code)) <= set(cv.SDL_SYMBOLS))

    def test_motionlog_distance_is_horizontal_eye_to_player(self):
        with tempfile.TemporaryDirectory() as d:
            log = Path(d) / "m.log"
            log.write_text("1 0.03 1 9 1 4 7 5 0 0 0 1\n")
            self.assertAlmostEqual(cv.read_motionlog_distance(str(log)), 5.0)
            self.assertIsNone(cv.read_motionlog_distance(str(Path(d) / "missing")))

    def test_reference_distance_closes_the_loop_and_learns_the_gain(self):
        with tempfile.TemporaryDirectory() as d:
            log = str(Path(d) / "m.log")
            fake = WheelReference(log, standoff=5.5)
            fake.log()
            rep = cv.set_reference_distance(cv.Reference(fake.port), 3.5, log, sleep=lambda s: None)
            self.assertTrue(rep["within_tolerance"], rep)
            self.assertAlmostEqual(fake.standoff, 3.5, delta=cv.DIST_TOL)

    def test_kuluu_distance_line_clamps_and_reads_back(self):
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        got = []

        def run():
            c, _ = srv.accept()
            f = c.makefile("rwb")
            for line in f:
                req = json.loads(line)
                got.append(req)
                if req.get("query") == "world_input":
                    cam = got[0]["camera"]
                    near = max(cv.DIST_MIN, min(cv.DIST_MAX, cam["distance"]))
                    f.write((json.dumps({"camera": {"chase_pitch": cam["pitch"], "chase_yaw": cam["yaw"],
                                                    "chase_distance": near}}) + "\n").encode())
                    f.flush()
                    return

        threading.Thread(target=run, daemon=True).start()
        out = cv.set_kuluu(srv.getsockname()[1], 0.0, 64, distance=9.0)
        self.assertEqual(got[0]["camera"]["distance"], 9.0)
        self.assertEqual(out["readback"]["distance"], cv.DIST_MAX)
        self.assertTrue(out["clamped"])

    def test_kuluu_distance_only_sends_no_angles(self):
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        got = []

        def run():
            c, _ = srv.accept()
            f = c.makefile("rwb")
            for line in f:
                req = json.loads(line)
                got.append(req)
                if req.get("query") == "world_input":
                    f.write((json.dumps({"camera": {"chase_pitch": -0.693, "chase_yaw": 1.0,
                                                    "chase_distance": 4.0}}) + "\n").encode())
                    f.flush()
                    return

        threading.Thread(target=run, daemon=True).start()
        out = cv.set_kuluu(srv.getsockname()[1], None, None, distance=4.0)
        self.assertEqual(got[0], {"camera": {"distance": 4.0}})
        self.assertEqual(out["readback"]["distance"], 4.0)
        with self.assertRaises(cv.CameraError):
            cv.set_kuluu(1, None, None)
        with self.assertRaises(cv.CameraError):
            cv.set_kuluu(1, 0.0, None, distance=4.0)


def wrapped(a):
    return cv.wrap(a)


def view_looking(pitch, yaw=0.0):
    """A row-vector view rotation whose forward axis has this pitch, in FFXI axes (y down)."""
    view = [0.0] * 16
    view[2], view[6], view[10] = math.cos(pitch) * math.cos(yaw), -math.sin(pitch), math.cos(pitch) * math.sin(yaw)
    return view


class CannedCamera:
    def __init__(self, reply):
        self.reply = reply

    def lua(self, code):
        return self.reply


class ReferencePitchReadback(unittest.TestCase):
    PIN = next(iter(cv.rb.PINS.values()))

    def read(self, view, sig=None):
        reply = {"sig": sig or [word for _, word in self.PIN["sun"]["signature"]], "view": view}
        commit = next(iter(cv.rb.PINS))[0]
        with mock.patch.object(cv.rb, "read_stamp_commit", return_value=commit), \
                contextlib.redirect_stderr(io.StringIO()) as err:
            return cv.read_reference_pitch(CannedCamera(reply), 54300), err.getvalue()

    def test_the_view_matrix_gives_the_pitch(self):
        for pitch in (cv.RESET_PITCH, 0.0, 0.8):
            got, _ = self.read(view_looking(pitch, 1.3))
            self.assertAlmostEqual(got, pitch, places=6)

    def test_a_wrong_build_or_matrix_gives_no_pitch(self):
        for view, sig in ((view_looking(0.0), [1]), ([0.0] * 16, None), (None, None)):
            got, err = self.read(view, sig)
            self.assertIsNone(got)
            self.assertIn("assuming the zone-in pitch", err)

    def test_a_second_open_loop_call_starts_from_the_read_pitch(self):
        fake = FakeReference()
        out = io.StringIO()
        argv = ["reference", "--port", str(fake.port), "--pitch", "-1.0", "--look-rot", "0", "--start-rot", "0",
                "--fps", "30"]
        with mock.patch.object(cv, "read_reference_pitch", return_value=-1.0), contextlib.redirect_stdout(out):
            self.assertEqual(cv.main(argv), 0)
        report = json.loads(out.getvalue())
        self.assertEqual((report["start_pitch"], report["start_pitch_source"]), (-1.0, "view matrix"))
        self.assertEqual(report["passes"][0]["dpitch"], 0)

    def turn(self, fake, start=0.376, pitch=0.05):
        fake.pitch = start
        out, err = io.StringIO(), io.StringIO()
        argv = ["reference", "--port", str(fake.port), "--pitch", str(pitch), "--look-rot", "0", "--start-rot", "64",
                "--fps", "30"]
        with mock.patch.object(cv, "read_reference_pitch", side_effect=lambda *_: fake.pitch), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cv.main(argv)
        return code, json.loads(out.getvalue()), err.getvalue()

    def test_a_combined_turn_corrects_the_pitch_by_the_readback(self):
        # The live call that landed at -0.258 moved 1.94 times the pitch it aimed for.
        for gain in (1.94, 0.6, -1.0):
            fake = FakeReference(pitch_gain=cv.PITCH_RAD_PER_PX * gain)
            code, report, _ = self.turn(fake)
            self.assertEqual(code, 0)
            self.assertAlmostEqual(fake.pitch, 0.05, delta=cv.PITCH_ACCEPT)
            self.assertEqual(report["readback_pitch"], fake.pitch)
            self.assertGreater(len(report["pitch_readbacks"]), 1)
            turns = [a for cmd, a in fake.seen if cmd == "key" and a.get("down")]
            self.assertEqual(len(turns), 1, "a correction does not turn the yaw again")

    def test_a_pitch_inside_the_tolerance_is_not_corrected(self):
        code, report, _ = self.turn(FakeReference())
        self.assertEqual((code, len(report["pitch_readbacks"])), (0, 1))

    def test_a_pitch_that_does_not_move_exits_with_the_readback(self):
        code, report, err = self.turn(FakeReference(pitch_gain=0.0))
        self.assertEqual((code, len(report["pitch_readbacks"])), (2, cv.PITCH_CORRECTIONS + 1))
        self.assertIn("pitch readback +0.376", err)


if __name__ == "__main__":
    unittest.main()
