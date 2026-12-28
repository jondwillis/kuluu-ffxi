#!/usr/bin/env python3
"""List the events in which an actor other than the player walks by opcode 0x1F.

Each hit is a zone, an event id, the walking actors, the constant goals of their
walks in event coordinates (x east, z north, y down, yalms), and the scene maps
that the event loads. Requested tasks are
followed, so a walk in another actor's block is found. Bytecode is read as evidence
only.

    python3 docs/runsheet-scripts/event_walk_scan_implement_d433_w289.py \
        --game build/game-installs/30261102_0 --widths build/<actor>/widths.json \
        --output build/<actor>/walks.json [zone ...]
"""
import argparse
import json
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))

from event_dat_flag_scan import REFERENCE_FLAG, REFERENCE_INDEX_MASK, Install, load_widths, parse_event_dat, u16
from event_dat_preempt_scan import ZONE_PLAYER_ACTOR, Zone, zone_files

OP_MOVE = 0x1F
# MAPLOAD and its keeping twin; the operand word names the scene map.
OP_MAPLOAD = (0x34, 0x35)


def operand(data, pos, refs):
    """A constant position operand in yalms, or None when it is read from a work slot."""
    word = u16(data, pos)
    if word is None or not word & REFERENCE_FLAG or word & REFERENCE_INDEX_MASK >= len(refs):
        return None
    value = refs[word & REFERENCE_INDEX_MASK] & 0xFFFFFFFF
    return struct.unpack('<i', struct.pack('<I', value))[0] / 1000


def scene_maps(scan, tasks):
    """The scene map selectors that any task of the event loads."""
    maps = set()

    def step(data, pc, actor, held):
        if data[pc] in OP_MAPLOAD:
            word = u16(data, pc + 1)
            if word is not None and word & REFERENCE_FLAG and word & REFERENCE_INDEX_MASK < len(refs):
                maps.add(refs[word & REFERENCE_INDEX_MASK] & 0xFFFF)
        return held

    for key, _ in tasks.values():
        refs = scan.blocks[key[0]][2]
        scan.explore(key, None, step)
    return sorted(maps)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', required=True)
    ap.add_argument('--widths', required=True)
    ap.add_argument('--output', required=True)
    ap.add_argument('zones', nargs='*', type=int)
    args = ap.parse_args()
    widths, install, out = load_widths(args.widths), Install(args.game), []
    for zone, path in zone_files(install, args.zones):
        if path is None:
            continue
        try:
            blocks = parse_event_dat(path.read_bytes())
        except (struct.error, ValueError, IndexError):
            continue
        scan = Zone(zone, blocks, widths, OP_MOVE)
        for event in scan.events():
            walkers, tasks = {}, scan.event_tasks(event)
            for (actor, _, _), (key, _) in tasks.items():
                walks = scan.body(key)[0]
                if not walks or actor == ZONE_PLAYER_ACTOR:
                    continue
                _, _, refs, data = scan.blocks[key[0]]
                goals = walkers.setdefault(actor, set())
                goals.update(tuple(operand(data, pc + at, refs) for at in (2, 4, 6)) for pc in walks)
            if walkers:
                out.append({'zone': zone, 'event': event, 'maps': scene_maps(scan, tasks),
                            'walkers': {actor: sorted(goals, key=str) for actor, goals in walkers.items()}})
    Path(args.output).write_text(json.dumps(out) + '\n')
    print(f'{len(out)} events with a 0x1F walk of another actor')


if __name__ == '__main__':
    main()
