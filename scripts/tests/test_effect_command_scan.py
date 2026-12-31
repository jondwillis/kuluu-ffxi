import importlib.util
from pathlib import Path
import struct
import sys
import unittest

SCRIPTS = Path(__file__).parents[1]
sys.path.insert(0, str(SCRIPTS))
spec = importlib.util.spec_from_file_location("effect_command_scan", SCRIPTS / "effect_command_scan.py")
scan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(scan)


def command(opcode, *words):
    return struct.pack("<BHB", opcode, len(words) + 1, 0) + struct.pack(f"<{len(words)}I", *words)


class EffectCommandScanTest(unittest.TestCase):
    def test_routine_stages_carry_their_section_and_length(self):
        body = bytearray(0x40) + command(0x2C, 0, 7) + command(0x9A, 0, 1) + bytes(4) + command(0x24, 0)
        struct.pack_into("<I", body, 0x14, 0x40 + scan.CHUNK_HEADER)
        keys = [key for key, _ in scan.keys_of(scan.SCHEDULER, bytes(body))]
        self.assertEqual(keys, ["stage:0x2c/3", "stage:0x9a/3"])

    def test_generator_commands_carry_section_setup_bits_and_linked_kind(self):
        setup = command(0x01, 0x40000, 0, 0, 0, 0, 0, 0x3D << 8, 0)
        life, update = command(0x0F, 0, 0), command(0x53, 0, 0)
        body = bytearray(0x80)
        for slot, block in ((0x70, life), (0x74, setup), (0x78, update)):
            struct.pack_into("<I", body, slot, len(body) + scan.CHUNK_HEADER)
            body += block + bytes(4)
        struct.pack_into("<HH", body, 0, 2, 1)
        keys = [key for key, _ in scan.keys_of(scan.GENERATOR, bytes(body))]
        self.assertEqual(keys, [
            "attachbit:0x10000", "attach:18", "gen1:0x0f/3", "gen2:0x01/9",
            "setup:0x40000", "linked:0x00", "gen3:0x53/3"])

    def test_race_table_gives_one_range_per_base(self):
        dll = bytes(6)
        for hint, _, _ in scan.RACE_TABLES:
            first = struct.unpack("<H", struct.pack(">I", hint)[:2])[0]
            dll += struct.pack("<9H", first, first, *range(1000, 1007))
        ranges = scan.race_ranges(dll)
        self.assertEqual(len(ranges), 8 * len(scan.RACE_TABLES))
        self.assertIn((33227, 33227 + 768, "weapon skill"), ranges)


if __name__ == "__main__":
    unittest.main()
