#!/usr/bin/env python3
"""Count the installed DATs that use each effect scheduler stage and generator command.

It walks every routine (chunk kind 0x07) and generator (kind 0x05) of every DAT, with the
section layouts of `ffxi-dat/src/scheduler.rs` and `ffxi-dat/src/particle_gen.rs`.

    nice -n 19 python3 scripts/effect_command_scan.py --game build/game-installs/30261102_0 \\
        --out artifacts/<actor>/effect-command-counts.json [--payload stage:0x36 ...]

Keys:
    stage:0xNN/L       section 2 stage 0xNN of L words. The length can select the meaning.
    stage1:, stage3:   the same for the routine's sections 1 and 3
    gen1: to gen4:     generator command 0xNN of section 1 (per frame), 2 (creation),
                       3 (update) or 4 (expiry), with its length in words
    setup:0xBIT        a set bit of the first word of creation command 0x01
    linked:0xNN        the linked resource kind of creation command 0x01
    header:0xBIT       a set bit of the generator flags word at body +0x68
    attach:M, attachbit:0xBIT   attach mode, and other bits of the attach words
    case:0xNN/...      the words inside a stage that select what its handler does (CASES)
    follow:...         header bit 0x200: the 0x11 life word, and whether each element keeps a frame
    kind:0xNN          chunks of that kind, for scale

A file counts once for a key, in one class. Files that share one path count once.
`--payload KEY` also saves the first records of a key without its length.
"""
import argparse
import collections
import json
import struct
import sys
from pathlib import Path

import event_dat_flag_scan as flags

GENERATOR, SCHEDULER, MZB = 0x05, 0x07, 0x1C
MODEL_KINDS = {0x29, 0x2A}
CHUNK_HEADER = 0x10
LENGTH_MASK = 0x1F
# ffxi-vocab/src/action_anim.rs and kuluu-render-actors/src/look_resolver.rs name these bases.
BASE_CLASSES = [
    (0, 1, 'global'), (216, 217, 'global'),
    (1300, 2800, 'monster or model'), (2800, 3400, 'spell'), (3400, 3908, 'weapon skill'),
    (3908, 4412, 'monster skill'), (4412, 4912, 'ability'), (4912, 5012, 'item'),
    (30704, 31104, 'event scene'), (49391, 49647, 'pet skill'), (49647, 51183, 'monster skill'),
    (51795, 53295, 'monster or model'), (56585, 56785, 'item'),
    (86791, 90000, 'monster skill'), (99907, 100407, 'monster or model'),
    (101739, 110000, 'monster or model'),
]
# FFXiMain.dll holds one u16 file base per race; ffxi-dat/src/main_dll.rs finds each table by its
# first four bytes. The hint, the files per race and the class.
RACE_TABLES = [
    (0xCB81CB81, 768, 'weapon skill'), (0x0BF00BF0, 48, 'weapon skill'),
    (0xB9E2B9E2, 384, 'ability'),
]
RACES = 9
ELEMENTS_FOLLOW, OWN_FRAME, ASSOCIATION = 0x200, 0x800000, 0x11


def _path_case(record):
    flags, easing = struct.unpack_from('<2I', record, 16)
    return f'flags={flags:#x},easing={easing if easing <= 6 else "track"}'


def _shove_case(record):
    authored, reverse, *floats = struct.unpack_from('<2H3f', record, 8)
    return f'authored={bool(authored):d},reverse={bool(reverse):d},values={"/".join(f"{v:g}" for v in floats)}'


# Stage: (bytes that the case needs, its text).
# docs/charts/effects-stages-and-commands-ignored.md, "Cases inside the stages that Kuluu handles".
CASES = {
    0x27: (24, _path_case),
    0x5E: (24, _shove_case),
    0xBF: (24, _shove_case),
    0x73: (20, lambda r: 'named' if any(r[8:12]) else 'no name'),
    0x9F: (9, lambda r: f'reference={r[8]}'),
    0xA9: (21, lambda r: f'mode={r[20]}'),
    0xAA: (21, lambda r: f'mode={r[20]}'),
}


def blocks(body, start):
    """(command, words, offset) of one command list, up to its end command."""
    at = start
    while 0 <= at and at + 4 <= len(body):
        command = body[at]
        words = struct.unpack_from('<H', body, at + 1)[0] & LENGTH_MASK
        if command == 0 or words == 0 or at + words * 4 > len(body):
            return
        yield command, words, at
        at += words * 4


def section(body, slot):
    if len(body) < slot + 4:
        return -1
    return struct.unpack_from('<I', body, slot)[0] - CHUNK_HEADER


def chunks(data):
    at = 0
    while at + CHUNK_HEADER <= len(data):
        word = struct.unpack_from('<I', data, at + 4)[0]
        kind, units = word & 0x7F, (word >> 7) & 0x7FFFF
        if units == 0 or at + units * 16 > len(data):
            return
        yield data[at:at + 4], kind, at + CHUNK_HEADER, at + units * 16
        at += units * 16


def bits(prefix, value):
    return [f'{prefix}:{1 << i:#x}' for i in range(32) if value >> i & 1]


def keys_of(kind, body):
    """(key, record bytes) for each command of one routine or generator."""
    if kind == SCHEDULER:
        for number, slot in ((1, 0x10), (2, 0x14), (3, 0x18)):
            start = section(body, slot)
            if start < 0x20:
                if number != 2:
                    continue
                start = 0x40
            name = 'stage' if number == 2 else f'stage{number}'
            for command, words, at in blocks(body, start):
                record = body[at:at + words * 4]
                yield f'{name}:{command:#04x}/{words}', record
                needs, case = CASES.get(command, (0, None))
                if number == 2 and case and len(record) >= needs:
                    yield f'case:{command:#04x}/{case(record)}', record
        return
    if len(body) < 0x80:
        return
    header, attach, attach2 = (struct.unpack_from(f, body, o)[0] for f, o in
                               (('<I', 0x68), ('<H', 0), ('<H', 2)))
    for key in bits('header', header & ~0x1FF) + bits('attachbit', attach2 << 16):
        yield key, body[:0x80]
    yield f'attach:{attach & 15 | (attach2 & 1) << 4}', body[:0x80]
    if header & ELEMENTS_FOLLOW:
        yield follow_case(body), body[:0x80]
    for number, slot in ((1, 0x70), (2, 0x74), (3, 0x78), (4, 0x7C)):
        for command, words, at in blocks(body, section(body, slot)):
            record = body[at:at + words * 4]
            yield f'gen{number}:{command:#04x}/{words}', record
            if number == 2 and command == 1 and words >= 9:
                for key in bits('setup', struct.unpack_from('<I', record, 4)[0]):
                    yield key, record
                yield f'linked:{record[33]:#04x}', record


def follow_case(body):
    def words(slot, wanted):
        return next((struct.unpack_from('<I', body, at + 4)[0]
                     for command, size, at in blocks(body, section(body, slot))
                     if command == wanted and size >= 2), None)
    follow, setup = words(0x70, ASSOCIATION), words(0x74, 0x01) or 0
    frame = 'own' if setup & OWN_FRAME else 'shared'
    return f'follow:{"none" if follow is None else f"{follow:#x}"}/{frame} frame'


def race_ranges(dll):
    """File ranges of the per-race action motion files."""
    out = []
    for hint, files, name in RACE_TABLES:
        at = dll.find(struct.pack('>I', hint))
        if at < 0:
            sys.exit(f'FFXiMain.dll: race table {hint:#010x} not found')
        bases = struct.unpack_from(f'<{RACES}H', dll, at)
        out += [(base, base + files, name) for base in sorted(set(bases)) if base]
    return out


def file_classes(install, zone_files, ranges):
    """{path: (file id, class)}; a class of None is left to the file's contents."""
    out = {}
    limit = max(len(vt) for _, vt, _ in install.tables)
    for file_id in range(limit):
        path = install.resolve(file_id)
        if path is None:
            continue
        name = 'zone' if file_id in zone_files else next(
            (c for lo, hi, c in ranges if lo <= file_id < hi), None)
        old = out.get(path)
        if old is None or (old[1] is None and name):
            out[path] = (file_id, name)
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', required=True, help='install root holding VTABLE.DAT')
    ap.add_argument('--out', required=True)
    ap.add_argument('--payload', action='append', default=[], metavar='KEY',
                    help='also save records of this key, without its length')
    ap.add_argument('--payload-limit', type=int, default=400)
    args = ap.parse_args(argv)
    install = flags.Install(args.game)
    zone_files = {z + (100 if z < 256 else 83635) for z in range(1000)}
    ranges = BASE_CLASSES + race_ranges((Path(args.game) / 'FFXiMain.dll').read_bytes())
    counts = {}
    payloads = collections.defaultdict(list)
    totals = collections.Counter()
    wanted = set(args.payload)
    for path, (file_id, name) in sorted(file_classes(install, zone_files, ranges).items(), key=lambda kv: kv[1][0]):
        data = Path(path).read_bytes()
        found, kinds, directory = collections.Counter(), collections.Counter(), []
        for chunk, kind, start, end in chunks(data):
            kinds[kind] += 1
            if kind == 0x01:
                directory.append(chunk)
            elif kind == 0x00 and directory:
                directory.pop()
            if kind not in (GENERATOR, SCHEDULER):
                continue
            for key, record in keys_of(kind, data[start:end]):
                found[key] += 1
                bare = key.split('/')[0]
                if bare in wanted and len(payloads[bare]) < args.payload_limit:
                    where = b'/'.join(directory + [chunk]).decode('latin1').replace('\0', '')
                    payloads[bare].append([file_id, where, record.hex(' ', 4)])
        if not kinds[GENERATOR] and not kinds[SCHEDULER]:
            continue
        if name is None or (name == 'zone' and not kinds[MZB]):
            name = 'zone' if kinds[MZB] else 'monster or model' if MODEL_KINDS & kinds.keys() else 'other'
        totals[name] += 1
        found.update({f'kind:{k:#04x}': n for k, n in kinds.items()})
        for key, uses in found.items():
            row = counts.setdefault(key, {'files': 0, 'uses': 0, 'classes': collections.Counter(), 'first': {}})
            row['files'] += 1
            row['uses'] += uses
            row['classes'][name] += 1
            first = row['first'].setdefault(name, [])
            if len(first) < 12:
                first.append(file_id)
    result = {'files_with_effects': dict(totals), 'counts': dict(sorted(counts.items())), 'payloads': payloads}
    Path(args.out).write_text(json.dumps(result, indent=1))
    print(json.dumps(dict(totals)))
    return 0


if __name__ == '__main__':
    sys.exit(main())
