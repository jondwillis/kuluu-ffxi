#!/usr/bin/env python3
"""Audit that every needs-fix parity row names a Bead that meets the handoff contract.

usage: handoff_audit.py [--json] [--scorecard PATH]

Read-only. Checks open Beads heuristically: design, acceptance criteria, an
evidence locator, and a parent or dependency. A closed Bead on an unsettled row
is a re-trial queue item, not a contract failure. Exit 1 when failures exist.
"""
import collections
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scorecard_store  # noqa: E402

SCORECARD_PATH = None  # the shard directory, loaded by scorecard_store
UNSETTLED = ('different', 'missing')
EVIDENCE = re.compile(r'\b(?:docs|artifacts|evidence)/[\w./-]+|[\w./-]+\.(?:json|png|jsonl|log)\b')
ACCEPTANCE = re.compile(r'^\W*acceptance\b|\bacceptance (?:criteria|checks?)\b', re.I | re.M)


def bead_map():
    """Return every Bead by id from one bd call."""
    result = subprocess.run(['bd', 'list', '--all', '--json', '--limit', '0'], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f'bd list failed: {result.stderr.strip()}')
    return {bead['id']: bead for bead in json.loads(result.stdout)}


def missing_fields(bead):
    """Return the handoff-contract fields an open Bead lacks."""
    text = '\n'.join(bead.get(key) or '' for key in ('description', 'notes', 'design', 'acceptance_criteria'))
    missing = []
    if not (bead.get('design') or '').strip():
        missing.append('design')
    if not ((bead.get('acceptance_criteria') or '').strip()
            or ACCEPTANCE.search((bead.get('description') or '') + '\n' + (bead.get('notes') or ''))):
        missing.append('acceptance')
    if not EVIDENCE.search(text):
        missing.append('evidence-locator')
    if not (bead.get('parent') or bead.get('dependencies')):
        missing.append('parent-or-dependency')
    return missing


def audit(rows, beads):
    """Return the audit report for scorecard rows against a Bead map."""
    needs = [row for row in rows if row.get('status') in UNSETTLED and row.get('reason_class') == 'needs-fix']
    reasons = collections.Counter()
    per_bead = {}
    retrial = collections.defaultdict(int)
    for row in needs:
        name = row.get('bead')
        bead = beads.get(name) if name else None
        if not name:
            reasons['no-bead'] += 1
            per_bead.setdefault('(none)', {'rows': 0, 'problems': ['no-bead']})['rows'] += 1
        elif bead is None:
            reasons['unknown-bead'] += 1
            per_bead.setdefault(name, {'rows': 0, 'problems': ['unknown-bead']})['rows'] += 1
        elif bead.get('status') == 'closed':
            retrial[name] += 1
        else:
            entry = per_bead.setdefault(name, {'rows': 0, 'problems': missing_fields(bead)})
            entry['rows'] += 1
            if entry['problems']:
                for problem in entry['problems']:
                    reasons[problem] += 1
    failing_beads = {name: info for name, info in per_bead.items() if info['problems']}
    failing_rows = sum(info['rows'] for info in failing_beads.values())
    checked = {row.get('bead') for row in needs if row.get('bead') in beads and beads[row['bead']].get('status') != 'closed'}
    return {
        'rows_checked': len(needs),
        'beads_checked': len(checked) + len(retrial),
        'open_beads_checked': len(checked),
        'rows_pass': len(needs) - failing_rows - sum(retrial.values()),
        'rows_fail': failing_rows,
        'fail_by_reason': dict(reasons),
        'closed_retrial_rows': sum(retrial.values()),
        'closed_retrial_beads': len(retrial),
        'failing_beads': dict(sorted(failing_beads.items(), key=lambda item: (-item[1]['rows'], item[0]))),
    }


def render(report):
    lines = ['SUMMARY',
             f"  needs-fix rows checked: {report['rows_checked']}",
             f"  beads checked: {report['beads_checked']} ({report['open_beads_checked']} open)",
             f"  rows pass: {report['rows_pass']}",
             f"  rows fail: {report['rows_fail']} in {len(report['failing_beads'])} beads"]
    for reason, count in sorted(report['fail_by_reason'].items()):
        lines.append(f'    {reason}: {count}')
    lines.append(f"  closed: re-trial: {report['closed_retrial_rows']} rows in {report['closed_retrial_beads']} beads")
    for name, info in report['failing_beads'].items():
        lines.append(f"FAIL {name} ({info['rows']} rows): missing {', '.join(info['problems'])}")
    return '\n'.join(lines)


def main(argv):
    path = argv[argv.index('--scorecard') + 1] if '--scorecard' in argv else SCORECARD_PATH
    rows = scorecard_store.load_rows(path)
    report = audit(rows, bead_map())
    print(json.dumps(report, indent=1) if '--json' in argv else render(report))
    return 1 if report['rows_fail'] else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
