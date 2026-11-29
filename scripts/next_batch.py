#!/usr/bin/env python3
"""Print the work a session should take next, from one snapshot of Beads and the scorecard.

usage: next_batch.py [--mode implement|survey] [--parent ID] [--batches N] [--limit N]

Implement mode lists two things:
  landed   open Beads that a recent commit cites. Finish their Kuluu check before new work.
  batches  ready Beads grouped by parent, so one session works one group on one build and fixture.
           Epics and `survey-request` Beads are left out.
Survey mode lists the ready `survey-request` Beads in the same groups.

Groups are ordered by best priority, then by unsettled scorecard rows, then by size.
The list is advisory. Claim each Bead with `bd update <id> --claim`; another session may win it.
"""

import argparse
import collections
import json
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import parity_scorecard as scorecard  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SURVEY_LABEL = 'survey-request'


def ready_beads():
    result = subprocess.run(['bd', 'ready', '--json', '--limit', '0'], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f'bd ready failed: {result.stderr.strip()}')
    return json.loads(result.stdout or '[]') or []


def parent_of(bead):
    """Return the parent in the Bead's dependencies, or the dotted prefix of its id."""
    for link in bead.get('dependencies') or []:
        if link.get('type') == 'parent-child' and link.get('issue_id') == bead['id']:
            return link['depends_on_id']
    head, dot, _ = bead['id'].rpartition('.')
    return head if dot else ''


def within(bead, scope):
    return not scope or bead['id'] == scope or bead['id'].startswith(scope + '.') or parent_of(bead) == scope


def candidates(ready, mode, actor, scope=''):
    """Keep the ready Beads this mode can take: no epics, none held by another actor, in scope."""
    kept = []
    for bead in ready:
        requested = SURVEY_LABEL in (bead.get('labels') or [])
        if bead.get('issue_type') == 'epic' or requested != (mode == 'survey'):
            continue
        if bead.get('assignee') and bead.get('assignee') != actor:
            continue
        if within(bead, scope):
            kept.append(bead)
    return kept


def batches(beads, unsettled):
    """Group Beads by parent and order the groups; Beads without a parent form one last group."""
    groups = collections.defaultdict(list)
    for bead in beads:
        groups[parent_of(bead)].append(bead)

    def group_key(item):
        parent, members = item
        return (not parent, min(b.get('priority', 4) for b in members),
                -sum(unsettled[b['id']] for b in members), -len(members), parent)

    def bead_key(bead):
        return bead.get('priority', 4), -unsettled[bead['id']], bead['id']

    return [(parent, sorted(members, key=bead_key)) for parent, members in sorted(groups.items(), key=group_key)]


def unsettled_rows(rows):
    return collections.Counter(
        row['bead'] for row in rows
        if row.get('bead') and not scorecard.settled(row) and row.get('status') != 'excluded')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('--mode', choices=['implement', 'survey'], default='implement')
    parser.add_argument('--parent', default='', help='Limit both lists to this Bead and its descendants.')
    parser.add_argument('--batches', type=int, default=3, help='Groups to print (default 3).')
    parser.add_argument('--limit', type=int, default=8, help='Beads to print per group (default 8).')
    args = parser.parse_args(argv)
    actor = os.environ.get('BEADS_ACTOR', '')

    rows = json.loads((ROOT / 'docs/parity-scorecard.json').read_text(encoding='utf-8'))['rows']
    unsettled = unsettled_rows(rows)

    if args.mode == 'implement':
        records = scorecard.bead_records()
        landed = [item for item in scorecard.landed_queue(scorecard.cited_beads(), records, rows)
                  if within(item, args.parent)]
        free = [item for item in landed if item['assignee'] in ('', actor)]
        print(f'Landed, awaiting a Kuluu check: {len(landed)} open Beads that a recent commit cites; '
              f'{len(landed) - len(free)} held by other sessions')
        for item in free[:args.limit]:
            print(f"  {item['id']:24} {item['commit']:9} rows {item['rows']:2}  {item['title'][:70]}")
        if len(free) > args.limit:
            print(f'  ... {len(free) - args.limit} more: python3 scripts/parity_scorecard.py --check-beads')

    kept = candidates(ready_beads(), args.mode, actor, args.parent)
    grouped = batches(kept, unsettled)
    print(f'Ready for {args.mode}: {len(kept)} Beads in {len(grouped)} groups')
    for parent, members in grouped[:args.batches]:
        total = sum(unsettled[b['id']] for b in members)
        print(f"Batch {parent or '(no parent)'}: {len(members)} ready, {total} unsettled rows")
        for bead in members[:args.limit]:
            print(f"  P{bead.get('priority', '?')} {bead['id']:24} rows {unsettled[bead['id']]:2}  {bead['title'][:70]}")
        if len(members) > args.limit:
            print(f'  ... {len(members) - args.limit} more: bd ready --parent {parent}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
