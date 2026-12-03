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


if __name__ == "__main__":
    unittest.main()
