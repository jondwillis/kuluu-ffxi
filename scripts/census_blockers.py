#!/usr/bin/env python3
"""Rewrite `needs` on open census gaps from the committed table docs/feature-census-blockers-map.json.

usage: census_blockers.py [--dry-run] [--map FILE]

Each entry names a gap by `family: scenario` and gives:
  from_needs  the value `needs` held when the entry was written (a lock bundle or the gap's own owner)
  needs       the real blocker: a Bead id, `unknown-blocker:<bundle>`, or null when nothing blocks the gap
  bundle      the lock bundle that serves the gap's fixture; it never blocks
  reason      one sentence, stored as `blocker_note`
An entry applies only to an open gap whose `needs` still equals `from_needs`.
A gap that a survey session has changed since, scored or removed is skipped and reported.
Re-running is safe: a gap already at the target is left alone.
"""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import census_gaps_store  # noqa: E402
import parity_scorecard  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
MAP_FILE = ROOT / 'docs/feature-census-blockers-map.json'


def plan(entries, gaps):
    """Return (changes, skipped): changes are (key, assignments); skipped are (key, why)."""
    open_by_key = {census_gaps_store.key_of(g): g for g in parity_scorecard.open_gaps(gaps)}
    changes, skipped = [], []
    for entry in entries:
        key = entry['gap']
        gap = open_by_key.get(key)
        if gap is None:
            skipped.append((key, 'not an open gap now'))
            continue
        want = {'needs': entry.get('needs'), 'bundle': entry.get('bundle'), 'blocker_note': entry.get('reason')}
        if all(gap.get(field) == value for field, value in want.items()):
            continue
        if gap.get('needs') not in (entry.get('from_needs'), entry.get('needs')):
            skipped.append((key, f"needs is now {gap.get('needs')!r}, table expects {entry.get('from_needs')!r}"))
            continue
        changes.append((key, want))
    return changes, skipped


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--dry-run', action='store_true')
    parser.add_argument('--map', default=str(MAP_FILE))
    args = parser.parse_args(argv)
    entries = json.loads(Path(args.map).read_text(encoding='utf-8'))['entries']
    changes, skipped = plan(entries, census_gaps_store.load_gaps(root=ROOT))
    for key, why in skipped:
        print(f'skip {key}: {why}')
    for key, want in changes:
        print(f"{'would set' if args.dry_run else 'set'} {key}: needs={want['needs']!r} bundle={want['bundle']!r}")
        if not args.dry_run:
            census_gaps_store.set_fields(key, want, root=ROOT)
    print(f'{len(changes)} changed, {len(skipped)} skipped, {len(entries) - len(changes) - len(skipped)} already current')
    return 0


if __name__ == '__main__':
    sys.exit(main())
