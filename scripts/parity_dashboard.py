#!/usr/bin/env python3
"""Write a self-contained HTML dashboard of the parity scorecard, census gaps, and Beads.

usage: parity_dashboard.py [--out artifacts/parity-dashboard/index.html] [--open]

Reads docs/parity-scorecard.json, docs/feature-census-gaps.json, and `bd list --all --json`.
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
import parity_scorecard  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
TEMPLATE = pathlib.Path(__file__).with_name('parity_dashboard.html')
BEAD_FIELDS = ('id', 'title', 'status', 'issue_type', 'priority', 'parent', 'created_at', 'closed_at', 'labels')


def load_beads():
    result = subprocess.run(
        ['bd', 'list', '--all', '--json', '--limit', '0'], capture_output=True, text=True, cwd=ROOT)
    if result.returncode:
        sys.exit(f'bd list failed: {result.stderr.strip()}')
    return [{key: bead.get(key) for key in BEAD_FIELDS} for bead in json.loads(result.stdout)]


def scorecard_history(current, current_gaps):
    gap_path = "docs/feature-census-gaps.json"
    path = 'docs/parity-scorecard.json'
    log = subprocess.check_output(
        ['git', 'log', '--first-parent', '--reverse', '--format=%cs %H', '--', path, gap_path],
        cwd=ROOT, text=True)
    days = {}
    for line in log.splitlines():
        day, commit = line.split()
        days[day] = commit
    history = []
    previous = {}
    for label, revision in [*days.items(), ('Working tree', None)]:
        rows = current if revision is None else json.loads(subprocess.check_output(
            ['git', 'show', f'{revision}:{path}'], cwd=ROOT))['rows']
        gaps = current_gaps
        if revision:
            exists = subprocess.check_output(['git', 'ls-tree', '--name-only', revision, gap_path], cwd=ROOT)
            gaps = json.loads(subprocess.check_output(
                ['git', 'show', f'{revision}:{gap_path}'], cwd=ROOT))['gaps'] if exists else None
        open_gaps = None if gaps is None else len(parity_scorecard.open_gaps(gaps))
        states = {(row['family'], row['scenario']): row['status'] for row in rows}
        changes = Counter((previous.get(key, 'added'), states.get(key, 'removed'))
                          for key in previous.keys() | states.keys()
                          if previous.get(key) != states.get(key))
        history.append(dict(label=label, open_gaps=open_gaps, counts=Counter(row['status'] for row in rows),
                            changes=sorted((a, b, n) for (a, b), n in changes.items()) if history else []))
        previous = states
    return history


def build(out):
    scorecard = json.loads((ROOT / 'docs/parity-scorecard.json').read_text())
    gaps_path = ROOT / 'docs/feature-census-gaps.json'
    gaps = json.loads(gaps_path.read_text())['gaps'] if gaps_path.exists() else []
    commit = subprocess.run(
        ['git', 'rev-parse', '--short', 'HEAD'], capture_output=True, text=True, cwd=ROOT).stdout.strip()
    data = {
        'generated': datetime.datetime.now().astimezone().isoformat(timespec='minutes'),
        'commit': commit,
        'method': scorecard.get('method', ''),
        'limits': scorecard.get('limits', []),
        'identities': scorecard.get('identities', {}),
        'rows': scorecard['rows'],
        'history': scorecard_history(scorecard['rows'], gaps if gaps_path.exists() else None),
        'gaps': gaps,
        'open_gaps': len(parity_scorecard.open_gaps(gaps)),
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
