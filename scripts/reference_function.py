#!/usr/bin/env python3
"""List the instructions or callers of a function in the baseline translation.

Reads the generated tree of the baseline game, so an address never comes from
another game version. The output is evidence to read, never text to copy into
Kuluu or a document.

    reference_function.py 1014d240              instruction listing
    reference_function.py 1014d240 --callers    functions that name it
    reference_function.py 0x5e --refs -C 2      instructions that hold the constant or address
    reference_function.py 1032b1c0 --data 32    bytes of the image: a table, vtable or string
"""
import argparse
import json
import pathlib
import re
import struct
import sys

import build_storage

# A function that the host can replace or patch keeps its original code in `f_ADDRESS_body`.
FUNCTION = re.compile(r'^void (f_[0-9a-f]{8})(?:_body)?\(Guest\* g\)\n\{.*?^\}', re.M | re.S)
LINE = re.compile(r'^ +/\* ([0-9a-f]{8}: .*?) \*/|^(L_[0-9a-f]+)', re.M)


def baseline_tree(root):
    """Return the generated tree and its build date; refuse one of another build."""
    want = json.loads((pathlib.Path(root) / 'reference/baseline.json').read_text())
    roots = (want['reference_root'], 'reference/xi-on-anything')
    seen = []
    for name in roots:
        tree = pathlib.Path(root) / name / 'generated'
        try:
            build = json.loads((tree / 'build.json').read_text())['build']
        except (OSError, ValueError, KeyError):
            continue
        if build == want['game_build']:
            return tree, build
        seen.append(f'{tree} is {build}')
    raise SystemExit(f"no translation of game build {want['game_build']}: " + ('; '.join(seen) or 'no tree found'))


def functions(tree):
    """Yield (name, body) for every translated function of FFXiMain.dll."""
    for path in sorted((tree / 'all').glob('funcs_*.c')):
        for match in FUNCTION.finditer(path.read_text(errors='replace')):
            yield match[1], match[0]


def listing(body):
    """Return the instruction and label lines of one function body."""
    return [match[1] or match[2] + ':' for match in LINE.finditer(body)]


def references(body, value, context=0):
    """Return the listed lines whose instruction holds the constant, with neighbours."""
    lines = listing(body)
    token = re.compile(rf'\b0x0*{value:x}\b', re.I)
    keep = set()
    for index, line in enumerate(lines):
        if token.search(line.partition(': ')[2]):
            keep.update(range(max(0, index - context), min(len(lines), index + context + 1)))
    return [lines[index] for index in sorted(keep)]


def dump(image, address, count):
    """Return lines of 16 bytes at a loaded address, as dwords and text."""
    header = struct.unpack_from('<I', image, 0x3c)[0]
    sections, optional = struct.unpack_from('<H', image, header + 6)[0], struct.unpack_from('<H', image, header + 20)[0]
    base = struct.unpack_from('<I', image, header + 52)[0]
    for index in range(sections):
        start, size, at = struct.unpack_from('<III', image, header + 24 + optional + 40 * index + 12)
        skip = address - base - start
        if 0 <= skip < size:
            data = image[at + skip:at + min(skip + count, size)]
            break
    else:
        return []
    lines = []
    for offset in range(0, len(data), 16):
        row = data[offset:offset + 16]
        words = ' '.join(row[i:i + 4][::-1].hex() for i in range(0, len(row), 4))
        text = ''.join(chr(byte) if 32 <= byte < 127 else '.' for byte in row)
        lines.append(f'{address + offset:08x}: {words:<35}  {text}')
    return lines


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('address', nargs='+', help='function start, with or without f_ or 0x')
    parser.add_argument('--callers', action='store_true', help='print the functions that name each address')
    parser.add_argument('--refs', action='store_true', help='read each argument as a hex constant and list its uses')
    parser.add_argument('-C', '--context', type=int, default=0, help='instructions kept around each --refs use')
    parser.add_argument('--data', type=int, metavar='BYTES', help='print this many bytes of the image at each address')
    args = parser.parse_args(argv)
    tree, build = baseline_tree(build_storage.PRIMARY)
    print(f'# {tree} (game build {build})')
    if args.data:
        image = (tree / 'images' / build / 'FFXiMain.unpacked.dll').read_bytes()
        rows = {address: dump(image, int(address, 16), args.data) for address in args.address}
        for address, lines in rows.items():
            print(f'== {address}' + ('' if lines else ': no data stored in the image'))
            print('\n'.join(lines))
        return 0 if all(rows.values()) else 1
    if args.refs:
        values = [int(a, 16) for a in args.address]
        uses = {value: [] for value in values}
        for name, body in functions(tree):
            for value in values:
                uses[value].extend(f'{name}  {line}' for line in references(body, value, args.context))
        for value, lines in uses.items():
            print(f'== {value:#x}' + ('' if lines else ': not found'))
            print('\n'.join(lines))
        return 0 if all(uses.values()) else 1
    names = ['f_' + re.sub(r'^(f_|0x)', '', a.lower()).zfill(8) for a in args.address]
    found = {name: [] for name in names}
    hosted = set()
    for name, body in functions(tree):
        for wanted in names:
            if args.callers:
                if name != wanted and wanted[2:] in body:
                    found[wanted].append(name)
            elif name == wanted:
                lines = listing(body)
                found[wanted] = lines or found[wanted]
                if not lines:
                    hosted.add(wanted)
    for name, lines in found.items():
        note = ' (original code; the host can replace or patch it, see runtime/)' if name in hosted else ''
        print(f'== {name}' + (note if lines else ': not found'))
        print('\n'.join(lines))
    return 0 if all(found.values()) else 1


if __name__ == '__main__':
    sys.exit(main())
