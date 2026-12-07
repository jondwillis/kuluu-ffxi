#!/usr/bin/env python3
"""Check a lock bundle runsheet against the repository.

usage: runsheet_check.py SHEET BUNDLE_BEAD

Read-only. Reports repository paths that do not exist, Bead ids that bd does not know,
backticked fixture ids that are not in the synthetic-provider registry, overlay files
that are missing, and open census gaps whose `needs` or `bundle` names the bundle but whose
scenario text the sheet does not quote. Exit 1 when it finds a problem.
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

import census_gaps_store

ROOT = Path(__file__).resolve().parent.parent
BEAD = re.compile(r'kuluu-next-[0-9a-z]+(?:\.[0-9]+)*')
PATH = re.compile(r'\b((?:docs|scripts|artifacts)/[A-Za-z0-9_./*<>{}-]+)')
# Registers that were split into shard directories; sheets may still cite the old file.
SHARDED = {'docs/feature-census-gaps.json': 'docs/feature-census-gaps',
           'docs/parity-scorecard.json': 'docs/parity-scorecard'}
# LSB server-tree folders: sheets cite them for overlays, but they live in the server checkout.
SERVER_TREE = ('scripts/commands', 'scripts/battlefields/', 'scripts/zones/', 'scripts/globals/', 'scripts/enum/',
               'scripts/mixins/', 'scripts/effects/', 'scripts/actions/', 'scripts/quests/', 'scripts/missions/')
FIXTURE = re.compile(r'`([a-z0-9][a-z0-9_-]*-\d[a-z0-9_-]*)`')


def known_beads():
    run = subprocess.run(['bd', 'list', '--all', '--json', '--limit', '0'], capture_output=True, text=True)
    if run.returncode:
        sys.exit(f'bd list failed: {run.stderr.strip()}')
    return {bead['id'] for bead in json.loads(run.stdout)}


def names_bundle(gap, bundle):
    return bundle in (gap.get('needs'), gap.get('bundle'))


def problems(text, bundle, beads, registry, gaps):
    found = []
    for path in sorted(set(PATH.findall(text))):
        path = path.rstrip('.,;:)')
        if re.search(r'[<>*{}]', path) or path.endswith('/') or path.startswith(SERVER_TREE):
            continue
        if not (ROOT / SHARDED.get(path, path)).exists():
            found.append(f'missing path {path}')
    found += [f'unknown Bead {bead}' for bead in sorted(set(BEAD.findall(text)) - beads)]
    fixtures = {item['id']: item for item in registry}
    for token in sorted(set(FIXTURE.findall(text))):
        item = fixtures.get(token)
        if item is None:
            if re.search(r'-\d{2,}', token) and not token.startswith(('survey-', 'kuluu-')):
                found.append(f'not in registry {token}')
            continue
        overlay = item.get('overlay') or []
        for entry in [overlay] if isinstance(overlay, dict) else overlay:
            file = entry.get('file') if isinstance(entry, dict) else None
            if file and not (ROOT / 'scripts/synthetic-provider' / file).exists():
                found.append(f'missing overlay {token} {file}')
    for gap in gaps:
        if names_bundle(gap, bundle) and not gap['state'].startswith('scored') and gap['scenario'][:35] not in text:
            found.append(f"open gap not quoted: {gap['scenario'][:70]}")
    return found


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sheet, bundle = Path(sys.argv[1]), sys.argv[2]
    os.chdir(ROOT)
    registry = json.loads((ROOT / 'scripts/synthetic-provider/registry.json').read_text())['fixtures']
    gaps = census_gaps_store.load_gaps(root=ROOT)
    found = problems(sheet.read_text(), bundle, known_beads(), registry, gaps)
    open_gaps = sum(names_bundle(g, bundle) and not g['state'].startswith('scored') for g in gaps)
    print(f'{open_gaps} open gaps name {bundle}; {len(found)} problems')
    print('\n'.join(found))
    sys.exit(1 if found else 0)


if __name__ == '__main__':
    main()
