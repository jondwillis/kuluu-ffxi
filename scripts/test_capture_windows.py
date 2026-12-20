import os, sys, tempfile, unittest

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


if __name__ == "__main__":
    unittest.main()
