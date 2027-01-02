import os, sys, tempfile, unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capture_windows


class BlankReportTest(unittest.TestCase):
    def _save(self, d, name, color):
        from PIL import Image
        p = os.path.join(d, name)
        Image.new("RGB", (16, 16), color).save(p)
        return p

    def test_counts_white_and_flat_frames(self):
        try:
            import PIL  # noqa: F401
        except ImportError:
            self.skipTest("Pillow missing")
        with tempfile.TemporaryDirectory() as d:
            white = self._save(d, "a.png", (255, 255, 255))
            flat = self._save(d, "b.png", (40, 40, 40))
            from PIL import Image
            im = Image.new("RGB", (16, 16), (0, 0, 0))
            im.putpixel((3, 3), (200, 200, 200))
            busy = os.path.join(d, "c.png")
            im.save(busy)
            r = capture_windows.blank_report([white, flat, busy], samples=8)
            self.assertEqual(r, {"sampled": 3, "blank": 2})

    def test_empty(self):
        try:
            import PIL  # noqa: F401
        except ImportError:
            self.skipTest("Pillow missing")
        self.assertEqual(capture_windows.blank_report([]), {"sampled": 0, "blank": 0})


class ListWindowsTest(unittest.TestCase):
    def test_sck_helper_list_has_window_fields(self):
        import shutil
        if shutil.which("swiftc") is None:
            self.skipTest("swiftc missing")
        rows = capture_windows.list_windows_sck()
        self.assertIsInstance(rows, list)
        for r in rows[:5]:
            self.assertTrue({"id", "pid", "owner", "title", "onscreen", "w", "h"} <= set(r))


class HelperLockTest(unittest.TestCase):
    def test_second_holder_times_out_then_acquires_after_release(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "h.lock")
            with capture_windows.helper_lock(1, path=p):
                with self.assertRaises(SystemExit) as cm:
                    with capture_windows.helper_lock(0.3, path=p, poll=0.05):
                        pass
                self.assertIn(str(os.getpid()), str(cm.exception))
            with capture_windows.helper_lock(1, path=p):
                pass


class SessionStateTest(unittest.TestCase):
    def test_locked_and_asleep(self):
        r = capture_windows.parse_session_state('"IOConsoleLocked" = Yes', '"CurrentPowerState"=1')
        self.assertEqual(r, ["screen is locked", "display is asleep or dimmed"])

    def test_clear(self):
        self.assertEqual(capture_windows.parse_session_state('"IOConsoleLocked" = No', '"CurrentPowerState"=4'), [])
        self.assertEqual(capture_windows.parse_session_state("", ""), [])


class KeyDriveCaptureTest(unittest.TestCase):
    def test_tick_grid_is_fixed(self):
        import capture_keydrive as k
        t = k.tick_times(10.0, 30, 1)
        self.assertEqual(len(t), 30)
        self.assertAlmostEqual(t[29] - t[0], 29 / 30)

    def test_summarize_counts_missing_and_gaps(self):
        import capture_keydrive as k
        fr = [{"t_mono": 0.0, "t_file_mono": 0.1}, {"t_mono": 0.1, "t_file_mono": 0.15},
              {"t_mono": 0.2, "t_file_mono": None}, {"t_mono": 0.5, "t_file_mono": 0.6}]
        s = k.summarize(fr)
        self.assertEqual((s["requested"], s["written"], s["missing"]), (4, 3, 1))
        self.assertAlmostEqual(s["max_gap_s"], 0.4)
        self.assertAlmostEqual(s["achieved_fps"], 2 / 0.5)
        self.assertEqual(k.summarize([])["written"], 0)



class UnchangedAndWarningsTest(unittest.TestCase):
    def test_identical_frames_are_reported_and_varied_ones_are_not(self):
        with tempfile.TemporaryDirectory() as d:
            same = []
            for i in range(5):
                p = os.path.join(d, f"s{i}.jpg")
                open(p, "wb").write(b"frame")
                same.append(p)
            self.assertEqual(capture_windows.unchanged_report(same), {"hashed": 5, "unique": 1, "unchanged": True})
            open(same[2], "wb").write(b"other")
            self.assertFalse(capture_windows.unchanged_report(same)["unchanged"])
            self.assertFalse(capture_windows.unchanged_report(same[:2])["unchanged"])
            self.assertEqual(capture_windows.unchanged_report([os.path.join(d, "none.jpg")])["hashed"], 0)

    def test_warnings_name_the_cause(self):
        win = {"id": 7, "onscreen": False}
        ok = {"hashed": 9, "unique": 9, "unchanged": False}
        text = " ".join(capture_windows.capture_warnings("k", win, 0, {"sampled": 8, "blank": 8}, {"hashed": 8, "unique": 1, "unchanged": True}))
        for cause in ("not on screen", "no frames", "8/8 sampled frames are blank", "byte-identical"):
            self.assertIn(cause, text)
        self.assertEqual(capture_windows.capture_warnings("k", {"id": 7, "onscreen": True}, 30, {"sampled": 8, "blank": 0}, ok), [])

    def test_identical_frames_alone_do_not_fail(self):
        win = {"id": 7, "onscreen": True}
        same = {"hashed": 8, "unique": 1, "unchanged": True}
        fail, soft = capture_windows.capture_problems("k", win, 30, {"sampled": 8, "blank": 0}, same)
        self.assertEqual(fail, [])
        self.assertEqual(len(soft), 1)

    def test_blank_offscreen_and_empty_are_failures(self):
        fail, _ = capture_windows.capture_problems("k", {"id": 7, "onscreen": False}, 0, {"sampled": 8, "blank": 8}, None)
        self.assertEqual(len(fail), 3)


class ExitCodeTest(unittest.TestCase):
    def run_main(self, argv, failures):
        import unittest.mock as m
        fake = m.Mock(returncode=0)
        fake.wait.return_value = 0
        with tempfile.TemporaryDirectory() as d, \
             m.patch.object(capture_windows, "resolve", return_value={"id": 1, "pid": 2, "owner": "o", "title": "", "w": 9, "h": 9}), \
             m.patch.object(capture_windows, "session_state", return_value=[]), \
             m.patch.object(capture_windows, "helper_binary", return_value="x"), \
             m.patch.object(capture_windows, "helper_lock"), \
             m.patch.object(capture_windows.subprocess, "Popen", return_value=fake), \
             m.patch.object(capture_windows, "capture_problems", return_value=failures), \
             m.patch.object(sys, "argv", ["c", "--out", d, "t"] + argv):
            os.makedirs(os.path.join(d, "w1"))
            import json
            json.dump({"frame_size": [1, 1], "frames": [{"file": "a.jpg", "t_mono": 1.0}]}, open(os.path.join(d, "w1", "timestamps.json"), "w"))
            with m.patch.object(capture_windows, "blank_report", return_value={"sampled": 0, "blank": 0}), \
                 m.patch.object(capture_windows, "unchanged_report", return_value={"hashed": 0, "unique": 0, "unchanged": False}):
                try:
                    capture_windows.main()
                except SystemExit as e:
                    return e.code
            return 0

    def test_exit_4_by_default_and_allow_blank_restores_warning(self):
        self.assertEqual(self.run_main([], (["w1: blank"], [])), 4)
        self.assertEqual(self.run_main(["--fail-on-blank"], (["w1: blank"], [])), 4)
        self.assertEqual(self.run_main(["--allow-blank"], (["w1: blank"], [])), 0)
        self.assertEqual(self.run_main([], ([], ["w1: identical"])), 0)

    def test_allow_blank_for_covers_only_the_named_label(self):
        self.assertEqual(self.run_main(["--allow-blank-for", "w1"], (["w1: blank"], [])), 0)
        self.assertEqual(self.run_main(["--allow-blank-for", "other"], (["w1: blank"], [])), 4)

    def test_suspended_only_window_exits_6_by_name(self):
        code, doc, err = self.run_suspended([], {"suspended": 40}, [])
        self.assertEqual(code, capture_windows.EXIT_SUSPENDED)
        self.assertIn("SCFrameStatus suspended (3): 40 samples", err)
        self.assertNotIn("no frames were captured", err)
        self.assertEqual(doc["captures"]["w1"]["status_counts"], {"suspended": 40})
        self.assertEqual(doc["window_manager"], "fake wm")
        self.assertEqual(self.run_suspended(["--allow-blank"], {"suspended": 40}, [])[0], 0)

    def test_empty_window_without_suspended_stays_exit_4(self):
        code, doc, err = self.run_suspended([], {"idle": 3}, [])
        self.assertEqual(code, 4)
        self.assertIn("no frames were captured", err)
        self.assertNotIn("window_manager", doc)

    def test_suspended_span_between_frames_only_warns(self):
        code, _, err = self.run_suspended([], {"complete": 1, "suspended": 2},
                                          [{"file": "a.jpg", "t_mono": 1.0}])
        self.assertEqual(code, 0)
        self.assertIn("2 samples had SCFrameStatus suspended", err)

    def run_suspended(self, argv, status_counts, frames):
        """main() over a faked helper reply; returns (exit code, capture.json, stderr)."""
        import contextlib, io, json
        import unittest.mock as m
        fake = m.Mock(returncode=0)
        fake.wait.return_value = 0
        win = {"id": 1, "pid": 2, "owner": "o", "title": "", "w": 9, "h": 9, "onscreen": True}
        err = io.StringIO()
        with tempfile.TemporaryDirectory() as d, \
             m.patch.object(capture_windows, "resolve", return_value=win), \
             m.patch.object(capture_windows, "session_state", return_value=[]), \
             m.patch.object(capture_windows, "window_manager_state", return_value="fake wm"), \
             m.patch.object(capture_windows, "blank_report", return_value=None), \
             m.patch.object(capture_windows, "unchanged_report", return_value=None), \
             m.patch.object(capture_windows, "helper_binary", return_value="x"), \
             m.patch.object(capture_windows, "helper_lock"), \
             m.patch.object(capture_windows.subprocess, "Popen", return_value=fake), \
             m.patch.object(sys, "argv", ["c", "--out", d, "t"] + argv), \
             contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            os.makedirs(os.path.join(d, "w1"))
            with open(os.path.join(d, "w1", "timestamps.json"), "w") as f:
                json.dump({"frame_size": [1, 1], "frames": frames, "status_counts": status_counts}, f)
            code = 0
            try:
                capture_windows.main()
            except SystemExit as e:
                code = e.code
            with open(os.path.join(d, "capture.json")) as f:
                return code, json.load(f), err.getvalue()


class ColourSpaceTest(unittest.TestCase):
    def test_window_stream_asks_for_srgb_buffers(self):
        source = (Path(__file__).parent / "capture_windows_sck.swift").read_text()
        window_stream = source[source.index("cfg.width = Int(w.frame.width)"):]
        window_stream = window_stream[:window_stream.index("SCStream(filter:")]
        self.assertIn("cfg.colorSpaceName = CGColorSpace.sRGB", window_stream)

if __name__ == "__main__":
    unittest.main()
