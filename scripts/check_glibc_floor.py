#!/usr/bin/env python3
"""Fail when an x86_64 Linux ELF needs a GLIBC symbol version above a floor.

Reads the versioned needs (`.gnu.version_r`) straight from the ELF, so it runs on
a Mac or a CI runner with no binutils. `--objdump-text` reads `objdump -T` output.
"""

from __future__ import annotations

import argparse
import re
import struct
import sys
from pathlib import Path

DEFAULT_FLOOR = "2.35"
SHT_GNU_VERNEED = 0x6FFFFFFE
GLIBC_RE = re.compile(r"GLIBC_(\d+(?:\.\d+)*)")


def version_key(text: str) -> tuple[int, ...]:
    return tuple(int(part) for part in text.split("."))


def need_key(need: str) -> tuple[int, ...]:
    return version_key(need[len("GLIBC_") :])


def _cstring(blob: bytes, offset: int) -> str:
    end = blob.index(b"\0", offset)
    return blob[offset:end].decode("ascii")


def glibc_needs_from_elf(data: bytes) -> set[str]:
    """Return every `GLIBC_x.y` version the ELF64 little-endian file requires."""
    if data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        raise ValueError("not a 64-bit little-endian ELF file")
    (shoff,) = struct.unpack_from("<Q", data, 0x28)
    shentsize, shnum = struct.unpack_from("<HH", data, 0x3A)
    sections = []
    for index in range(shnum):
        base = shoff + index * shentsize
        _name, kind, _flags, _addr, offset, size, link, info = struct.unpack_from(
            "<IIQQQQII", data, base
        )
        sections.append((kind, offset, size, link, info))
    found: set[str] = set()
    for kind, offset, _size, link, info in sections:
        if kind != SHT_GNU_VERNEED:
            continue
        _k, str_offset, str_size, _l, _i = sections[link]
        strings = data[str_offset : str_offset + str_size]
        position = offset
        for _ in range(info):
            _version, count, _file, aux, nxt = struct.unpack_from("<HHIII", data, position)
            aux_position = position + aux
            for _ in range(count):
                _hash, _flags, _other, name, aux_next = struct.unpack_from(
                    "<IHHII", data, aux_position
                )
                found.update(m.group(0) for m in GLIBC_RE.finditer(_cstring(strings, name)))
                aux_position += aux_next
            position += nxt
    return found


def glibc_needs_from_objdump(text: str) -> set[str]:
    return {match.group(0) for match in GLIBC_RE.finditer(text)}


def violations(needs: set[str], floor: str) -> list[str]:
    limit = version_key(floor)
    return sorted((need for need in needs if need_key(need) > limit), key=need_key)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", type=Path, help="ELF file, or objdump -T text with --objdump-text")
    parser.add_argument("--floor", default=DEFAULT_FLOOR, help="highest allowed glibc, default %(default)s")
    parser.add_argument("--objdump-text", action="store_true")
    args = parser.parse_args()
    if args.objdump_text:
        needs = glibc_needs_from_objdump(args.target.read_text())
    else:
        needs = glibc_needs_from_elf(args.target.read_bytes())
    highest = max(needs, key=need_key, default=None)
    print(f"{args.target}: highest {highest or 'none'}, floor GLIBC_{args.floor}")
    bad = violations(needs, args.floor)
    if bad:
        print(f"FAIL: needs above GLIBC_{args.floor}: {', '.join(bad)}", file=sys.stderr)
        return 1
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
