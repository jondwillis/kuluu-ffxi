#!/usr/bin/env python3
"""Find event DAT witnesses for the opcode 0x33 and 0x94 entity flag writes.

Opcode 0x33 `<v>` writes bit 0 of v to +0x120 bit 0x200000 of the event entity.
Opcode 0x94 `<v> <actor u32>` writes it to +0x12C bit 0x20000 of the named actor.
The 0x94 bit persists after the event ends; the 0x33 bit does not.

The walk follows every branch from each event entry with a bounded call stack.
It reports each clear (v bit 0 = 0) reached after a set of the same flag on the
same entity, in one event and, for 0x94, across events of one zone.
Bytecode is read as evidence only; no bytecode is printed or stored.

Widths come from the Kuluu event VM table (ffxi-event/src/opcode_meta.rs),
dumped by `ffxi-event/examples/event-op-widths.rs`. Successor rules for the
branch opcodes are in `successors`; the reference handlers they come from are
listed in docs/event-op-sub-widths-survey-131d-n545-20261209.json.

    python3 scripts/event_dat_flag_scan.py --game build/game-installs/30261102_0 \
        --output build/<actor>/flag-scan.json [zone ...]
"""
import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import sys

REPO = Path(__file__).resolve().parents[1]

# ffxi-dat/src/event_locate.rs and the generated ZONE_DAT_THRESHOLD.
EVENT_DAT_LO_OFFSET = 5820
EVENT_DAT_HI_OFFSET = 84735
ZONE_DAT_THRESHOLD = 256
EVENT_DAT_ZONE_ID_MAX = 299

OP_END, OP_GOTO, OP_IF, OP_GOSUB, OP_RETURN = 0x00, 0x01, 0x02, 0x1A, 0x1B
OP_BITTEST, OP_ENTITY_VALID, OP_RANGE_RECT = 0x3E, 0x44, 0x82
OP_STRINGOPS = 0x9D
OP_FLAG33, OP_FLAG94 = 0x33, 0x94
STRING_INDEXED_CALL, STRING_COMPARE, STRING_COMPARE_WORK = 0x07, 0x08, 0x09
REFERENCE_FLAG, REFERENCE_INDEX_MASK = 0x8000, 0x7FFF
EVENT_ID_PLACEHOLDER = 0xFFFF

EVENT_ENTITY = 0x7FFFFFF8
PLAYER_ACTORS = {0x7FFFFFC0, 0x7FFFFFF0, 0x7FFFFFF9}
CALL_DEPTH = 16
STATE_LIMIT = 200_000
CALL_TABLE_LIMIT = 64


def u16(data, pos):
    if pos < 0 or pos + 2 > len(data):
        return None
    return data[pos] | data[pos + 1] << 8


def u32(data, pos):
    if pos < 0 or pos + 4 > len(data):
        return None
    return struct.unpack_from('<I', data, pos)[0]


class Widths:
    """The Kuluu width table: `fixed[op]` and `sub[op][sub]`."""

    def __init__(self, table):
        self.fixed = list(table['fixed'])
        self.sub = {int(op): {int(s): w for s, w in subs.items()}
                    for op, subs in table['sub'].items()}

    def width(self, data, pc):
        """Width of the instruction at pc, or None when the table has none."""
        op = data[pc]
        if op >= len(self.fixed):
            return None
        if op in self.sub:
            if pc + 1 >= len(data):
                return None
            return self.sub[op].get(data[pc + 1])
        return self.fixed[op] or None


def load_widths(path=None):
    if path:
        return Widths(json.loads(Path(path).read_text()))
    cmd = [sys.executable, str(REPO / 'scripts' / 'cargo.py'), 'run', '-q', '-p', 'ffxi-event',
           '--example', 'event-op-widths']
    out = subprocess.run(cmd, cwd=REPO, check=False, capture_output=True, text=True).stdout
    line = next((ln for ln in out.splitlines() if ln.startswith('{"fixed"')), None)
    if line is None:
        raise SystemExit('event-op-widths printed no table; pass --widths')
    return Widths(json.loads(line))


def entity_of(operand, block_actor):
    """The entity a 0x94 actor operand names, following the reference resolver."""
    if operand == EVENT_ENTITY or operand & 0xFF000000 == 0:
        return block_actor
    if operand in PLAYER_ACTORS:
        return 'player'
    if 0x7FFFFFC0 <= operand <= 0x7FFFFFF9:
        return f'special:{operand:#010x}'
    return operand


def call_targets(data, pc, references):
    """Callees of 0x9D case 7: entry index of the u16 table at the +2 offset.

    A reference-table index is a constant. A work index is not, so every
    in-range table entry is a candidate; `guessed` marks that case.
    """
    table = u16(data, pc + 2)
    index = u16(data, pc + 4)
    if table is None or index is None:
        return [], False
    if index & REFERENCE_FLAG:
        ref = index & REFERENCE_INDEX_MASK
        if ref >= len(references):
            return [], False
        value = struct.unpack('<h', struct.pack('<H', references[ref] & 0xFFFF))[0]
        target = u16(data, table + 2 * value)
        return ([target] if target is not None and target < len(data) else []), False
    targets = []
    for k in range(CALL_TABLE_LIMIT):
        target = u16(data, table + 2 * k)
        if target is None or target == 0 or target >= len(data):
            break
        targets.append(target)
    return targets, True


def successors(data, pc, widths, references):
    """(kind, targets, note) for the instruction at pc.

    kind is 'stop', 'next', 'call' (targets = callees, then the return site
    as the last entry) or 'bad' (note says why the walk cannot continue).
    """
    op = data[pc]
    if op in (OP_END, OP_RETURN):
        return 'stop', [], None
    if op == OP_GOTO:
        return 'next', [u16(data, pc + 1)], None
    if op == OP_IF:
        return 'next', [u16(data, pc + 6), pc + 8], None
    if op == OP_GOSUB:
        return 'call', [u16(data, pc + 1), pc + 3], None
    if op == OP_BITTEST:
        return 'next', [u16(data, pc + 5), pc + 7], None
    if op == OP_ENTITY_VALID:
        return 'next', [u16(data, pc + 3), pc + 5], None
    if op == OP_RANGE_RECT:
        # Reference 0x100b9040: a hit advances 7, a miss jumps to the u16 at +5.
        return 'next', [u16(data, pc + 5), pc + 7], None
    if op == OP_STRINGOPS and pc + 1 < len(data):
        sub = data[pc + 1]
        if sub == STRING_INDEXED_CALL:
            targets, guessed = call_targets(data, pc, references)
            return 'call', targets + [pc + 6], 'guessed-call-table' if guessed else None
        if sub == STRING_COMPARE:
            # Reference 0x100ba646: a match advances 23, else jump to +21.
            return 'next', [u16(data, pc + 21), pc + 23], None
        if sub == STRING_COMPARE_WORK:
            # Reference 0x100ba741: a match advances 9, else jump to +7.
            return 'next', [u16(data, pc + 7), pc + 9], None
    if data[pc] >= len(widths.fixed):
        return 'bad', [], f'opcode {op:#04x} outside the table'
    width = widths.width(data, pc)
    if width is None:
        sub = data[pc + 1] if pc + 1 < len(data) else None
        if widths.fixed[op] == 0:
            return 'stop', [], None
        return 'bad', [], f'no width for {op:#04x} sub {sub}'
    return 'next', [pc + width], None


def flag_write(data, pc, block_actor):
    """(flag, entity, value) for a 0x33 or 0x94 at pc, else None."""
    op = data[pc]
    if op == OP_FLAG33 and pc + 1 < len(data):
        return '0x33', block_actor, data[pc + 1] & 1
    if op == OP_FLAG94 and pc + 5 < len(data):
        return '0x94', entity_of(u32(data, pc + 2), block_actor), data[pc + 1] & 1
    return None


def walk(data, entry, widths, references, block_actor):
    """Walk every path from entry. Returns the flag writes and the coverage."""
    writes = {}
    set_then_clear = set()
    problems = set()
    seen = set()
    stack = [(entry, (), frozenset())]
    while stack:
        pc, calls, flags = stack.pop()
        if pc is None or pc >= len(data):
            problems.add('pc outside the event data')
            continue
        if (pc, calls, flags) in seen:
            continue
        seen.add((pc, calls, flags))
        if len(seen) > STATE_LIMIT:
            problems.add('state limit')
            break
        write = flag_write(data, pc, block_actor)
        if write:
            flag, entity, value = write
            writes[pc] = (flag, entity, value)
            held = {f for f in flags if f[:2] == (flag, entity)}
            flags = flags - held
            if value:
                flags = flags | {(flag, entity, pc)}
            for _, _, set_pc in held if not value else ():
                set_then_clear.add((pc, flag, entity, set_pc))
        kind, targets, note = successors(data, pc, widths, references)
        if note:
            problems.add(note)
        if kind == 'bad':
            continue
        if kind == 'stop':
            if data[pc] == OP_RETURN and calls:
                stack.append((calls[-1], calls[:-1], flags))
            continue
        if kind == 'call':
            *callees, ret = targets
            if len(calls) >= CALL_DEPTH:
                problems.add('call depth')
                continue
            for callee in callees:
                stack.append((callee, calls + (ret,), flags))
            continue
        for target in targets:
            stack.append((target, calls, flags))
    return writes, set_then_clear, problems


def parse_event_dat(raw):
    """Blocks as (actor, [(ordinal, event id, entry)], references, event data)."""
    count = struct.unpack_from('<I', raw, 0)[0]
    sizes = struct.unpack_from(f'<{count}I', raw, 4)
    pos = 4 + 4 * count
    blocks = []
    for size in sizes:
        actor, tags = struct.unpack_from('<II', raw, pos)
        offsets = struct.unpack_from(f'<{tags}H', raw, pos + 8)
        ids = struct.unpack_from(f'<{tags}H', raw, pos + 8 + 2 * tags)
        cur = pos + 8 + 4 * tags
        imed = struct.unpack_from('<I', raw, cur)[0]
        refs = list(struct.unpack_from(f'<{imed}I', raw, cur + 4))
        cur += 4 + 4 * imed
        length = struct.unpack_from('<I', raw, cur)[0]
        data = raw[cur + 4:cur + 4 + length]
        events = [(i, ids[i], offsets[i]) for i in range(tags)]
        blocks.append((actor, events, refs, data))
        pos += size
    return blocks


class Install:
    def __init__(self, root):
        self.root = Path(root)
        self.tables = []
        for index in range(1, 10):
            folder = self.root if index == 1 else self.root / f'ROM{index}'
            suffix = '' if index == 1 else str(index)
            vt, ft = folder / f'VTABLE{suffix}.DAT', folder / f'FTABLE{suffix}.DAT'
            if vt.exists() and ft.exists():
                self.tables.append((index, vt.read_bytes(), ft.read_bytes()))

    def resolve(self, file_id):
        for index, vt, ft in reversed(self.tables):
            if file_id < len(vt) and vt[file_id] == index:
                word = struct.unpack_from('<H', ft, file_id * 2)[0]
                rom = 'ROM' if index == 1 else f'ROM{index}'
                path = self.root / rom / str(word >> 7) / f'{word & 127}.DAT'
                return path if path.exists() else None
        return None


def event_dat_file_id(zone):
    return zone + (EVENT_DAT_LO_OFFSET if zone < ZONE_DAT_THRESHOLD else EVENT_DAT_HI_OFFSET)


def label(entity):
    return f'{entity:#x}' if isinstance(entity, int) else entity


def scan_zone(zone, blocks, widths):
    """Per-event records and the zone's coverage counts."""
    events = []
    counts = {'entries': 0, 'placeholder_entries': 0, 'clean': 0, 'incomplete': 0}
    reasons = {}
    for block_index, (actor, entries, refs, data) in enumerate(blocks):
        for ordinal, event_id, entry in entries:
            counts['entries'] += 1
            counts['placeholder_entries'] += event_id == EVENT_ID_PLACEHOLDER
            writes, stc, problems = walk(data, entry, widths, refs, actor)
            hard = problems - {'guessed-call-table'}
            counts['incomplete' if hard else 'clean'] += 1
            for reason in hard:
                reasons[reason] = reasons.get(reason, 0) + 1
            if not writes:
                continue
            events.append({
                'zone': zone, 'block': block_index, 'actor': actor, 'index': actor & 0xFFF,
                'ordinal': ordinal, 'event': event_id, 'entry': entry,
                'writes': [{'pc': pc, 'flag': f, 'entity': label(e), 'value': v}
                           for pc, (f, e, v) in sorted(writes.items())],
                'set_then_clear': [{'pc': pc, 'flag': f, 'entity': label(e), 'set_pc': set_pc}
                                   for pc, f, e, set_pc in sorted(stc, key=lambda t: (t[0], t[3]))],
                'problems': sorted(problems),
            })
    return events, counts, reasons


def cross_event_pairs(events):
    """0x94 entities one event of a zone sets and a different event clears."""
    sets, clears = {}, {}
    for ev in events:
        for w in ev['writes']:
            if w['flag'] != '0x94':
                continue
            key = (ev['zone'], w['entity'])
            (sets if w['value'] else clears).setdefault(key, []).append(
                {'event': ev['event'], 'block': ev['block'], 'index': ev['index'], 'pc': w['pc']})
    pairs = []
    for key in sorted(set(sets) & set(clears), key=str):
        if not any(s['event'] != c['event'] for s in sets[key] for c in clears[key]):
            continue
        pairs.append({'zone': key[0], 'entity': key[1], 'sets': sets[key], 'clears': clears[key]})
    return pairs


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', required=True, help='install root holding VTABLE.DAT')
    ap.add_argument('--widths', help='saved event-op-widths JSON instead of running the example')
    ap.add_argument('--output', help='write the full JSON here')
    ap.add_argument('zones', nargs='*', type=int)
    args = ap.parse_args(argv)
    widths = load_widths(args.widths)
    install = Install(args.game)
    zones = args.zones or range(EVENT_DAT_ZONE_ID_MAX + 1)
    events, reasons = [], {}
    totals = {'zones': 0, 'entries': 0, 'placeholder_entries': 0, 'clean': 0, 'incomplete': 0}
    for zone in zones:
        path = install.resolve(event_dat_file_id(zone))
        if path is None:
            continue
        zone_events, counts, zone_reasons = scan_zone(zone, parse_event_dat(path.read_bytes()), widths)
        events += zone_events
        for k, v in zone_reasons.items():
            reasons[k] = reasons.get(k, 0) + v
        totals['zones'] += 1
        for k, v in counts.items():
            totals[k] += v
    result = {
        'coverage': totals,
        'incomplete_reasons': reasons,
        'in_event_set_then_clear': [e for e in events if e['set_then_clear']],
        'cross_event_0x94': cross_event_pairs(events),
        'events': events,
    }
    if args.output:
        os.makedirs(os.path.dirname(os.path.abspath(args.output)), exist_ok=True)
        Path(args.output).write_text(json.dumps(result, indent=1) + '\n')
    print(json.dumps({'coverage': totals, 'incomplete_reasons': reasons,
                      'in_event_set_then_clear': len(result['in_event_set_then_clear']),
                      'cross_event_0x94': len(result['cross_event_0x94'])}))
    for ev in result['in_event_set_then_clear']:
        for c in ev['set_then_clear']:
            print(f"set-then-clear zone {ev['zone']} event {ev['event']} index {ev['index']} "
                  f"{c['flag']} entity {c['entity']} set at {c['set_pc']:#x} clear at {c['pc']:#x}")
    for pair in result['cross_event_0x94']:
        print(f"cross-event 0x94 zone {pair['zone']} entity {pair['entity']} "
              f"set by {[s['event'] for s in pair['sets']]} cleared by {[c['event'] for c in pair['clears']]}")
    return 0


if __name__ == '__main__':
    sys.exit(main())
