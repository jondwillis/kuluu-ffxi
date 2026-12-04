import importlib.util
import json
import os
import socket
import tempfile
import threading
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("burst_capture", Path(__file__).parents[1] / "burst_capture.py")
bc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bc)

FRAMES = [{"file": f"f{i}.jpg", "t_mono": 100.0 + i / 30} for i in range(120)]


class BurstCaptureTests(unittest.TestCase):
    def test_schedule(self):
        self.assertEqual(bc.send_schedule(0.0, 0.5, 2), [0.0, 0.5, 1.0])
        self.assertEqual(bc.send_schedule(0.0, 0.0, 3), [0.0])

    def test_frames_around_offsets(self):
        near = bc.frames_around(FRAMES, 101.0, 0.5, 1.0)
        self.assertAlmostEqual(near[0]["offset_s"], -0.5, delta=0.04)
        self.assertLessEqual(near[-1]["offset_s"], 1.0)

    def test_analyze_rate(self):
        a = bc.analyze(FRAMES, 101.0, 0.5, 3.0)
        self.assertAlmostEqual(a["after_fps"], 30, delta=0.5)
        self.assertGreater(a["frames_before"], 10)
        self.assertLess(a["max_gap_after_s"], 0.04)

    def test_analyze_empty_after(self):
        a = bc.analyze(FRAMES, 200.0)
        self.assertEqual(a["frames_after"], 0)
        self.assertIsNone(a["first_after_offset_s"])

    def test_first_frame_ready(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertFalse(bc.first_frame_ready(d, ["a"]))
            os.makedirs(os.path.join(d, "a"))
            self.assertFalse(bc.first_frame_ready(d, ["a"]))
            Path(d, "a", "f000001.jpg").write_bytes(b"x")
            self.assertTrue(bc.first_frame_ready(d, ["a"]))

    def test_split_target(self):
        self.assertEqual(bc.split_target("ref=pid:1"), ("ref", "ref=pid:1"))
        self.assertEqual(bc.split_target("pid:1"), (None, "pid:1"))

    def test_ref_send_and_kuluu_send(self):
        got = {}
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)

        def serve():
            c, _ = srv.accept()
            got["ref"] = json.loads(c.makefile().readline())
            c.sendall(b'{"id":1,"ok":true}\n')
            c.close()

        t = threading.Thread(target=serve)
        t.start()
        reply = bc.ref_send(srv.getsockname()[1], "!inject x")
        t.join()
        srv.close()
        self.assertEqual(got["ref"]["args"]["line"], "!inject x")
        self.assertTrue(reply["ok"])
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "a.sock")
            u = socket.socket(socket.AF_UNIX)
            u.bind(path)
            u.listen(1)
            t = threading.Thread(target=lambda: got.update(k=json.loads(u.accept()[0].makefile().readline())))
            t.start()
            bc.kuluu_send(path, "!inject y")
            t.join()
            u.close()
        self.assertEqual(got["k"], {"cmd": "chat", "kind": 0, "text": "!inject y"})

    def test_write_report(self):
        with tempfile.TemporaryDirectory() as d:
            json.dump({"captures": {"ref": {"frames": FRAMES}, "kul": {"frames": FRAMES}}}, open(f"{d}/capture.json", "w"))
            sends = [{"side": "ref", "send_mono": 101.0}, {"side": "kuluu", "send_mono": 101.1}]
            rep = bc.write_report(d, sends, {"ref": "ref", "kuluu": "kul"}, 3.0)
            self.assertEqual(set(rep["windows"]), {"ref", "kul"})
            self.assertTrue(os.path.exists(f"{d}/burst.json"))


if __name__ == "__main__":
    unittest.main()
