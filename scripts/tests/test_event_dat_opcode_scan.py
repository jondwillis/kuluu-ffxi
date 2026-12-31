import importlib.util
from pathlib import Path
import sys
import unittest

SCRIPTS = Path(__file__).parents[1]
sys.path.insert(0, str(SCRIPTS))
spec = importlib.util.spec_from_file_location(
    "event_dat_opcode_scan", SCRIPTS / "event_dat_opcode_scan.py")
scan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(scan)

ACTOR = 0x01035070


def widths():
    fixed = [1] * 0xDB
    fixed[0x33] = 2
    return scan.flags.Widths({"fixed": fixed, "sub": {str(0x5F): {"0": 2, "2": 6}}})


class ScanAllTests(unittest.TestCase):
    def test_counts_each_event_once_and_splits_only_the_variable_widths(self):
        # Event 7 runs 0x33 twice with two operands, then 0x5F case 2. Event 8 is the tail.
        code = bytes([0x33, 1, 0x33, 0, 0x5F, 2, 0, 0, 0, 0, 0x00])
        blocks = [(ACTOR, [(0, 7, 0), (1, 8, 4)], [], code)]
        events, entries, truncated = scan.scan_all(blocks, widths())
        self.assertEqual((entries, truncated), (2, 0))
        self.assertEqual(events[(0x33, None)], {(0, 7)})
        self.assertEqual(events[(0x5F, 2)], {(0, 7), (0, 8)})
        self.assertNotIn((0x33, 1), events)


if __name__ == "__main__":
    unittest.main()
