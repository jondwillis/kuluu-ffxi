#!/usr/bin/env python3
"""Validate docs/parity-scorecard.json and print parity and Bead coverage per family.

usage: parity_scorecard.py [--check-beads] [register.json]

A row's status is the observation. Its reason_class is the decision about a difference.
A `different` row that is `intentional` is settled: it counts with matched rows, not as debt.
With --check-beads, open rows whose owning Bead is closed print as the re-trial queue.
"""
import collections
import json
import subprocess
import sys

STATUSES = {'matched', 'different', 'missing', 'unverified', 'excluded'}
REASON_CLASSES = {'needs-fix', 'intentional', 'undecided'}
INTENTS = {'remaster-presentation', 'port-addition', 'reference-defect'}


def settled(row):
    """Report whether the row needs no further work: matched, or different by decision."""
    return row.get('status') == 'matched' or (
        row.get('status') in ('different', 'missing') and row.get('reason_class') == 'intentional')


def validate(doc):
    errors = []
    identities = doc.get('identities', {})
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
        intentional = row.get('reason_class') == 'intentional'
        if status in ('different', 'missing', 'unverified') and not row.get('bead') and not intentional:
            errors.append(f'{where}: {status} without an owning Bead')
        if status in ('different', 'missing'):
            if row.get('reason_class') not in REASON_CLASSES:
                errors.append(f"{where}: {status} needs a reason class, found {row.get('reason_class')!r}")
            if not row.get('reason'):
                errors.append(f'{where}: {status} without a reason')
        if intentional and row.get('intent') not in INTENTS:
            errors.append(f"{where}: intentional needs an intent, found {row.get('intent')!r}")
        if 'intent' in row and not intentional:
            errors.append(f'{where}: intent on a row that is not intentional')
        if status == 'excluded' and not row.get('reason'):
            errors.append(f'{where}: excluded without a reason')
        if 'identity' in row and row['identity'] not in identities:
            errors.append(f"{where}: unknown evidence identity {row['identity']!r}")
    return errors


def identity_mix(doc):
    """Count rows per evidence identity; rows without one count as unrecorded."""
    return collections.Counter(row.get('identity', 'unrecorded') for row in doc['rows'])


def bead_states():
    """Return the status of every Bead by id."""
    result = subprocess.run(['bd', 'list', '--all', '--json', '--limit', '0'], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f'bd list failed: {result.stderr.strip()}')
    return {bead['id']: bead['status'] for bead in json.loads(result.stdout)}


def retrial_queue(rows, states):
    """Split unsettled rows by owner: rows whose Bead is closed, and rows whose Bead is unknown.

    A closed owner means the implementation landed and the row waits for a paired re-trial.
    """
    queue, unknown = [], []
    for row in rows:
        if settled(row) or row.get('status') == 'excluded' or not row.get('bead'):
            continue
        state = states.get(row['bead'])
        if state is None:
            unknown.append(row)
        elif state == 'closed':
            queue.append(row)
    return queue, unknown


def summarize(doc):
    table = collections.defaultdict(collections.Counter)
    for row in doc['rows']:
        intentional = row['status'] in ('different', 'missing') and row.get('reason_class') == 'intentional'
        table[row['family']]['intentional' if intentional else row['status']] += 1
        if row.get('reason_class') == 'undecided':
            table[row['family']]['undecided'] += 1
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
    queue = []
    if check_beads:
        queue, unknown = retrial_queue(doc['rows'], bead_states())
        for row in unknown:
            errors.append(f"{row['scenario']!r}: owning Bead {row['bead']} is unknown")
    for family, counts in summarize(doc):
        scope = sum(v for k, v in counts.items() if k not in ('excluded', 'undecided'))
        done = counts['matched'] + counts['intentional']
        ratio = done / scope if scope else 0.0
        print(f"{family:16} settled {done:4} / {scope:4} = {ratio:.2f}   "
              f"matched {counts['matched']:3} intentional {counts['intentional']:3} different {counts['different']:3} "
              f"missing {counts['missing']:3} unverified {counts['unverified']:3} undecided {counts['undecided']:3}")
    if check_beads:
        print(f're-trial queue: {len(queue)} rows whose owning Bead is closed')
        by_family = collections.Counter(row['family'] for row in queue)
        for family, count in by_family.most_common():
            print(f'  {family:16} {count}')
    mix = identity_mix(doc)
    print('evidence identity ' + '  '.join(f'{name} {count}' for name, count in sorted(mix.items())))
    for error in errors:
        print('ERROR', error)
    return 1 if errors else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
