#!/usr/bin/env python3
"""Record and review workflow friction: waits, slow tools, blockers, and rules that cost time or tokens.

usage: friction.py add TEXT [--kind KIND] [--cost COST] [--bead ID]
       friction.py list [--all] [--days N]
       friction.py reviewed

`add` appends one note to build/flow/friction.jsonl in the main checkout. It needs no Beads server.
The actor comes from BEADS_ACTOR. Record the cause and its cost, then continue the work.
`list` prints the notes since the last review from this host and the peer hosts, grouped by kind.
`reviewed` marks this host's review time. The flow-review skill files repeated notes as Beads first.
flow_report.py raises a `friction` flag while this host has notes from the last 24 hours.
"""

import argparse
import collections
from datetime import datetime
import json
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import flow_report  # noqa: E402

LOG = 'friction.jsonl'
REVIEWED = 'friction-reviewed.json'
# `contamination`: another session changed shared server state under a trial, or this one did.
# `lazy-server`: a trial on a lazy local stack needed something only a full map server runs.
KINDS = ('wait', 'build', 'capacity', 'tool', 'rule', 'blocker', 'redo', 'contamination', 'lazy-server', 'other')


def notes(since=0.0):
    """Return the notes from this host and the peer hosts that are newer than since, oldest first."""
    found = []
    for directory in [flow_report.flow_dir(), *flow_report.peer_dirs()]:
        for raw in flow_report.read_lines(directory / LOG):
            try:
                note = json.loads(raw)
            except ValueError:
                continue
            if note.get('at', 0) > since:
                found.append(note)
    return sorted(found, key=lambda note: note.get('at', 0))


def last_review():
    return flow_report.read_json(flow_report.flow_dir() / REVIEWED, {}).get('at', 0.0)


def recent_count(now=None, host=None):
    """Count this host's notes from the last 24 hours, by kind."""
    now = now or time.time()
    host = host or flow_report.HOST
    kinds = collections.Counter()
    for raw in flow_report.read_lines(flow_report.flow_dir() / LOG):
        try:
            note = json.loads(raw)
        except ValueError:
            continue
        if note.get('host') == host and now - note.get('at', 0) < 86400:
            kinds[note.get('kind', 'other')] += 1
    return kinds


def show(found):
    if not found:
        return ['FRICTION 0 notes']
    lines = [f'FRICTION {len(found)} notes']
    groups = collections.defaultdict(list)
    for note in found:
        groups[note.get('kind', 'other')].append(note)
    for kind, group in sorted(groups.items(), key=lambda item: -len(item[1])):
        lines.append(f'{kind} ({len(group)})')
        for note in group:
            stamp = datetime.fromtimestamp(note.get('at', 0)).strftime('%m-%d %H:%M')
            extra = ', '.join(filter(None, [note.get('cost'), note.get('bead')]))
            lines.append(f"  {stamp} {str(note.get('host', '?')).split('.')[0]:10} {note.get('actor') or '-'}: "
                         f"{note.get('text', '')}" + (f' [{extra}]' if extra else ''))
    return lines


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    commands = parser.add_subparsers(dest='command', required=True)
    add = commands.add_parser('add', help='record one note')
    add.add_argument('text')
    add.add_argument('--kind', choices=KINDS, default='other')
    add.add_argument('--cost', help='measured or estimated cost, such as "17 min" or "3 retries"')
    add.add_argument('--bead', help='the Bead the work was for')
    listing = commands.add_parser('list', help='print notes since the last review')
    listing.add_argument('--all', action='store_true', help='ignore the last review')
    listing.add_argument('--days', type=float, help='only notes from the last N days')
    commands.add_parser('reviewed', help='mark this host reviewed now')
    args = parser.parse_args(argv)
    if args.command == 'add':
        flow_report.append_event(LOG, kind=args.kind, text=args.text.strip()[:500], cost=args.cost, bead=args.bead,
                                 actor=os.environ.get('BEADS_ACTOR'))
        return 0
    if args.command == 'reviewed':
        flow_report.write_json(flow_report.flow_dir() / REVIEWED, {'at': round(time.time(), 1)})
        return 0
    since = 0.0 if args.all else last_review()
    if args.days:
        since = max(since, time.time() - args.days * 86400)
    print('\n'.join(show(notes(since))))
    return 0


if __name__ == '__main__':
    sys.exit(main())
