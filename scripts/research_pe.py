"""Read file-backed and loader-initial PE section bytes without conflating them."""

from dataclasses import dataclass


@dataclass(frozen=True)
class Section:
    """Section extents in image-relative and file coordinates."""

    virtual_address: int
    virtual_size: int
    raw_offset: int
    raw_size: int


class PEImage:
    """A section-bounded view; PE headers and later runtime writes are excluded."""

    def __init__(self, data: bytes, image_base: int, sections: tuple[Section, ...]):
        self.data = bytes(data)
        self.image_base = image_base
        self.sections = sections
        if image_base < 0:
            raise ValueError("negative image base")
        for section in sections:
            extents = (section.virtual_address, section.virtual_size,
                       section.raw_offset, section.raw_size)
            if min(extents) < 0:
                raise ValueError("negative section extent")
            if section.raw_offset + section.raw_size > len(self.data):
                raise ValueError("truncated section data")

    @classmethod
    def from_pe(cls, data: bytes, pe) -> "PEImage":
        """Adapt the section headers exposed by an already parsed pefile image."""
        return cls(data, pe.OPTIONAL_HEADER.ImageBase, tuple(
            Section(section.VirtualAddress, section.Misc_VirtualSize,
                    section.PointerToRawData, section.SizeOfRawData)
            for section in pe.sections
        ))

    def _locate(self, address: int, size: int) -> tuple[Section, int]:
        if size < 0:
            raise ValueError("negative read size")
        rva = address - self.image_base
        matches = []
        for section in self.sections:
            offset = rva - section.virtual_address
            if 0 <= offset <= section.virtual_size and offset + size <= section.virtual_size:
                matches.append((section, offset))
        if len(matches) != 1:
            raise ValueError("read must belong to one declared section")
        return matches[0]

    def read_file(self, address: int, size: int) -> bytes:
        """Read only file-backed section bytes; reject virtual tails and crossing spans."""
        section, offset = self._locate(address, size)
        if offset + size > section.raw_size:
            raise ValueError("read includes a zero-filled virtual tail")
        start = section.raw_offset + offset
        return self.data[start:start + size]

    def read_image(self, address: int, size: int) -> bytes:
        """Read loader-initial section bytes, including the declared zero-filled tail.

        This view establishes no values after program initialization or runtime writes.
        """
        section, offset = self._locate(address, size)
        count = max(0, min(size, section.raw_size - offset))
        start = section.raw_offset + offset
        return self.data[start:start + count] + bytes(size - count)
