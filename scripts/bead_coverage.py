#!/usr/bin/env python3
"""Show which open Beads the scorecard and the census register count, and which they do not.

usage: bead_coverage.py [--list KIND]

Each open Bead gets a link and a kind.

Link, from the row's `bead`, the gap's `owner_bead`, and the `needs` of both:
  open      owns, or is needed by, an unsettled scorecard row or an open census gap, so the parity totals count its work;
            or owns a retail-only or charted gap, which the totals count apart
  settled   owns only settled rows or resolved gaps: what remains on the Bead is not on the scorecard
  cited     owns nothing, but the text of a row or a gap names it
  none      no row and no gap names it

Kind, from the Bead's type, labels and title. It is a guess; a label corrects it:
  change    a bug, a feature, or an `implement`, `needs-fix` or `undecided` label: Kuluu may differ from the reference
  question  asks what the reference does, or waits for a paired trial
  support   harness, fixture, build, storage, plugin extraction and audit work: it needs no row
  epic      a parent of other Beads
  other     none of these

A `change` or `question` Bead that is not `open` is behaviour that the parity totals do not show.
It can be covered already by a matched row of another Bead, so check for one before you add a row or a gap.
The label `no-parity-row` marks a Bead that needs none. Record the reason, or the covering row, in its notes.

`--list behaviour` lists the Beads that the survey trigger in next_batch.py counts.
It leaves out a Bead that another actor holds with a live claim: its owner files the row.
"""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import census_gaps_store  # noqa: E402
import census_wait  # noqa: E402
import parity_scorecard  # noqa: E402
import scorecard_store  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
LINKS = ('open', 'settled', 'cited', 'none')
KINDS = ('change', 'question', 'support', 'epic', 'other')
BEHAVIOUR = ('change', 'question')
NO_ROW_LABEL = 'no-parity-row'
BEAD_ID = re.compile(r'\bkuluu-next-[a-z0-9]+(?:\.\d+)*')
SUPPORT_LABELS = census_wait.RESOURCE_LABELS | {
    NO_ROW_LABEL, 'lock-overlay', 'survey-tool', 'tooling', 'workflow', 'storage', 'packaging', 'hygiene', 'build-time', 'goldens',
    'reference-host', 'reference-candidate', 'provenance', 'plugin-extraction', 'trial-economy', 'census-method', 'post-1.0'}
SUPPORT_TITLE = re.compile(
    r'^(\[tool\]|(lock )?overlay:|trial (staging|fixture)|reel|sizzle|extract|compose|split|audit|route|expose|re-trial runsheet'
    r'|(synthetic )?(fixture|provider)|cargo\.py|pair_drive|key pair_state)\b', re.I)
CHANGE_LABELS = census_wait.IMPLEMENT_LABELS | {'undecided'}
QUESTION_LABELS = {'survey-request', 'survey', 'measurable-question', 'paired-trial', 'lock-trial', 'discovery-surface'}
TRIAL_TITLE = re.compile(r'^((lock|staged|paired( audio)?) )?trial:', re.I)
QUESTION_TITLE = re.compile(
    r'\b(observe|survey|qualify|compare|confirm|measure|establish|verify|re-?trial|paired|trial|identify|check|investigate'
    r'|determine|trace|whether|the reference)\b', re.I)


def kind_of(bead):
    """Return the kind of a Bead.

    Support labels win, because a harness Bead is often a bug or a survey request too.
    A trial wins over its fixture label.
    """
    labels = set(bead.get('labels') or [])
    title = bead.get('title') or ''
    if bead.get('issue_type') == 'epic':
        return 'epic'
    if NO_ROW_LABEL in labels:
        return 'support'
    if TRIAL_TITLE.search(title):
        return 'question'
    if (bead.get('issue_type') == 'chore' or labels & SUPPORT_LABELS or SUPPORT_TITLE.search(title)
            or census_wait.RESOURCE_TITLE.search(title)):
        return 'support'
    if bead.get('issue_type') in census_wait.IMPLEMENT_TYPES or labels & CHANGE_LABELS:
        return 'change'
    if labels & QUESTION_LABELS or QUESTION_TITLE.search(title):
        return 'question'
    return 'other'


def coverage(beads, rows, gaps):
    """Return {bead id: {link, kind}} for each Bead that is not closed."""
    unsettled = [row for row in rows if row.get('status') != 'excluded' and not parity_scorecard.settled(row)]
    unresolved = parity_scorecard.open_gaps(gaps)
    counted = {row.get('bead') for row in unsettled} | {name for row in unsettled for name in row.get('needs') or []}
    counted |= {gap.get('owner_bead')
                for gap in unresolved + parity_scorecard.retail_only_gaps(gaps) + parity_scorecard.charted_gaps(gaps)}
    counted |= {census_wait.blocker_of(gap) for gap in unresolved}
    owners = {row.get('bead') for row in rows} | {gap.get('owner_bead') for gap in gaps}
    cited = set(BEAD_ID.findall(json.dumps([rows, gaps])))

    def link(name):
        return 'open' if name in counted else 'settled' if name in owners else 'cited' if name in cited else 'none'
    return {bead['id']: {'link': link(bead['id']), 'kind': kind_of(bead)}
            for bead in beads if bead.get('status') != 'closed'}


def uncounted(found):
    """Return the ids of the behaviour Beads whose remaining work the parity totals do not count."""
    return [name for name, entry in found.items() if entry['kind'] in BEHAVIOUR and entry['link'] != 'open']


def untracked(beads, rows, gaps, actor='', live=None):
    """Return the uncounted Beads that no other actor holds with a live claim, best priority first."""
    names = set(uncounted(coverage(beads, rows, gaps)))
    free = [bead for bead in beads
            if bead['id'] in names and census_wait.claim_state(bead, actor, live) != 'held']
    return sorted(free, key=lambda bead: (bead.get('priority', 9), bead['id']))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--list', choices=('behaviour', *KINDS), metavar='KIND',
                        help='list the Beads of this kind that are not `open`; `behaviour` is the survey trigger')
    args = parser.parse_args()
    result = subprocess.run(['bd', 'list', '--limit', '0', '--json'], capture_output=True, text=True, cwd=ROOT)
    if result.returncode:
        sys.exit(f'bd list failed: {result.stderr.strip()}')
    beads = json.loads(result.stdout)
    rows, gaps = scorecard_store.load(root=ROOT)['rows'], census_gaps_store.load_gaps(root=ROOT)
    found = coverage(beads, rows, gaps)
    if args.list == 'behaviour':
        for bead in untracked(beads, rows, gaps, os.environ.get('BEADS_ACTOR', ''), census_wait.live_lease_owners()):
            entry = found[bead['id']]
            print(f"P{bead['priority']} {bead['id']:32} {entry['kind']:8} {entry['link']:8} {bead['title']}")
        return
    if args.list:
        for bead in sorted(beads, key=lambda bead: (bead['priority'], bead['id'])):
            entry = found.get(bead['id'])
            if entry and entry['kind'] == args.list and entry['link'] != 'open':
                print(f"P{bead['priority']} {bead['id']:32} {entry['link']:8} {bead['title']}")
        return
    counts = Counter((entry['kind'], entry['link']) for entry in found.values())
    print(f"{'kind':10}" + ''.join(f'{link:>9}' for link in LINKS) + f"{'total':>9}")
    for kind in KINDS:
        print(f'{kind:10}' + ''.join(f'{counts[kind, link]:9}' for link in LINKS)
              + f'{sum(counts[kind, link] for link in LINKS):9}')
    print(f'{len(uncounted(found))} of {len(found)} open Beads hold behaviour work that the parity totals do not count')


if __name__ == '__main__':
    main()
