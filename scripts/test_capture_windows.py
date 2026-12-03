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


if __name__ == "__main__":
    unittest.main()
