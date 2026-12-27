#!/usr/bin/env python3
"""Find events where a second request can preempt a walk of the same actor.

A walk is MOVE2 (0x5A case 0) by default; `--walk 0x1f` scans MOVE instead.
Each event starts one root task at priority 16 in every block that lists the event id.
Opcodes 0x27, 0x28 and 0x29 add tasks to an actor; the lowest priority value runs.
So a request preempts a walk when its priority value is lower than the walk task's.

`sequential`: one task requests the walk, does not wait for it on some path, then sends
the more urgent request. Waits that clear a walk: 0x29 on its tag, 0x29 at an equal or
higher priority value on that actor, and 0x2A at or above the walk's priority value.
`concurrent`: the more urgent request comes from another task of the same event.
Neither class proves timing: the walk can end first. Bytecode is read as evidence only.

    python3 scripts/event_dat_preempt_scan.py --game build/game-installs/30261102_0 \
        --widths build/<actor>/widths.json --output build/<actor>/preempt.json [zone ...]
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import struct

from event_dat_flag_scan import (CALL_DEPTH, EVENT_DAT_ZONE_ID_MAX, EVENT_ENTITY,
                                 EVENT_ID_PLACEHOLDER, OP_RETURN, PLAYER_ACTORS, STATE_LIMIT,
                                 Install, event_dat_file_id, load_widths, parse_event_dat,
                                 successors, u32)

ROOT_PRIORITY = 16
EVENT_ID_FALLBACK = 65534
ZONE_PLAYER_ACTOR = 0x7FFFFFF0
MEMBER_SELECTORS = range(0x7FFFFFC0, 0x7FFFFFF8)
REQUEST_OPS = (0x27, 0x28, 0x29)
OP_REQUEST_AND_WAIT, OP_WAIT_PRIORITY = 0x29, 0x2A
# Shared-table and overlay bands of the file table (ffxi-dat/src/event_locate.rs).
EXTRA_BANDS = ((1000, 1999, 56_881), (2000, 2299, 65_611))


class Zone:
    def __init__(self, zone, blocks, widths, walk_op):
        self.zone, self.blocks, self.widths, self.walk_op = zone, blocks, widths, walk_op
        self.by_actor = {}
        for index, block in enumerate(blocks):
            self.by_actor.setdefault(block[0], index)
        self.bodies, self.flows, self.problems = {}, {}, Counter()

    def actor_of(self, operand, owner):
        if operand == EVENT_ENTITY:
            return owner
        if operand in PLAYER_ACTORS:
            return ZONE_PLAYER_ACTOR
        return None if operand in MEMBER_SELECTORS else operand

    def request(self, data, pc, owner):
        operand = u32(data, pc + 2)
        if operand is None or pc + 6 >= len(data):
            return None
        return self.actor_of(operand, owner), data[pc + 1], data[pc + 6]

    def task(self, actor, tag):
        """(block, entry) a request runs, or None when the target has no such tag."""
        index = self.by_actor.get(actor)
        if index is None or tag >= len(self.blocks[index][1]):
            return None
        return index, self.blocks[index][1][tag][2]

    def explore(self, key, state, step):
        """Visit every (pc, call stack, state) of a task; `step` returns the next state."""
        actor, _, refs, data = self.blocks[key[0]]
        seen, stack = set(), [(key[1], (), state)]
        while stack:
            node = stack.pop()
            pc, calls, held = node
            if pc is None or pc >= len(data):
                self.problems['pc outside the event data'] += 1
                continue
            if node in seen:
                continue
            seen.add(node)
            if len(seen) > STATE_LIMIT:
                self.problems['state limit'] += 1
                break
            held = step(data, pc, actor, held)
            kind, targets, note = successors(data, pc, self.widths, refs)
            if note and note != 'guessed-call-table':
                self.problems[note] += 1
            if kind == 'stop' and data[pc] == OP_RETURN and calls:
                stack.append((calls[-1], calls[:-1], held))
            elif kind == 'call' and len(calls) < CALL_DEPTH:
                stack += [(c, calls + (targets[-1],), held) for c in targets[:-1]]
            elif kind == 'next':
                stack += [(t, calls, held) for t in targets]

    def body(self, key):
        """The walk pcs and the requests a task can reach."""
        if key not in self.bodies:
            walks, requests = set(), set()

            def step(data, pc, actor, held):
                if data[pc] == self.walk_op and data[pc + 1:pc + 2] == b'\0':
                    walks.add(pc)
                if data[pc] in REQUEST_OPS:
                    found = self.request(data, pc, actor)
                    if found:
                        requests.add((pc,) + found)
                return held

            self.explore(key, None, step)
            self.bodies[key] = walks, requests
        return self.bodies[key]

    def flow(self, key):
        """Pairs (walk request, more urgent request) in one task with no wait between."""
        if key not in self.flows:
            hits = set()

            def step(data, pc, actor, held):
                op = data[pc]
                if op == OP_WAIT_PRIORITY:
                    target = self.actor_of(u32(data, pc + 2), actor)
                    return frozenset(h for h in held if h[1] != target or h[2] > data[pc + 1])
                if op not in REQUEST_OPS:
                    return held
                found = self.request(data, pc, actor)
                if not found or found[0] is None:
                    return held
                target, priority, tag = found
                for h in held:
                    if h[1] == target and priority < h[2] and tag != h[3]:
                        hits.add((h, (pc,) + found))
                task = self.task(target, tag)
                if op == OP_REQUEST_AND_WAIT:
                    return frozenset(h for h in held if h[1] != target
                                     or (h[3] != tag and h[2] > priority))
                if task and self.body(task)[0]:
                    return held | {(pc,) + found}
                return held

            self.explore(key, frozenset(), step)
            self.flows[key] = hits
        return self.flows[key]

    def events(self):
        return sorted({event for _, entries, _, _ in self.blocks for _, event, _ in entries
                       if event not in (EVENT_ID_PLACEHOLDER, EVENT_ID_FALLBACK)})

    def event_tasks(self, event):
        """Tasks of one event: {(actor, tag): {(block, entry, priority)}} with their issuers."""
        tasks, todo = {}, []
        for index, (actor, entries, _, _) in enumerate(self.blocks):
            root = next((e for e in entries if e[1] == event), None)
            if root:
                todo.append((actor, root[0], (index, root[2]), ROOT_PRIORITY, None))
        while todo:
            actor, tag, key, priority, issuer = todo.pop()
            known = tasks.setdefault((actor, tag, priority), (key, set()))
            fresh = not known[1]
            known[1].add(issuer)
            if not fresh:
                continue
            for pc, target, level, wanted in self.body(key)[1]:
                task = self.task(target, wanted)
                if task:
                    todo.append((target, wanted, task, level, (actor, tag, pc)))
        return tasks

    def scan(self, event):
        tasks = self.event_tasks(event)
        walks = {t: v for t, v in tasks.items() if self.body(v[0])[0]}
        out = []
        sequential = set()
        for (actor, tag, _), (key, _) in tasks.items():
            for walk, urgent in self.flow(key):
                sequential.add((walk[1], walk[3], urgent[3]))
                out.append({'class': 'sequential', 'issuer': actor, 'issuer_tag': tag,
                            'walker': walk[1], 'walk_tag': walk[3], 'walk_priority': walk[2],
                            'urgent_tag': urgent[3], 'urgent_priority': urgent[2],
                            'request_pcs': [walk[0], urgent[0]]})
        for (actor, tag, priority), (_, walk_issuers) in walks.items():
            for (other, second, level), (_, issuers) in tasks.items():
                if other != actor or second == tag or level >= priority:
                    continue
                outside = {i for i in issuers if i and i[:2] not in {w[:2] for w in walk_issuers if w}}
                if outside and (actor, tag, second) not in sequential:
                    out.append({'class': 'concurrent', 'walker': actor, 'walk_tag': tag,
                                'walk_priority': priority, 'urgent_tag': second,
                                'urgent_priority': level, 'issuers': sorted(outside)})
        return len(walks), [{'zone': self.zone, 'event': event, **hit} for hit in out]


def zone_files(install, zones):
    for zone in zones or range(EVENT_DAT_ZONE_ID_MAX + 1):
        yield zone, install.resolve(event_dat_file_id(zone))
    if not zones:
        for low, high, offset in EXTRA_BANDS:
            for area in range(low, high + 1):
                yield area, install.resolve(area + offset)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', required=True, help='install root holding VTABLE.DAT')
    ap.add_argument('--widths', help='saved event-op-widths JSON instead of running the example')
    ap.add_argument('--walk', type=lambda v: int(v, 0), default=0x5A)
    ap.add_argument('--output', help='write the full JSON here')
    ap.add_argument('zones', nargs='*', type=int)
    args = ap.parse_args(argv)
    widths, install = load_widths(args.widths), Install(args.game)
    hits, files, problems, totals = [], [], Counter(), Counter()
    for zone, path in zone_files(install, args.zones):
        if path is None:
            continue
        try:
            blocks = parse_event_dat(path.read_bytes())
        except struct.error:  # The file is not an event DAT.
            problems['unparsed file'] += 1
            continue
        scan = Zone(zone, blocks, widths, args.walk)
        files.append([zone, str(path.relative_to(args.game))])
        for event in scan.events():
            walks, found = scan.scan(event)
            totals['events'] += 1
            totals['events_with_walk_task'] += bool(walks)
            totals['walk_tasks'] += walks
            hits += found
        problems += scan.problems
    summary = {'files': len(files), **totals, 'problems': dict(problems),
               **Counter(h['class'] for h in hits)}
    if args.output:
        Path(args.output).write_text(json.dumps({'summary': summary, 'files': files, 'hits': hits}, indent=1) + '\n')
    print(json.dumps(summary))
    for h in hits:
        print(json.dumps(h))


if __name__ == '__main__':
    main()
