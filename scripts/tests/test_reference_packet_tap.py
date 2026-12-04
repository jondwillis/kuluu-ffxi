import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("reference_packet_tap", Path(__file__).parents[1] / "reference_packet_tap.py")
tap = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tap)


class InstallTemplateTests(unittest.TestCase):
    def test_default_has_no_payload(self):
        code = tap.install_code([0x00D])
        self.assertNotIn("r.hex", code)
        self.assertNotIn("@", code)
        self.assertIn("max = 4096", code)
        self.assertIn("[13]=true", code)

    def test_payload_adds_hex_and_bounds_ring(self):
        code = tap.install_code([0x00D, 0x00E], payload=True)
        self.assertIn("r.hex", code)
        self.assertIn("%02x", code)
        self.assertNotIn("@", code)
        self.assertIn("max = 512", code)
        self.assertLess(code.index("r.hex"), code.index("T.ring[#T.ring + 1] = r"))

    def test_payload_without_ids_is_refused(self):
        with self.assertRaises(ValueError):
            tap.install_code([], payload=True)

    def test_cli_refuses_payload_without_ids(self):
        with self.assertRaises(SystemExit):
            tap.main(["--port", "1", "install", "--payload"])

    def test_default_direction_is_inbound(self):
        code = tap.install_code([0x00D])
        self.assertIn("xi.events.on('packet_in'", code)
        self.assertIn("xi.events.off, 'packet_in'", code)
        self.assertIn("dir = 's2c'", code)

    def test_c2s_listens_to_packet_out_and_cleans_up(self):
        code = tap.install_code([0x0C5, 0x01A], payload=True, direction="c2s")
        self.assertNotIn("@", code)
        self.assertIn("xi.events.on('packet_out'", code)
        self.assertIn("xi.events.off, 'packet_out'", code)
        self.assertNotIn("packet_in", code)
        self.assertIn("dir = 'c2s'", code)
        self.assertIn("[197]=true", code)
        self.assertIn("r.hex", code)

    def test_unknown_direction_is_refused(self):
        with self.assertRaises(ValueError):
            tap.install_code([1], direction="both")

    def test_cli_accepts_c2s(self):
        with self.assertRaises(SystemExit):
            tap.main(["--port", "1", "install", "--direction", "c2s", "--payload"])


if __name__ == "__main__":
    unittest.main()
