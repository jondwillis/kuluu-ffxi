import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_glibc_floor as floor

SECTION = "<IIQQQQIIQQ"


def fake_elf(versions: list[str]) -> bytes:
    """A minimal ELF64 with a string table and one `libc.so.6` verneed entry."""
    strings = b"\0libc.so.6\0"
    name_offsets = []
    for version in versions:
        name_offsets.append(len(strings))
        strings += version.encode() + b"\0"
    verneed = struct.pack("<HHIII", 1, len(versions), 1, 16, 0)
    for index, name in enumerate(name_offsets):
        last = index == len(versions) - 1
        verneed += struct.pack("<IHHII", 0, 0, 2 + index, name, 0 if last else 16)
    strings_at = 64
    verneed_at = strings_at + len(strings)
    header = bytearray(64)
    header[:6] = b"\x7fELF\x02\x01"
    struct.pack_into("<Q", header, 0x28, verneed_at + len(verneed))
    struct.pack_into("<HH", header, 0x3A, 64, 3)
    sections = struct.pack(SECTION, *([0] * 10))
    sections += struct.pack(SECTION, 0, 3, 0, 0, strings_at, len(strings), 0, 0, 1, 0)
    sections += struct.pack(
        SECTION, 0, floor.SHT_GNU_VERNEED, 0, 0, verneed_at, len(verneed), 1, 1, 8, 0
    )
    return bytes(header) + strings + verneed + sections


class GlibcFloorTest(unittest.TestCase):
    def test_elf_needs_are_read(self):
        data = fake_elf(["GLIBC_2.2.5", "GLIBC_2.34", "GLIBC_2.38"])
        self.assertEqual(
            floor.glibc_needs_from_elf(data), {"GLIBC_2.2.5", "GLIBC_2.34", "GLIBC_2.38"}
        )

    def test_versions_compare_numerically(self):
        needs = {"GLIBC_2.9", "GLIBC_2.35", "GLIBC_2.100"}
        self.assertEqual(floor.violations(needs, "2.35"), ["GLIBC_2.100"])
        self.assertEqual(floor.violations({"GLIBC_2.35"}, "2.35"), [])

    def test_objdump_text_is_parsed(self):
        text = (
            "0000 g DF .text 0000 GLIBC_2.2.5 memcpy\n"
            "0000 g DF .text 0000 (GLIBC_2.36) arc4random\n"
        )
        needs = floor.glibc_needs_from_objdump(text)
        self.assertEqual(floor.violations(needs, "2.35"), ["GLIBC_2.36"])

    def test_non_elf_is_rejected(self):
        with self.assertRaises(ValueError):
            floor.glibc_needs_from_elf(b"MZ" + bytes(100))


if __name__ == "__main__":
    unittest.main()
