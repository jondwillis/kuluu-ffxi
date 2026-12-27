#!/usr/bin/env python3
"""Measure the open completion gates of the feature census discovery audit.

The gates are `completion_gates` 3, 4 and 6 in docs/feature-census-completeness.json, plus the
layout-name witness surface. Each section prints counts and the keys that a follow-up Bead works on.
The script only reads; it never edits the register, the scorecard or the audit.

  python3 scripts/census_audit_gates.py                    all sections
  python3 scripts/census_audit_gates.py --gate 3           one section (3, 4, 6 or layouts)
  python3 scripts/census_audit_gates.py --list             also print every listed key
  python3 scripts/census_audit_gates.py --scan-artifacts   layouts: search local artifacts/ and build/
                                                           for recorded reference menu names

Gate 3 heuristic: a scored gap state (before ' | Earlier:') that names a residual, unpaired or
unobserved branch and has no gap whose `residual_of` resolves to it. A hit is a review item, not a
defect: the branch can be Kuluu-side or covered by a gap that the state does not link.
A reviewer who settles a hit without a residual gap sets the gap field `branch_review` to one dated
sentence (for example "2026-12-09 survey-x: the unpaired branch is Kuluu-side; row Y owns it").
The heuristic skips gaps that carry that field.
"""
import argparse
import collections
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import census_gaps_store  # noqa: E402
import scorecard_store  # noqa: E402

AUDIT = ROOT / 'docs/feature-census-discovery-audit.json'
NOVEMBER_GAME = '30261102_0'
BRANCH = re.compile(
    r'residual|unpaired|not paired|unscored|stays? (open|in gap)|split (to|into|off)'
    r'|remain(s|ing)? (open|unpaired|unobserved)|not (yet )?(observed|reached|exercised|tried)'
    r'|untested|unobserved', re.I)
SEPTEMBER = re.compile(r'September')
WINDOWS_FIELD = re.compile(rb'"windows"\s*:\s*\[(.*?)\]', re.S)
WINDOW_NAME = re.compile(rb'"name"\s*:\s*"([A-Za-z0-9_]{1,12})"')
MENU_FIELD = re.compile(rb'"(?:menu|menu_before|menu_after|before_menu|after_menu)"\s*:\s*"([A-Za-z0-9_]{1,12})"')
# These states need no paired work now. PARKED ones keep an unpaired branch.
PARKED = ('retail-only', 'charted')
RESOLVED = ('scored', 'alias', 'excluded', *PARKED)
REREAD = 'gap candidates whose linked gaps are all resolved (re-read queue)'


def gap_key(gap):
    return f"{gap['family']}: {gap['scenario']}"


def state_word(gap):
    return str(gap.get('state', '')).split(' ')[0].rstrip(':')


class Register:
    """Gaps indexed by `family: scenario` and by bare scenario, the two forms links use."""

    def __init__(self, gaps):
        self.gaps = gaps
        self.by_key = {gap_key(g): g for g in gaps}
        self.by_scenario = {}
        for g in gaps:
            self.by_scenario.setdefault(g['scenario'], g)

    def resolve(self, ref):
        return self.by_key.get(ref) or self.by_scenario.get(ref)

    def children(self):
        out = collections.defaultdict(list)
        for g in self.gaps:
            parent = g.get('residual_of') and self.resolve(g['residual_of'])
            if parent:
                out[gap_key(parent)].append(g)
        return out


def gate3(reg):
    """Open gaps, residual links that do not resolve, and scored states with an unlinked branch."""
    open_gaps = [gap_key(g) for g in reg.gaps if state_word(g) not in RESOLVED]
    dangling = [f"{gap_key(g)} -> {g['residual_of']}" for g in reg.gaps
                if g.get('residual_of') and not reg.resolve(g['residual_of'])]
    kids = reg.children()
    unlinked = []
    for g in reg.gaps:
        head = str(g.get('state', '')).split(' | Earlier:')[0]
        if (state_word(g) == 'scored' and BRANCH.search(head) and not kids.get(gap_key(g))
                and not g.get('branch_review')):
            unlinked.append(gap_key(g))
    return {'open gaps': open_gaps, 'dangling residual_of': dangling,
            'scored states naming a branch with no linked residual gap': unlinked}


def gate4(rows, audit):
    """Scorecard identity mix, unrecorded rows whose evidence names the November game, September witnesses."""
    mix = collections.Counter(r.get('identity', 'unrecorded') for r in rows)
    derivable, underived = [], []
    for r in rows:
        if r.get('identity', 'unrecorded') != 'unrecorded':
            continue
        key = f"{r['family']}: {r['scenario']}"
        (derivable if NOVEMBER_GAME in str(r.get('evidence', '')) else underived).append(key)
    october = collections.Counter(r['family'] for r in rows if r.get('identity') == 'october')
    september_only = [c['label'] for c in layout_candidates(audit) if september_only_witness(c)]
    return {'identity mix': dict(sorted(mix.items())),
            'october rows by family': dict(october.most_common()),
            'unrecorded rows naming game 30261102_0': derivable,
            'unrecorded rows with no game in evidence': underived,
            'layout names witnessed only in September': september_only}


def gate6(reg, audit):
    """Audit gap candidates by the states of their linked gaps."""
    by_states = collections.Counter()
    all_resolved = []
    for name, surface in audit['surfaces'].items():
        for cand in surface['candidates']:
            if cand['disposition'] != 'gap':
                continue
            linked = [reg.resolve(l['ref']) for l in cand.get('links', []) if l['kind'] == 'census_gap']
            states = tuple(sorted({state_word(g) if g else 'missing' for g in linked}))
            by_states[states] += 1
            if linked and all(g and state_word(g) in RESOLVED for g in linked):
                # A link to a parked gap records the branch that stays unpaired, so the gap disposition holds.
                if not any(state_word(g) in PARKED for g in linked):
                    all_resolved.append(f"{name}: {cand['id']}")
    return {'gap candidates': sum(by_states.values()),
            'by linked gap states': {' + '.join(k): v for k, v in by_states.most_common()},
            REREAD: all_resolved}


def layout_candidates(audit):
    return audit['surfaces']['layout-names']['candidates']


def september_only_witness(cand):
    """True when every witness source named in the candidate evidence is a September record."""
    if 'witness' not in cand.get('binding', []):
        return False
    m = re.match(r'Witnessed: (.*?\.json[^.]*)\.', cand.get('evidence', ''))
    sources = [s.strip() for s in m.group(1).split(',')] if m else []
    return bool(sources) and all(SEPTEMBER.search(s) or re.search(r'witnesses-t2\.json', s) for s in sources)


def window_field_names(text):
    """Window names from the `windows` lists of recorded pair_drive reference states."""
    names = set()
    for m in WINDOWS_FIELD.finditer(text):
        names.update(n.decode() for n in WINDOW_NAME.findall(m.group(1)))
    return names


def scan_menu_names(names, roots=('artifacts', 'build')):
    """Map each wanted layout name to local JSON files whose recorded state names it as the menu."""
    hits = collections.defaultdict(set)
    for root in roots:
        for dirpath, _, files in os.walk(ROOT / root):
            for f in files:
                if not f.endswith(('.json', '.jsonl')):
                    continue
                path = os.path.join(dirpath, f)
                try:
                    if os.path.getsize(path) > 5_000_000:
                        continue
                    text = open(path, 'rb').read()
                except OSError:
                    continue
                found = {m.decode() for m in MENU_FIELD.findall(text)} | window_field_names(text)
                for name in found & set(names):
                    hits[name].add(os.path.relpath(path, ROOT))
    return hits


def unwitnessed_names(audit):
    """Layout candidates that claim a mechanism (alias, observed, shared) and have no reference witness yet."""
    return [c for c in layout_candidates(audit) if 'witness' not in c.get('binding', [])
            and c['disposition'] in ('alias', 'observed', 'shared-mechanism')]


def layouts(audit, scan):
    cands = layout_candidates(audit)
    witnessed = collections.Counter(c['disposition'] for c in cands if 'witness' in c.get('binding', []))
    unwitnessed = [c for c in cands if 'witness' not in c.get('binding', [])]
    need = unwitnessed_names(audit)
    out = {'names': len(cands),
           'witnessed by disposition': dict(witnessed),
           'unwitnessed by disposition': dict(collections.Counter(c['disposition'] for c in unwitnessed)),
           'unwitnessed alias/observed/shared by category':
               dict(collections.Counter(c.get('category') for c in need).most_common())}
    if scan:
        wanted = {c['label'] for c in need} | {c['label'] for c in cands if september_only_witness(c)}
        hits = scan_menu_names(wanted)
        out['names with a local recorded menu state'] = {k: sorted(v)[:3] for k, v in sorted(hits.items())}
    return out


def show(title, section, full):
    print(f'== {title}')
    for k, v in section.items():
        if isinstance(v, list):
            print(f'  {k}: {len(v)}')
            for item in v if full else []:
                print(f'    {item}')
        elif isinstance(v, dict) and full or not isinstance(v, dict):
            print(f'  {k}: {json.dumps(v, ensure_ascii=False) if isinstance(v, dict) else v}')
        else:
            print(f'  {k}: {len(v)} keys; ' + ', '.join(f'{a} {b}' for a, b in list(v.items())[:8]
                                                      if not isinstance(b, list)))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--gate', choices=['3', '4', '6', 'layouts'])
    ap.add_argument('--list', action='store_true', help='print every listed key')
    ap.add_argument('--scan-artifacts', action='store_true', help='layouts: search local artifacts and build')
    args = ap.parse_args()
    audit = json.loads(AUDIT.read_text())
    reg = Register(census_gaps_store.load_gaps())
    sections = {
        '3': lambda: gate3(reg),
        '4': lambda: gate4(scorecard_store.load()['rows'], audit),
        '6': lambda: gate6(reg, audit),
        'layouts': lambda: layouts(audit, args.scan_artifacts),
    }
    for name, fn in sections.items():
        if args.gate in (None, name):
            show(f'gate {name}' if name != 'layouts' else 'layout witnesses', fn(), args.list)


if __name__ == '__main__':
    main()
