#!/usr/bin/env python3
"""Write a self-contained HTML dashboard of the parity scorecard, census gaps, and Beads.

usage: parity_dashboard.py [--out artifacts/parity-dashboard/index.html] [--open]

Reads docs/parity-scorecard/, docs/feature-census-gaps/, `bd list --all --json`, and `bd blocked --json`.
The "Decisions and questions" section reads scripts/decisions.py and the trial's workflow changes.
The "Flow and trial" section comes from scripts/flow_report.py: rows settled and left, tokens, slot waits, flags, and the trial verdict.
The "Open Beads that the scorecard does not count" section comes from scripts/bead_coverage.py.
The output embeds its data and needs no server. scripts/goal rebuilds it while a goal session runs.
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
import bead_coverage  # noqa: E402
import census_gaps_store  # noqa: E402
import census_wait  # noqa: E402
import flow_report  # noqa: E402
import parity_scorecard  # noqa: E402
import scorecard_store  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
TEMPLATE = pathlib.Path(__file__).with_name('parity_dashboard.html')
BEAD_FIELDS = ('id', 'title', 'status', 'issue_type', 'priority', 'parent', 'assignee', 'created_at', 'closed_at',
               'labels')
FLOW_DAYS = 14
GAP_FIELDS = ('family', 'scenario', 'state', 'owner_bead', 'priority', 'basis', 'reachability', 'needs', 'bundle',
              'residual_of', 'blocker_note', 'reason', 'chart', 'chart_game', 'chart_unknowns', 'chart_kuluu', 'chart_held')


# What each census_wait class means, for the dashboard legend.
WAIT_TEXT = {
    'reachable': 'Nothing blocks it, or its blocker is closed. A survey worker can take it now.',
    'held': 'Reachable, but another actor holds the owning Bead with a live claim.',
    'lock bundle': 'Queued in an open lock bundle: a batch that needs an isolated server, run one at a time.',
    'survey resource': 'Waits for a harness, provider, fixture or driver Bead that survey workers build.',
    'implementation': 'Waits for a Kuluu behaviour change (bug, feature or implement Bead).',
    'unknown blocker': 'A leg ran and failed, and the blocker is not identified yet.',
    'other': 'Waits for another open Bead.',
}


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
    """Return Bead records with their `bd stats` bucket and, for blocked Beads, the Beads that block them.

    `notes` is for the landed queue, which reads recorded checks there; `page_bead` leaves it out of the page.
    """
    blocked = {bead['id']: bead.get('blocked_by') or [] for bead in bd_json('blocked')}
    return [{**{key: bead.get(key) for key in (*BEAD_FIELDS, 'notes')}, 'state': bead_state(bead, blocked),
             'blocked_by': blocked.get(bead['id'], [])}
            for bead in bd_json('list', '--all', '--limit', '0')]


def page_bead(bead):
    """Return the Bead without its notes, which would add megabytes to the page."""
    return {key: value for key, value in bead.items() if key != 'notes'}


def gap_record(gap, unresolved, records, bundles):
    """Return the dashboard fields of a gap: its known state, raw first word, and wait class while open."""
    is_open = id(gap) in unresolved
    return {**{key: gap.get(key) for key in GAP_FIELDS if key in gap},
            'kind': parity_scorecard.gap_kind(gap), 'disposition': parity_scorecard.gap_disposition(gap),
            'open': is_open, 'wait': census_wait.wait_class(gap, records, bundles) if is_open else None}


def display_status(row):
    """Return the row status, with a settled intentional difference shown as `intentional`."""
    return 'intentional' if parity_scorecard.settled(row) and row['status'] != 'matched' else row['status']


OPEN_STATES = ('different', 'missing', 'unverified')


def pool_flow(previous, shown):
    """Count the rows that entered and left the open pool between two snapshots of display states.

    A row is in the open pool while it is different, missing or unverified and not settled by decision.
    """
    flow = Counter()
    for key in previous.keys() | shown.keys():
        before, after = previous.get(key), shown.get(key)
        if before in OPEN_STATES and after not in OPEN_STATES:
            flow['fixed' if after == 'matched' else 'removed' if after is None else 'settled'] += 1
        elif before not in OPEN_STATES and after in OPEN_STATES:
            flow['born_open' if before is None else 'reopened'] += 1
        elif before is None and after == 'matched':
            flow['born_matched'] += 1
    return dict(flow)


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
    previous_shown = None
    for label, revision in [*days.items(), ('Working tree', None)]:
        rows = current if revision is None else scorecard_store.load_at(revision, ROOT)['rows']
        gaps = current_gaps
        if revision:
            old = census_gaps_store.load_at(revision, ROOT)
            gaps = old['gaps'] if old else None
        open_gaps = None if gaps is None else len(parity_scorecard.open_gaps(gaps))
        verdicts = None if gaps is None else Counter(
            gap.get('chart_kuluu') or 'unknown' for gap in parity_scorecard.charted_gaps(gaps))
        gap_counts = None if gaps is None else Counter(
            parity_scorecard.gap_kind(gap) for gap in gaps if parity_scorecard.well_formed(gap))
        states = {(row['family'], row['scenario']): row['status'] for row in rows}
        changes = Counter((previous.get(key, 'added'), states.get(key, 'removed'))
                          for key in previous.keys() | states.keys()
                          if previous.get(key) != states.get(key))
        shown = {(row['family'], row['scenario']): display_status(row) for row in rows}
        history.append(dict(label=label, open_gaps=open_gaps, chart_verdicts=verdicts, gap_counts=gap_counts,
                            counts=Counter(map(display_status, rows)),
                            changes=sorted((a, b, n) for (a, b), n in changes.items()) if history else [],
                            flow=None if previous_shown is None else pool_flow(previous_shown, shown)))
        previous = states
        previous_shown = shown
    return history


def flow_data():
    """Return the flow report for the last FLOW_DAYS days, or None when it cannot be built; the rest still renders."""
    try:
        since = (datetime.date.today() - datetime.timedelta(days=FLOW_DAYS)).isoformat()
        for failure in flow_report.sync_peers():
            print(f'peer flow data not copied: {failure}', file=sys.stderr)
        return flow_report.collect(since)
    except Exception as error:
        print(f'flow section left out: {type(error).__name__}: {error}', file=sys.stderr)
        return None


def landed_data(rows, records):
    """Return the open Beads with landed client commits whose rows still wait for a Kuluu check.

    This is the scorecard's `landed, awaiting a Kuluu check` queue, so both reports agree.
    """
    try:
        cited = parity_scorecard.cited_beads()
        return parity_scorecard.landed_queue(cited, records, rows, parity_scorecard.commit_dates(cited))
    except (Exception, SystemExit) as error:
        print(f'landed queue left out: {type(error).__name__}: {error}', file=sys.stderr)
        return None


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
    beads = load_beads()
    records = {bead['id']: bead for bead in beads}
    for name, entry in bead_coverage.coverage(beads, scorecard['rows'], gaps).items():
        records[name].update(entry)
    bundles = census_wait.load_bundles(ROOT)
    landed = landed_data(scorecard['rows'], records)
    waits = parity_scorecard.row_waits(scorecard['rows'], {name: bead['status'] for name, bead in records.items()},
                                       {item['id'] for item in landed or []})
    data = {
        'generated': datetime.datetime.now().astimezone().isoformat(timespec='minutes'),
        'commit': commit,
        'rows': [{**row, 'wait': waits.get(id(row))} for row in scorecard['rows']],
        'history': scorecard_history(scorecard['rows'], gaps if have_gaps else None),
        'gaps': [gap_record(gap, unresolved, records, bundles) for gap in gaps],
        'gap_states': {**parity_scorecard.GAP_STATES, parity_scorecard.UNRECOGNIZED:
                       'The state does not start with a known word. Counts as open; fix the register entry.'},
        'wait_classes': WAIT_TEXT,
        'row_waits': parity_scorecard.ROW_WAITS,
        'chart_fix_first': parity_scorecard.CHART_FIX_FIRST,
        'open_gaps': len(unresolved),
        'beads': [page_bead(bead) for bead in beads],
        'behaviour_kinds': bead_coverage.BEHAVIOUR,
        'flow': flow_data(),
        'landed': landed,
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
