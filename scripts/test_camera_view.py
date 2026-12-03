import json, math, re, socket, sys, tempfile, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import camera_view as cv


class FakeReference:
    """Control port with a toy camera: arrows turn the yaw, pointer motion moves the pitch."""

    def __init__(self, logfile=None, arrow_sign=1):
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
                self.yaw += self.sign * (1 if self.held == "right" else -1) * cv.ARROW_RAD_PER_FRAME * cv.KEY_LATENCY_FRAMES
            self.held = (a["key"] if a.get("down") else None)
        elif cmd == "wait":
            if self.held:
                self.yaw += self.sign * (1 if self.held == "right" else -1) * cv.ARROW_RAD_PER_FRAME * a["frames"]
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
                    self.pitch += -dy * cv.PITCH_RAD_PER_PX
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


def wrapped(a):
    return cv.wrap(a)


if __name__ == "__main__":
    unittest.main()
