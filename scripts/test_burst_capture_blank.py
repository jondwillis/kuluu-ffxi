"""burst_capture.write_report carries the capture_windows blank check into burst.json."""
import json, os, tempfile, unittest

import burst_capture


class BlankCheckInReport(unittest.TestCase):
    def test_blank_check_is_copied_per_window(self):
        with tempfile.TemporaryDirectory() as out:
            frames = [{"file": f"f{i}.jpg", "t_mono": 10.0 + i * 0.1} for i in range(6)]
            cap = {"captures": {"kul": {"frames": frames, "blank_check": {"sampled": 6, "blank": 6}}}}
            json.dump(cap, open(os.path.join(out, "capture.json"), "w"))
            sends = [{"side": "kuluu", "send_mono": 10.1}]
            report = burst_capture.write_report(out, sends, {"ref": None, "kuluu": "kul"}, 3.0)
            self.assertEqual(report["windows"]["kul"]["blank_check"], {"sampled": 6, "blank": 6})


class CaptureExitTest(unittest.TestCase):
    def test_exit_4_is_surfaced_with_cause(self):
        class P: returncode = 4
        with self.assertRaises(SystemExit) as cm:
            burst_capture.check_capture_exit(P())
        self.assertIn("exited 4", str(cm.exception))
        P.returncode = 0
        burst_capture.check_capture_exit(P())

    def test_kuluu_window_only_warns_when_keydrive_records_it(self):
        self.assertEqual(burst_capture.capture_blank_flags("kul", 5555), ["--allow-blank-for", "kul"])
        self.assertEqual(burst_capture.capture_blank_flags("kul", None), [])
        self.assertEqual(burst_capture.capture_blank_flags(None, 5555), [])


if __name__ == "__main__":
    unittest.main()
