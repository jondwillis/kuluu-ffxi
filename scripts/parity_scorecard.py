#!/usr/bin/env python3
"""Validate docs/parity-scorecard.json and print parity and Bead coverage per family.

usage: parity_scorecard.py [--check-beads] [register.json]
"""
import collections
import json
import subprocess
import sys

STATUSES = {'matched', 'different', 'missing', 'unverified', 'excluded'}


def validate(doc):
    errors = []
    for index, row in enumerate(doc.get('rows', [])):
        where = f"row {index} ({row.get('scenario')!r})"
        for key in ('family', 'scenario', 'status', 'evidence'):
            if not row.get(key):
                errors.append(f'{where}: missing {key}')
        status = row.get('status')
        if status not in STATUSES:
            errors.append(f'{where}: unknown status {status!r}')
        if status == 'matched' and row.get('evidence') in (None, '', 'none'):
            errors.append(f'{where}: matched without evidence')
        if status in ('different', 'missing', 'unverified') and not row.get('bead'):
            errors.append(f'{where}: {status} without an owning Bead')
        if status == 'excluded' and not row.get('reason'):
            errors.append(f'{where}: excluded without a reason')
    return errors


def closed_beads(ids):
    closed = set()
    for bead in sorted(ids):
        result = subprocess.run(['bd', 'show', bead, '--json'], capture_output=True, text=True)
        try:
            data = json.loads(result.stdout)
        except ValueError:
            data = None
        item = data[0] if isinstance(data, list) and data else None
        if result.returncode or item is None or item.get('status') == 'closed':
            closed.add(bead)
    return closed


def summarize(doc):
    table = collections.defaultdict(collections.Counter)
    for row in doc['rows']:
        table[row['family']][row['status']] += 1
    total = collections.Counter()
    lines = []
    for family in sorted(table):
        counts = table[family]
        total.update(counts)
        lines.append((family, counts))
    lines.append(('TOTAL', total))
    return lines


def main(argv):
    check_beads = '--check-beads' in argv
    paths = [a for a in argv if not a.startswith('--')]
    path = paths[0] if paths else 'docs/parity-scorecard.json'
    doc = json.load(open(path))
    errors = validate(doc)
    if check_beads:
        open_rows = [r for r in doc['rows'] if r.get('status') in ('different', 'missing', 'unverified')]
        closed = closed_beads({r['bead'] for r in open_rows if r.get('bead')})
        for row in open_rows:
            if row.get('bead') in closed:
                errors.append(f"{row['scenario']!r}: owning Bead {row['bead']} is closed or unknown")
    for family, counts in summarize(doc):
        scope = sum(v for k, v in counts.items() if k != 'excluded')
        matched = counts['matched']
        ratio = matched / scope if scope else 0.0
        print(f"{family:16} matched {matched:4} / {scope:4} = {ratio:.2f}   "
              f"different {counts['different']:3} missing {counts['missing']:3} unverified {counts['unverified']:3}")
    for error in errors:
        print('ERROR', error)
    return 1 if errors else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
