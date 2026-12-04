#!/usr/bin/env python3
"""Write a self-contained HTML dashboard of the parity scorecard, census gaps, and Beads.

usage: parity_dashboard.py [--out artifacts/parity-dashboard/index.html] [--open]

Reads docs/parity-scorecard/, docs/feature-census-gaps/, `bd list --all --json`, and `bd blocked --json`.
The output embeds its data and needs no server.
"""
from collections import Counter
import argparse
import datetime
import json
import pathlib
import subprocess
import sys
import webbrowser

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import census_gaps_store  # noqa: E402
import parity_scorecard  # noqa: E402
import scorecard_store  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
TEMPLATE = pathlib.Path(__file__).with_name('parity_dashboard.html')
BEAD_FIELDS = ('id', 'title', 'status', 'issue_type', 'priority', 'parent', 'created_at', 'closed_at', 'labels')


def bd_json(*args):
    result = subprocess.run(['bd', *args, '--json'], capture_output=True, text=True, cwd=ROOT)
    if result.returncode:
        sys.exit(f"bd {' '.join(args)} failed: {result.stderr.strip()}")
    return json.loads(result.stdout)


def bead_state(bead, blocked):
    """Return the `bd stats` bucket of a Bead: an open Bead is `blocked` or `ready`."""
    if bead['status'] == 'open':
        return 'blocked' if bead['id'] in blocked else 'ready'
    return bead['status']


def load_beads():
    blocked = {bead['id'] for bead in bd_json('blocked')}
    return [{**{key: bead.get(key) for key in BEAD_FIELDS}, 'state': bead_state(bead, blocked)}
            for bead in bd_json('list', '--all', '--limit', '0')]


def display_status(row):
    """Return the row status, with a settled intentional difference shown as `intentional`."""
    return 'intentional' if parity_scorecard.settled(row) and row['status'] != 'matched' else row['status']


def scorecard_history(current, current_gaps):
    gap_paths = [census_gaps_store.SHARD_DIR, census_gaps_store.LEGACY_FILE]
    path = scorecard_store.SHARD_DIR
    log = subprocess.check_output(
        ['git', 'log', '--first-parent', '--reverse', '--format=%cs %H', '--', path, scorecard_store.LEGACY_FILE, *gap_paths],
        cwd=ROOT, text=True)
    days = {}
    for line in log.splitlines():
        day, commit = line.split()
        days[day] = commit
    history = []
    previous = {}
    for label, revision in [*days.items(), ('Working tree', None)]:
        rows = current if revision is None else scorecard_store.load_at(revision, ROOT)['rows']
        gaps = current_gaps
        if revision:
            old = census_gaps_store.load_at(revision, ROOT)
            gaps = old['gaps'] if old else None
        open_gaps = None if gaps is None else len(parity_scorecard.open_gaps(gaps))
        states = {(row['family'], row['scenario']): row['status'] for row in rows}
        changes = Counter((previous.get(key, 'added'), states.get(key, 'removed'))
                          for key in previous.keys() | states.keys()
                          if previous.get(key) != states.get(key))
        history.append(dict(label=label, open_gaps=open_gaps, counts=Counter(map(display_status, rows)),
                            changes=sorted((a, b, n) for (a, b), n in changes.items()) if history else []))
        previous = states
    return history


def build(out):
    scorecard = scorecard_store.load(root=ROOT)
    try:
        gaps = census_gaps_store.load_gaps(root=ROOT)
        have_gaps = True
    except FileNotFoundError:
        gaps, have_gaps = [], False
    commit = subprocess.run(
        ['git', 'rev-parse', '--short', 'HEAD'], capture_output=True, text=True, cwd=ROOT).stdout.strip()
    unresolved = {id(gap) for gap in parity_scorecard.open_gaps(gaps)}
    data = {
        'generated': datetime.datetime.now().astimezone().isoformat(timespec='minutes'),
        'commit': commit,
        'rows': scorecard['rows'],
        'history': scorecard_history(scorecard['rows'], gaps if have_gaps else None),
        'gaps': [{**gap, 'disposition': parity_scorecard.gap_disposition(gap), 'open': id(gap) in unresolved}
                 for gap in gaps],
        'open_gaps': len(unresolved),
        'beads': load_beads(),
    }
    # "</" inside the JSON would end the script element early.
    payload = json.dumps(data, separators=(',', ':')).replace('</', '<\\/')
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(TEMPLATE.read_text().replace('/*DATA*/null', payload))
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--out', type=pathlib.Path, default=ROOT / 'artifacts/parity-dashboard/index.html')
    parser.add_argument('--open', action='store_true', help='open the result in the default browser')
    args = parser.parse_args()
    data = build(args.out)
    print(f"{args.out}: {len(data['rows'])} rows, {len(data['gaps'])} gaps, {len(data['beads'])} Beads")
    if args.open:
        webbrowser.open(args.out.resolve().as_uri())


if __name__ == '__main__':
    main()
