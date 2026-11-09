"""Regression checks for PE file and loader-image section boundaries."""

from types import SimpleNamespace
import unittest

from research_pe import PEImage, Section


class PEImageTests(unittest.TestCase):
    def setUp(self):
        self.view = PEImage(b"HEADabcdUNRELATED", 0x1000, (Section(0x100, 8, 4, 4),))

    def test_file_backed_bytes_match_the_file(self):
        self.assertEqual(self.view.read_file(0x1100, 4), b"abcd")
        self.assertEqual(self.view.read_image(0x1100, 4), b"abcd")

    def test_virtual_tail_does_not_alias_later_file_bytes(self):
        self.assertEqual(self.view.read_image(0x1104, 4), bytes(4))
        with self.assertRaisesRegex(ValueError, "virtual tail"):
            self.view.read_file(0x1104, 4)

    def test_mixed_file_and_tail_span(self):
        self.assertEqual(self.view.read_image(0x1102, 6), b"cd" + bytes(4))
        with self.assertRaisesRegex(ValueError, "virtual tail"):
            self.view.read_file(0x1102, 6)

    def test_reads_cannot_cross_the_virtual_end(self):
        for read in [self.view.read_file, self.view.read_image]:
            with self.assertRaises(ValueError):
                read(0x1107, 2)

    def test_unmapped_and_header_reads_are_rejected(self):
        for address in [0xfff, 0x1000, 0x10ff, 0x1108, 0x1200]:
            with self.subTest(address=address), self.assertRaises(ValueError):
                self.view.read_image(address, 1)

    def test_negative_read_size_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "negative read"):
            self.view.read_image(0x1100, -1)

    def test_empty_reads_at_section_end(self):
        self.assertEqual(self.view.read_image(0x1108, 0), b"")
        self.assertEqual(self.view.read_file(0x1104, 0), b"")

    def test_truncated_file_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "truncated"):
            PEImage(b"abc", 0, (Section(0x100, 8, 1, 4),))

    def test_negative_section_extent_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "negative section"):
            PEImage(b"abc", 0, (Section(0x100, 8, -1, 1),))

    def test_overlapping_sections_are_ambiguous(self):
        view = PEImage(b"abcd", 0, (Section(0x100, 8, 0, 2), Section(0x104, 8, 2, 2)))
        with self.assertRaisesRegex(ValueError, "one declared section"):
            view.read_image(0x104, 1)

    def test_file_padding_beyond_virtual_extent_is_not_exposed(self):
        view = PEImage(b"abcdefgh", 0, (Section(0x100, 4, 0, 8),))
        with self.assertRaises(ValueError):
            view.read_file(0x104, 1)

    def test_pefile_header_adapter(self):
        pe = SimpleNamespace(OPTIONAL_HEADER=SimpleNamespace(ImageBase=0x1000), sections=[
            SimpleNamespace(VirtualAddress=0x100, Misc_VirtualSize=8, PointerToRawData=4, SizeOfRawData=4)
        ])
        self.assertEqual(PEImage.from_pe(self.view.data, pe).read_image(0x1100, 8), b"abcd" + bytes(4))


if __name__ == "__main__":
    unittest.main()
