#!/usr/bin/env python3
"""Count the control codes in the English string tables of an installed game.

    python3 scripts/text_control_code_scan.py [--game ROOT] [--out FILE]
    python3 scripts/text_control_code_scan.py --find '7f b4' [--limit 40]
    python3 scripts/text_control_code_scan.py --show 6420:63 7027:828

Each string is walked with the operand lengths of the reference text expander, so an
operand never counts as a code. A key is a code with its argument form: `1e 05` is
colour 5, `7f 31` a prompt, `01 23 P` an inline tag of kind 0x23 with a parameter
operand, `sjis 87b2` a double-byte pair outside standard Shift-JIS.
`n` in a key stands for a parameter number.

`--find` lists the strings that hold a key, and `--show` prints the bytes of single
strings as file id and entry. Both print game text for local reading only.

The table list is the English resource list of the client plus the files that the
`ffxi-dat` crate names. Every table is classed by its file signature.
"""
import argparse
import collections
import json
import pathlib
import struct
import sys

import event_dat_flag_scan as flags

ROOT = pathlib.Path(__file__).resolve().parent.parent

# English entries of the client's language resource list, below the four zone text bands.
RESOURCE_FILES = [
    0x9a76, 0x9a75, 0xd8ad, 0xd8ae, 0xd8ab, 0x3f, 0xd95d, 0xd95e, 0x30, 0xd960, 0x32,
    *range(0xd962, 0xd967), 0xd8a9, 0xd96d, 0xd980, *range(0xd969, 0xd96d), 0xd971,
    0xd972, 0xd985, 0xd98c, 0xd988, 0xd986, 0xd98e, 0xd97a, 0xd983, 0xd989, 0xd98d,
    0xd97c, 0xd987, 0xd98a, 0xd98b, 0x5b, 0x49, 0xd977, 0xd97b, 0x4a, 0x4b, 0xd973,
    0xd976, 0x5f, 0xd978, 0xd979, 0xd97d, 0xd97e, 0xd8d0, 0x4c, 0xd974, 0x4d, 0x55,
    0x56, 0x57, 0x9a85, 0xd975, 0xd97f, *range(0xd998, 0xd9ad), *range(0xd9b4, 0xd9bf),
    0x52, 0x51, 0xd996, 0xd995, 0xd981, 0xd982, 0x1b6d, 0x1b6f, 0x1b71, 0x1b73, 0x1b75,
    0x1b77, 0x1b7b, 0x1b7f,
]
# Files that `ffxi-dat` reads by constant: format, refusal, lobby and ballista strings,
# weekday names, region and naming words.
CRATE_FILES = [47, 48, 49, 50, 57, 55474, 55649, 55667, 55668, 55669, 55670, 55671]

DIALOG_NAMES = {
    7021: 'skill names', 7025: 'emote lines', 7027: 'basic messages', 7031: 'system messages',
    7035: 'monster skill names',
}
# Text code bands: ffxi-dat/src/event_locate.rs `string_dat_file_id` and the shared bands.
ZONE_BANDS = [(0, 256, 6420), (256, 556, 85335), (1000, 1032, 56945), (2000, 2300, 66511)]

ONE_BYTE = {0x07, 0x08, 0x09, 0x0b, 0x1d}
ONE_OPERAND = {0x05, 0x0a, 0x0c, 0x0d, 0x0e, 0x10, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17,
               0x18, 0x19, 0x1a, 0x1c}
# Second bytes of 0x7F whose operand the expander reads.
AUTO_OPERAND = {0x80, 0x81, 0x84, 0x86, 0x87, 0x88, 0x8f, 0x92, *range(0x94, 0x9c),
                *range(0xa0, 0xad), 0xb0, 0xb1, 0xb4, 0xb5, 0xb7}
PROMPT_OPERANDS = {0x34: 1, 0x35: 1, 0x36: 1, 0x38: 2}

D_MSG = b'd_msg\0\0\0'
XISTRING = b'XISTRING'
ITEM_BLOCK = 0x1400
ITEM_ICON_OFFSET = 0x280
# Codes of the format strings: a lead, a code byte, then typed operands or a branch length.
FORMAT_LEAD = b'\xfa\x40'
FORMAT_BRANCH = {'fa40 84', 'fa40 85', 'fa40 86'}
FORMAT_OPERANDS = {0x01: 1, 0x03: 2}
PLAIN = {'d_msg', 'XISTRING', 'item'}
# Zone text file 57946 writes `7F 81`, `7F 82` and `7F 83` with other operands than the expander reads.
OLD_FORM_ZONE = 1001


def is_lead(b):
    return 0x81 <= b <= 0x9f or 0xe0 <= b <= 0xfc


def standard_pair(pair):
    try:
        return len(pair.decode('cp932')) == 1 and not 0xf0 <= pair[0] <= 0xf9
    except UnicodeDecodeError:
        return False


def tag_shape(data):
    """The operands of an inline tag: P a parameter, B and W literals, x other bytes."""
    shape, at = '', 0
    while at < len(data):
        if data[at] == 0x82 and at + 4 <= len(data):
            shape, at = shape + 'P', at + 4
        elif data[at] == 0x81 and at + 3 <= len(data):
            shape, at = shape + 'B', at + 3
        else:
            return shape + 'x' * (len(data) - at)
    return shape


def codes(raw):
    """Each (key, offset) of one string."""
    out, i = [], 0
    while i < len(raw):
        b = raw[i]
        nxt = raw[i + 1] if i + 1 < len(raw) else None
        if b == 0:
            break
        if b == 0x01:
            if nxt is None or i + 2 >= len(raw):
                out.append(('01 cut', i))
                break
            kind, data = raw[i + 2], raw[i + 3:i + 2 + nxt]
            out.append((f'01 {kind:02x} {tag_shape(data)}'.strip(), i))
            i += nxt + 2
        elif b in (0x02, 0x03):
            out.append((f'{b:02x} n n', i))
            i += 3
        elif b in ONE_BYTE:
            out.append((f'{b:02x}', i))
            i += 1
        elif b in ONE_OPERAND:
            out.append((f'{b:02x} n', i))
            i += 2
        elif b in (0x1e, 0x1f):
            out.append((f'{b:02x} {nxt if nxt is not None else 0:02x}', i))
            i += 2
        elif b == 0x7f:
            kind = nxt or 0
            if kind in AUTO_OPERAND:
                mode = f'{raw[i + 2]:02x}' if kind == 0x80 and i + 2 < len(raw) else 'n'
                out.append((f'7f {kind:02x} {mode}', i))
                i += 3
            else:
                out.append((f'7f {kind:02x}', i))
                i += 2 + PROMPT_OPERANDS.get(kind, 0)
        elif b < 0x20:
            out.append((f'{b:02x} other', i))
            i += 1
        elif is_lead(b) and nxt is not None:
            if not standard_pair(raw[i:i + 2]):
                out.append((f'sjis {b:02x}{nxt:02x}', i))
            i += 2
        else:
            if b >= 0x80:
                out.append((f'byte {b:02x}', i))
            i += 1
    return out


def plain_codes(raw):
    """Each (key, offset) of a string that the expander does not read: menus, help, items."""
    out, i = [], 0
    while i < len(raw):
        b = raw[i]
        if raw[i:i + 2] == FORMAT_LEAD and i + 2 < len(raw):
            out.append((f'fa40 {raw[i + 2]:02x}', i))
            i += 3
            if out[-1][0] in FORMAT_BRANCH:
                i += 1
            while i < len(raw) and raw[i] in FORMAT_OPERANDS and out[-1][0] not in FORMAT_BRANCH:
                i += 1 + FORMAT_OPERANDS[raw[i]]
        elif b < 0x20 or b == 0x7f:
            out.append((f'plain {b:02x}', i))
            i += 1
        elif is_lead(b) and i + 1 < len(raw):
            if not standard_pair(raw[i:i + 2]):
                out.append((f'sjis {b:02x}{raw[i + 1]:02x}', i))
            i += 2
        elif b == 0x25 and raw[i + 1:i + 2].isalnum():
            out.append((f'%{chr(raw[i + 1])}', i))
            i += 2
        else:
            if b >= 0x80:
                out.append((f'byte {b:02x}', i))
            i += 1
    return out


def dialog_strings(data):
    if len(data) < 8 or flags.u32(data, 0) != (0x10000000 + len(data) - 4) & 0xffffffff:
        return None
    first = flags.u32(data, 4) ^ 0x80808080
    if first < 4 or first % 4 or first > len(data) - 4:
        return None
    starts = [flags.u32(data, 4 + 4 * i) ^ 0x80808080 for i in range(first // 4)]
    ends = dict(zip(sorted(set(starts)), sorted(set(starts))[1:] + [len(data) - 4]))
    return [((i,), bytes(b ^ 0x80 for b in data[4 + s:4 + ends[s]])) for i, s in enumerate(starts)]


def field_string(entry, at):
    if at + 28 > len(entry):
        return None
    return entry[at + 28:].split(b'\0', 1)[0]


def d_msg_strings(data):
    if data[:8] != D_MSG:
        return None
    header, index, size, _, count = struct.unpack_from('<5I', data, 0x18)
    body = data[header:]
    if flags.u16(data, 0x0a):
        body = bytes(b ^ 0xff for b in body)
    out = []
    for i in range(count):
        at, length = (struct.unpack_from('<2I', body, i * 8) if index else (i * size, size))
        entry = body[index + at:index + at + length] if index else body[at:at + length]
        fields = flags.u32(entry, 0) if len(entry) >= 4 else 0
        for f in range(min(fields, 64)):
            offset, kind = struct.unpack_from('<2I', entry, 4 + 8 * f)
            text = field_string(entry, offset) if kind == 0 else None
            if text:
                out.append(((i, f), text))
    return out


def xistring_strings(data):
    if data[:8] != XISTRING:
        return None
    count, index = struct.unpack_from('<2I', data, 0x24)
    base = 0x38 + index
    out = []
    for i in range(count):
        at, length = struct.unpack_from('<IH', data, 0x38 + 12 * i)
        out.append(((i,), data[base + at:base + at + length].split(b'\0', 1)[0]))
    return out


ROTATE = bytes((b >> 5 | b << 3) & 0xff for b in range(256))


def item_strings(data):
    """Item, currency and puppet blocks: the text fields of each record's string table."""
    if not data or len(data) % ITEM_BLOCK:
        return None
    out = []
    for block in range(len(data) // ITEM_BLOCK):
        raw = data[block * ITEM_BLOCK:block * ITEM_BLOCK + ITEM_ICON_OFFSET].translate(ROTATE)
        item = flags.u32(raw, 0)
        for probe in range(0x10, ITEM_ICON_OFFSET - 8, 4):
            count = flags.u32(raw, probe)
            if not 1 <= count <= 9 or flags.u32(raw, probe + 4) != 4 + 8 * count:
                continue
            for f in range(count):
                at = flags.u32(raw, probe + 4 + 8 * f)
                if probe + at + 28 > len(raw) or flags.u32(raw, probe + at) != 1:
                    continue
                text = field_string(raw, probe + at)
                if text:
                    out.append(((item, f), text))
            break
    return out or None


def table_strings(data):
    for name, read in (('zone text', dialog_strings), ('d_msg', d_msg_strings),
                       ('XISTRING', xistring_strings), ('item', item_strings)):
        try:
            strings = read(data)
        except struct.error:
            strings = None
        if strings is not None:
            return name, strings
    return None, None


def tables(install):
    """(class, label, file id, strings) of each English table."""
    for low, high, base in ZONE_BANDS:
        for zone in range(low, high):
            path = install.resolve(zone + base)
            strings = dialog_strings(path.read_bytes()) if path else None
            if strings is not None:
                yield 'old-form text' if zone == OLD_FORM_ZONE else 'zone text', f'zone {zone}', zone + base, strings
    for file_id in sorted(set(RESOURCE_FILES + CRATE_FILES)):
        path = install.resolve(file_id)
        if path is None:
            continue
        kind, strings = table_strings(path.read_bytes())
        if kind is None:
            yield 'no text', '', file_id, []
        elif kind == 'zone text':
            yield DIALOG_NAMES.get(file_id, 'other dialog table'), '', file_id, strings
        else:
            yield kind, '', file_id, strings


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', help='install root holding VTABLE.DAT; default the baseline game')
    ap.add_argument('--out', type=pathlib.Path)
    ap.add_argument('--find', help='list the strings that hold this key')
    ap.add_argument('--limit', type=int, default=40)
    ap.add_argument('--show', nargs='+', metavar='FILE:ENTRY[:FIELD]')
    args = ap.parse_args(argv)
    game = args.game
    if not game:
        import build_storage
        baseline = json.loads((ROOT / 'reference/baseline.json').read_text())
        game = pathlib.Path(build_storage.PRIMARY) / baseline['game']
    install = flags.Install(game)
    if args.show:
        for want in args.show:
            file_id, *key = map(int, want.split(':'))
            path = install.resolve(file_id)
            if path is None:
                raise SystemExit(f'file id {file_id} is not in the install; zone text ids are zone + band base, see ZONE_BANDS')
            _, strings = table_strings(path.read_bytes())
            for where, raw in strings or []:
                if list(where[:len(key)]) == key:
                    print(f'{file_id}:{where} {raw!r}')
        return 0
    counts = collections.defaultdict(lambda: collections.defaultdict(
        lambda: {'strings': 0, 'distinct': set(), 'files': set(), 'first': []}))
    coverage = collections.defaultdict(lambda: {'files': 0, 'strings': 0, 'file_ids': []})
    distinct = collections.defaultdict(set)
    shown = 0
    for kind, label, file_id, strings in tables(install):
        cover = coverage[kind]
        cover['files'] += 1
        cover['strings'] += len(strings)
        distinct[kind].update(raw for _, raw in strings)
        if not label:
            cover['file_ids'].append(file_id)
        for where, raw in strings:
            found = {key for key, _ in (plain_codes if kind in PLAIN else codes)(raw)}
            for key in found:
                entry = counts[key][kind]
                entry['strings'] += 1
                entry['distinct'].add(raw)
                entry['files'].add(file_id)
                if len(entry['first']) < 4:
                    entry['first'].append(f"{label or file_id}:{':'.join(map(str, where))}")
            if args.find in found and shown < args.limit:
                shown += 1
                print(f'{label or file_id} {where} {raw!r}')
    if args.find:
        return 0
    for kind, cover in coverage.items():
        cover['distinct'] = len(distinct[kind])
    result = {
        'coverage': coverage,
        'codes': {key: {kind: {**e, 'files': len(e['files']), 'distinct': len(e['distinct'])} for kind, e in by.items()}
                  for key, by in sorted(counts.items())},
    }
    text = json.dumps(result, indent=1)
    args.out.write_text(text + '\n') if args.out else print(text)
    return 0


if __name__ == '__main__':
    sys.exit(main())
