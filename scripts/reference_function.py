#!/usr/bin/env python3
"""List the instructions or callers of a function in the baseline translation.

Reads the generated tree of the baseline game, so an address never comes from
another game version. The output is evidence to read, never text to copy into
Kuluu or a document.

    reference_function.py 1014d240              instruction listing
    reference_function.py 1014d240 --callers    functions that name it
    reference_function.py 0x5e --refs -C 2      instructions that hold the constant or address
    reference_function.py 1032b1c0 --data 32    bytes of the image: a table, vtable or string
    reference_function.py casttime --string     addresses of a text, and the code and data that name each one
"""
import argparse
import bisect
import json
import os
import pathlib
import re
import struct
import sys

import build_storage

# A function that the host can replace or patch keeps its original code in `f_ADDRESS_body`.
FUNCTION = re.compile(r'^void (f_[0-9a-f]{8})(?:_body)?\(Guest\* g\)\n\{.*?^\}', re.M | re.S)
CONSTANT = re.compile(r'(?:\b0x|\bf_)0*([0-9a-f]+)')
LINE = re.compile(r'^ +/\* ([0-9a-f]{8}: .*?) \*/|^(L_[0-9a-f]+)', re.M)


MOST_STRINGS = 40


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
        for match in FUNCTION.finditer(path.read_text(encoding='latin-1')):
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


def sections(image):
    """Yield (loaded address, size, file offset) for each section stored in the image."""
    header = struct.unpack_from('<I', image, 0x3c)[0]
    count, optional = struct.unpack_from('<H', image, header + 6)[0], struct.unpack_from('<H', image, header + 20)[0]
    base = struct.unpack_from('<I', image, header + 52)[0]
    for index in range(count):
        start, size, at = struct.unpack_from('<III', image, header + 24 + optional + 40 * index + 12)
        yield base + start, size, at


def dump(image, address, count):
    """Return lines of 16 bytes at a loaded address, as dwords and text."""
    data = b''
    for start, size, at in sections(image):
        if start <= address < start + size:
            data = image[at + address - start:at + min(address - start + count, size)]
    lines = []
    for offset in range(0, len(data), 16):
        row = data[offset:offset + 16]
        words = ' '.join(row[i:i + 4][::-1].hex() for i in range(0, len(row), 4))
        text = ''.join(chr(byte) if 32 <= byte < 127 else '.' for byte in row)
        lines.append(f'{address + offset:08x}: {words:<35}  {text}')
    return lines


def table_entries(image, value):
    """Return the aligned loaded addresses whose dword is the value: table, vtable and data pointers."""
    word, found = struct.pack('<I', value), []
    for start, size, at in sections(image):
        place = image.find(word, at, at + size)
        while place >= 0:
            if (place - at) % 4 == 0:
                found.append(start + place - at)
            place = image.find(word, place + 1, at + size)
    return found


def strings(image, text):
    """Return (loaded address of the whole string, string) for each stored string that holds the text."""
    needle, found = text.encode('cp932'), []
    for start, size, at in sections(image):
        place = image.find(needle, at, at + size)
        while place >= 0:
            first = image.rfind(b'\0', at, place) + 1 or at
            last = image.find(b'\0', place, at + size)
            last = at + size if last < 0 else last
            found.append((start + first - at, image[first:last].decode('cp932', 'replace')))
            place = image.find(needle, last, at + size)
    return found


def kept(tree, store, build):
    """Return build(files), kept in `store` until the translation changes."""
    files = sorted((tree / 'all').glob('funcs_*.c'))
    stamp = [[path.name, path.stat().st_size, path.stat().st_mtime_ns] for path in files]
    try:
        saved = json.loads(store.read_text())
        if saved['tree'] == str(tree) and saved['stamp'] == stamp:
            return saved['index']
    except (OSError, ValueError, KeyError):
        pass
    index = build(files)
    store.parent.mkdir(parents=True, exist_ok=True)
    part = store.with_suffix(f'.{os.getpid()}')
    part.write_text(json.dumps({'tree': str(tree), 'stamp': stamp, 'index': index}))
    part.replace(store)
    return index


def function_index(tree, store):
    """Return {name: [[file, offset, length], ...]}."""
    def build(files):
        index = {}
        for path in files:
            data = path.read_bytes().decode('latin-1')
            for match in FUNCTION.finditer(data):
                index.setdefault(match[1], []).append([path.name, match.start(), match.end() - match.start()])
        return index
    return kept(tree, store, build)


def constant_index(tree, store):
    """Return {hex value: [function name, ...]} for each constant and function that a body names."""
    def build(_files):
        index = {}
        for name, body in functions(tree):
            for value in set(CONSTANT.findall(body)):
                index.setdefault(value, []).append(name)
        return index
    return kept(tree, store, build)


def users(tree, index, constants, value):
    """Yield (name, body) for each function that names the value, without a scan of the tree."""
    for name in dict.fromkeys(constants.get(f'{value:x}', [])):
        for body in bodies(tree, index[name]):
            yield name, body


def bodies(tree, places):
    """Return the text of each indexed place."""
    texts = []
    for name, start, length in places:
        with open(tree / 'all' / name, 'rb') as handle:
            handle.seek(start)
            texts.append(handle.read(length).decode('latin-1'))
    return texts


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('address', nargs='+', help='address with or without f_ or 0x, or the text for --string')
    parser.add_argument('--callers', action='store_true', help='print the functions and data tables that name each address')
    parser.add_argument('--refs', action='store_true', help='read each argument as a hex constant and list its uses')
    parser.add_argument('-C', '--context', type=int, default=0, help='instructions kept around each --refs use')
    parser.add_argument('--string', action='store_true', help='find each argument as text in the image')
    parser.add_argument('--data', type=lambda text: int(text, 0), metavar='BYTES', help='print this many bytes of the image at each address')
    args = parser.parse_args(argv)
    tree, build = baseline_tree(build_storage.PRIMARY)
    print(f'# {tree} (game build {build})')
    root = pathlib.Path(build_storage.PRIMARY)
    image_path = tree / 'images' / build / 'FFXiMain.unpacked.dll'
    if args.data:
        image = image_path.read_bytes()
        rows = {address: dump(image, int(address, 16), args.data) for address in args.address}
        for address, lines in rows.items():
            print(f'== {address}' + ('' if lines else ': no data stored in the image'))
            print('\n'.join(lines))
        return 0 if all(rows.values()) else 1
    index = function_index(tree, root / 'build/reference-function-index.json')
    if args.string or args.refs or args.callers:
        constants = constant_index(tree, root / 'build/reference-constant-index.json')
    if args.string:
        image, missing = image_path.read_bytes(), False
        found = {text: strings(image, text) for text in args.address}
        shown = {address for hits in found.values() for address, _ in hits[:MOST_STRINGS]}
        uses = {address: table_entries(image, address) for address in shown}
        code = {address: [name for name, body in users(tree, index, constants, address) if references(body, address)]
                for address in shown}
        for text, hits in found.items():
            print(f'== {text!r}' + ('' if hits else ': not found'))
            if len(hits) > MOST_STRINGS:
                print(f'{len(hits)} strings hold it; these are the first {MOST_STRINGS}. Give a longer text.')
                hits = hits[:MOST_STRINGS]
            missing = missing or not hits
            for address, whole in hits:
                named = code[address] + [f'data {place:08x}' for place in uses[address]]
                print(f'{address:08x}  {whole[:80]!r}  named by: {", ".join(named) or "nothing found"}')
        return 1 if missing else 0
    names = ['f_' + re.sub(r'^(f_|0x)', '', a.lower()).zfill(8) for a in args.address]
    if args.refs or args.callers:
        uses = {name: [] for name in names}
        for wanted in uses:
            for name, body in users(tree, index, constants, int(wanted[2:], 16)):
                if args.refs:
                    uses[wanted].extend(f'{name}  {line}' for line in references(body, int(wanted[2:], 16), args.context))
                elif name != wanted and wanted[2:] in body and name not in uses[wanted]:
                    uses[wanted].append(name)
        image = image_path.read_bytes() if image_path.exists() else None
        for wanted, lines in uses.items():
            if image:
                lines.extend(f'{place:08x}  data holds it' for place in table_entries(image, int(wanted[2:], 16)))
            title = f'{int(wanted[2:], 16):#x}' if args.refs else wanted
            print(f'== {title}' + ('' if lines else ': not found'))
            print('\n'.join(lines))
        return 0 if all(uses.values()) else 1
    starts, missing = sorted(index), False
    for wanted in names:
        name, inside = wanted, ''
        if wanted not in index:
            name = starts[max(0, bisect.bisect(starts, wanted) - 1)]
            inside = f' is inside {name}'
        listings = [listing(body) for body in bodies(tree, index[name])]
        lines = max(listings, key=len)
        if inside and not any(line.startswith(wanted[2:]) for line in lines):
            print(f'== {wanted}: not found')
            missing = True
            continue
        note = '' if all(listings) else ' (original code; the host can replace or patch it, see runtime/)'
        print(f'== {wanted}{inside}{note}')
        print('\n'.join(lines))
    return 1 if missing else 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except BrokenPipeError:
        os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
