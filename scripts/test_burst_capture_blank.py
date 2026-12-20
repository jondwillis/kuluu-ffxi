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


if __name__ == "__main__":
    unittest.main()
