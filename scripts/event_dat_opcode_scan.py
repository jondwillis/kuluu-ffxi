#!/usr/bin/env python3
"""Find the events whose walk reaches one event VM opcode as an instruction.

A byte search of an event DAT also matches operands, so it names false witnesses.
This follows every branch from every event entry, with the successor rules of
`event_dat_flag_scan.py`, over the zone and overlay event files.

    python3 scripts/event_dat_opcode_scan.py --game build/game-installs/30261102_0 \\
        --widths build/<actor>/widths.json --opcode 0xB2 [--sub 1]

`--all` replaces `--opcode` and counts the events of every opcode in one pass,
split by the byte after the opcode where that byte selects the width.

`--widths` takes the JSON that `ffxi-event/examples/event-op-widths.rs` prints.
`truncated_walks` counts entries that hit the state limit or a byte with no width;
an opcode behind such a point is not seen.
"""
import argparse
import json
import sys

import event_dat_flag_scan as flags

# ffxi-dat/src/event_locate.rs: overlay ZoneSubNo 1000..=1299, and the shared band.
OVERLAY_FILE_IDS = {sub + 1000 + 65611: f'overlay {sub}' for sub in range(1000, 1300)}
SHARED_FILE_IDS = {zone + 56881: f'shared {zone}' for zone in range(1000, 2000)}
STATE_LIMIT = 60_000


def walk(data, entry, widths, references):
    """(reached offsets, whether the walk was cut short)."""
    seen, stack, truncated = set(), [(entry, ())], False
    while stack:
        pc, calls = stack.pop()
        if pc is None or pc >= len(data) or (pc, calls) in seen:
            continue
        if len(seen) >= STATE_LIMIT:
            return {p for p, _ in seen}, True
        seen.add((pc, calls))
        kind, targets, _ = flags.successors(data, pc, widths, references)
        if kind == 'bad':
            truncated = True
        elif kind == 'stop':
            if data[pc] == flags.OP_RETURN and calls:
                stack.append((calls[-1], calls[:-1]))
        elif kind == 'call':
            *callees, ret = targets
            if len(calls) < flags.CALL_DEPTH:
                stack.extend((callee, calls + (ret,)) for callee in callees)
        else:
            stack.extend((target, calls) for target in targets)
    return {p for p, _ in seen}, truncated


def scan(blocks, widths, opcode, sub):
    """(hits, entry count, truncated count) of one event file."""
    hits, entries, truncated = {}, 0, 0
    for block, (actor, events, references, data) in enumerate(blocks):
        for _, event_id, entry in events:
            entries += 1
            reached, cut = walk(data, entry, widths, references)
            truncated += cut
            for pc in reached:
                if data[pc] == opcode and (sub is None or data[pc + 1:pc + 2] == bytes([sub])):
                    hits.setdefault((block, actor, pc), []).append(event_id)
    return hits, entries, truncated


def scan_all(blocks, widths):
    """(events by (opcode, sub), entry count, truncated count) of one event file.

    An event is a (block, event id) pair. `sub` is None for an opcode of fixed width.
    """
    events, entries, truncated = {}, 0, 0
    for block, (_, block_events, references, data) in enumerate(blocks):
        for _, event_id, entry in block_events:
            entries += 1
            reached, cut = walk(data, entry, widths, references)
            truncated += cut
            for pc in reached:
                op = data[pc]
                sub = data[pc + 1] if op in widths.sub and pc + 1 < len(data) else None
                events.setdefault((op, sub), set()).add((block, event_id))
    return events, entries, truncated


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', required=True, help='install root holding VTABLE.DAT')
    ap.add_argument('--widths', required=True, help='saved event-op-widths JSON')
    which = ap.add_mutually_exclusive_group(required=True)
    which.add_argument('--opcode', type=lambda s: int(s, 0))
    which.add_argument('--all', action='store_true', help='count the events of every opcode')
    ap.add_argument('--sub', type=lambda s: int(s, 0), help='byte after the opcode')
    args = ap.parse_args(argv)
    widths = flags.load_widths(args.widths)
    install = flags.Install(args.game)
    files = {flags.event_dat_file_id(z): f'zone {z}' for z in range(flags.EVENT_DAT_ZONE_ID_MAX + 1)}
    files.update(OVERLAY_FILE_IDS)
    files.update(SHARED_FILE_IDS)
    totals = {'files': 0, 'not_event_files': 0, 'entries': 0, 'truncated_walks': 0}
    found, counts = [], {}
    for file_id, name in sorted(files.items()):
        path = install.resolve(file_id)
        if path is None:
            continue
        try:
            blocks = flags.parse_event_dat(path.read_bytes())
        except (flags.struct.error, ValueError, IndexError):
            totals['not_event_files'] += 1
            continue
        if args.all:
            events, entries, truncated = scan_all(blocks, widths)
            for key, where in events.items():
                count = counts.setdefault(key, {'events': 0, 'files': 0, 'first': []})
                count['events'] += len(where)
                count['files'] += 1
                if len(count['first']) < 6:
                    block, event_id = min(where)
                    count['first'].append({'file': name, 'actor': blocks[block][0], 'event': event_id})
            hits = {}
        else:
            hits, entries, truncated = scan(blocks, widths, args.opcode, args.sub)
        totals['files'] += 1
        totals['entries'] += entries
        totals['truncated_walks'] += truncated
        found += [{'file': name, 'block': b, 'actor': a, 'pc': pc, 'events': sorted(set(ev))[:12]}
                  for (b, a, pc), ev in sorted(hits.items())]
    if args.all:
        table = [{'opcode': f'{op:#04x}', 'sub': sub, **count}
                 for (op, sub), count in sorted(counts.items(), key=lambda kv: (kv[0][0], kv[0][1] or 0))]
        print(json.dumps({'coverage': totals, 'opcodes': table}, indent=1))
        return 0
    print(json.dumps({'opcode': args.opcode, 'sub': args.sub, 'coverage': totals, 'hits': found}, indent=1))
    return 0


if __name__ == '__main__':
    sys.exit(main())
