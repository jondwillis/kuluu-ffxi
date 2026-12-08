#!/usr/bin/env python3
"""Recount the feature census discovery audit and keep its copied totals in step.

The candidates in docs/feature-census-discovery-audit.json are the source of truth.
Three places copy counts from them:
  the audit's own `totals`, `unresolved_owner_beads` and each surface's `counts_by_disposition` and `candidate_count`;
  `coverage_units.discovery_audit` in docs/feature-census-completeness.json;
  the "Audit dispositions" column of the Discovery coverage table in docs/feature-census.md.

  python3 scripts/discovery_audit_totals.py           print the recount
  python3 scripts/discovery_audit_totals.py --check   exit 1 and list each copy that differs
  python3 scripts/discovery_audit_totals.py --write   rewrite every copy from the recount
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
AUDIT = 'docs/feature-census-discovery-audit.json'
COMPLETENESS = 'docs/feature-census-completeness.json'
CENSUS_MD = 'docs/feature-census.md'
# Order of dispositions in totals and in the census table column.
DISPOSITIONS = ['observed', 'alias', 'shared-mechanism', 'gap', 'excluded', 'unresolved']
_TABLE_COUNT = re.compile(r'(\d[\d,]*) (observed|alias|shared mechanism|gap|excluded|unresolved)\b')
_TABLE_ROW = re.compile(r'^\| \[[^\]]+\]\((?P<link>[^)]+)\) \|')


def recount(audit):
    """Return the counts that the candidates imply, keyed like the stored copies."""
    surfaces = {}
    total = Counter()
    unresolved = []
    for name, surface in audit['surfaces'].items():
        counts = Counter(c['disposition'] for c in surface['candidates'])
        surfaces[name] = {'candidate_count': len(surface['candidates']),
                          'counts_by_disposition': dict(sorted(counts.items()))}
        total.update(counts)
        for c in surface['candidates']:
            if c['disposition'] == 'unresolved':
                owner = c.get('owner_bead')
                if owner and owner not in unresolved:
                    unresolved.append(owner)
    return {'surfaces': surfaces,
            'totals': {'candidates': sum(total.values()), 'by_disposition': dict(sorted(total.items()))},
            'unresolved_owner_beads': unresolved}


def table_cell(counts):
    """Render a surface's counts as the census table column text."""
    return ', '.join(f"{counts[d]} {d.replace('-', ' ')}" for d in DISPOSITIONS if counts.get(d))


def parse_cell(text):
    return {kind.replace(' ', '-'): int(n.replace(',', '')) for n, kind in _TABLE_COUNT.findall(text)}


def table_rows(md_text, audit):
    """Yield (line index, surface name, last cell text) for each table row that names an audit surface source."""
    by_source = {s['source'].split(' + ')[0]: name for name, s in audit['surfaces'].items()}
    for i, line in enumerate(md_text.split('\n')):
        m = _TABLE_ROW.match(line)
        if not m:
            continue
        name = by_source.get('docs/' + m.group('link'))
        if name:
            yield i, name, line.rstrip().rstrip('|').rsplit('|', 1)[1].strip()


def problems(audit, completeness, md_text):
    want = recount(audit)
    out = []
    if audit.get('totals') != want['totals']:
        out.append(f"{AUDIT} totals {audit.get('totals')} != {want['totals']}")
    if audit.get('unresolved_owner_beads', []) != want['unresolved_owner_beads']:
        out.append(f"{AUDIT} unresolved_owner_beads != {want['unresolved_owner_beads']}")
    for name, counts in want['surfaces'].items():
        surface = audit['surfaces'][name]
        for key, value in counts.items():
            if surface.get(key) != value:
                out.append(f"{AUDIT} surfaces.{name}.{key} {surface.get(key)} != {value}")
    copy = completeness.get('coverage_units', {}).get('discovery_audit', {})
    if copy.get('candidates') != want['totals']['candidates']:
        out.append(f"{COMPLETENESS} candidates {copy.get('candidates')} != {want['totals']['candidates']}")
    if copy.get('by_disposition') != want['totals']['by_disposition']:
        out.append(f"{COMPLETENESS} by_disposition {copy.get('by_disposition')} != {want['totals']['by_disposition']}")
    by_surface = {n: c['candidate_count'] for n, c in want['surfaces'].items()}
    if copy.get('by_surface') != by_surface:
        out.append(f"{COMPLETENESS} by_surface differs from the candidate counts")
    if copy.get('unresolved_owner_beads', []) != want['unresolved_owner_beads']:
        out.append(f"{COMPLETENESS} unresolved_owner_beads != {want['unresolved_owner_beads']}")
    seen = set()
    for _, name, cell in table_rows(md_text, audit):
        seen.add(name)
        if parse_cell(cell) != want['surfaces'][name]['counts_by_disposition']:
            out.append(f"{CENSUS_MD} row {name}: '{cell}' != '{table_cell(want['surfaces'][name]['counts_by_disposition'])}'")
    for name in want['surfaces']:
        if name not in seen:
            out.append(f"{CENSUS_MD} has no Discovery coverage row for surface {name}")
    return out


def apply(audit, completeness, md_text):
    """Return (audit, completeness, md_text) with every copy rewritten from the recount."""
    want = recount(audit)
    audit['totals'] = want['totals']
    audit['unresolved_owner_beads'] = want['unresolved_owner_beads']
    for name, counts in want['surfaces'].items():
        audit['surfaces'][name].update(counts)
    copy = completeness.setdefault('coverage_units', {}).setdefault('discovery_audit', {})
    copy['candidates'] = want['totals']['candidates']
    copy['by_disposition'] = want['totals']['by_disposition']
    copy['by_surface'] = {n: c['candidate_count'] for n, c in want['surfaces'].items()}
    copy['unresolved_owner_beads'] = want['unresolved_owner_beads']
    lines = md_text.split('\n')
    for i, name, cell in list(table_rows(md_text, audit)):
        counts = want['surfaces'][name]['counts_by_disposition']
        if parse_cell(cell) != counts:
            head = lines[i].rstrip().rstrip('|').rsplit('|', 1)[0]
            lines[i] = f"{head}| {table_cell(counts)} |"
    return audit, completeness, '\n'.join(lines)


def _load(root):
    audit = json.loads((root / AUDIT).read_text(encoding='utf-8'))
    completeness = json.loads((root / COMPLETENESS).read_text(encoding='utf-8'))
    return audit, completeness, (root / CENSUS_MD).read_text(encoding='utf-8')


def dump_json(doc, indent):
    """Both registers are ASCII-escaped; the audit uses indent 1 and the completeness review indent 2."""
    return json.dumps(doc, indent=indent) + '\n'


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--check', action='store_true', help='exit 1 when a stored copy differs from the recount')
    mode.add_argument('--write', action='store_true', help='rewrite every stored copy from the recount')
    parser.add_argument('--root', type=Path, default=ROOT)
    args = parser.parse_args(argv)
    audit, completeness, md_text = _load(args.root)
    if args.write:
        audit, completeness, md_text = apply(audit, completeness, md_text)
        (args.root / AUDIT).write_text(dump_json(audit, 1), encoding='utf-8')
        (args.root / COMPLETENESS).write_text(dump_json(completeness, 2), encoding='utf-8')
        (args.root / CENSUS_MD).write_text(md_text, encoding='utf-8')
    found = problems(audit, completeness, md_text)
    if args.check:
        for line in found:
            print(f'ERROR {line}')
        print(f"discovery audit totals: {'ok' if not found else f'{len(found)} stale copies'}")
        return 1 if found else 0
    want = recount(audit)
    print(json.dumps(want['totals'], indent=1))
    for name, counts in want['surfaces'].items():
        print(f"{name}: {counts['candidate_count']} ({table_cell(counts['counts_by_disposition'])})")
    return 0


if __name__ == '__main__':
    sys.exit(main())
