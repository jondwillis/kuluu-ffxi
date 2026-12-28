#!/usr/bin/env python3
"""Print the work a session should take next, from one snapshot of Beads and the scorecard.

usage: next_batch.py [--mode implement|survey] [--parent ID] [--batches N] [--limit N]
       next_batch.py --mode survey --due

Implement mode lists two things:
  landed   open Beads that a recent commit cites. Finish their Kuluu check before new work.
  batches  ready Beads grouped by parent, so one session works one group on one build and fixture.
           Epics are left out. A `survey-request` Bead is evidence work; its title carries `[observe]`.
Survey mode lists only the ready `survey-request` Beads in the same groups.
Survey mode first prints the `Survey due` block: one count per gate that only a survey run can clear.
A survey run is needed only while a count is above 0. `--due` prints that block alone and exits 10 when a run is due.
scripts/goal reads that exit status before it starts a survey session.
Both modes list ready `lock-bundle` Beads. A bundle needs an isolated server, for server time,
zone interaction, or a world with no other players. One hold serves a bundle and its ready scenario children.
Run each bundle on its own ephemeral local server (`synthetic_provider.py local any lock acquire`),
so bundles do not wait for each other. The shared `server:lock` is the fallback.
Bundle Beads and their children are left out of the other groups.
A bundle that met its acceptance is not offered. While it stays open it still hides its members, so it is listed with that count.
It then lists the resources that open census gaps wait for: each open Bead that a gap names in `needs`, most gaps first.
Build these with non-client workers. A gap leaves the list when its `needs` Bead closes.
It then lists the reachable open census gaps, grouped by triage fixture group, so one session can trial a group on one fixture.
A gap is reachable when no open Bead in its `needs` blocks it and no other actor holds its owning Bead.
A gap that names a lock bundle in `needs` has no concrete blocker. It is counted apart and is not dispatched from the bundle.
Implement mode also lists Beads whose only open blockers are free `survey-request` Beads.
The implement session collects that evidence itself, closes the request, and continues; it does not wait for survey.
Implement mode also ranks the open implementation Beads that block the most census gaps.
Waiting and held gaps are counted, not listed; dispatch paired workers only from the reachable groups.

Bead groups that own unsettled scorecard rows come first, because only those rows move the parity goal.
Within that, groups are ordered by best priority, then by unsettled rows, then by size. Beads in a group follow the same order.
Implement mode also lists the re-trial queue: unsettled rows whose owner is closed, which no ready Bead brings up.
A group where another live session holds a Bead comes after every free group, so sessions spread out without a `--parent`.
Gap groups are ordered by best priority, then by nearness to closure, then by provider reachability, then by size.
Nearness to closure: a residual gap (one branch split from a scored gap) comes first.
The list is advisory. Claim each Bead with `bd update <id> --claim`; another session may win it.
"""

import argparse
import collections
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bead_coverage  # noqa: E402
import census_audit_gates  # noqa: E402
import census_gaps_store  # noqa: E402
import census_wait  # noqa: E402
import handoff_audit  # noqa: E402
import parity_scorecard as scorecard  # noqa: E402
import scorecard_store  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SURVEY_LABEL = 'survey-request'
BUNDLE_LABEL = 'lock-bundle'
LOCK_RESOURCE = 'server:lock'
REFERENCE_PATH = 'reference/xi-on-anything'
SURVEY_DUE_EXIT = 10
QUESTION_LABEL = 'measurable-question'
DISPATCH_LIMIT = 2
DISPATCH_WINDOW_DAYS = 3
WORKER_TYPE = 'kuluu-worker'
# Provider reachability from census triage, easiest first. Unknown values sort next and `no-provider` last.
PROVIDER_ORDER = ('reachable', 'client-local', 'reachable-with-staging', 'synthetic-provider')


def ready_beads():
    result = subprocess.run(['bd', 'ready', '--json', '--limit', '0'], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f'bd ready failed: {result.stderr.strip()}')
    return json.loads(result.stdout or '[]') or []


def parent_of(bead):
    """Return the parent in the Bead's dependencies, or the dotted prefix of its id."""
    for link in bead.get('dependencies') or []:
        if link.get('type') == 'parent-child' and link.get('issue_id') == bead['id']:
            return link['depends_on_id']
    head, dot, _ = bead['id'].rpartition('.')
    return head if dot else ''


def recorded_check(record):
    """Return the newest `Build:` and `Next check:` lines that a worker left in a Bead's notes.

    A landed Bead lists them so the next session reuses the build instead of rebuilding.
    """
    found = {}
    for line in (record or {}).get('notes', '').splitlines():
        for key in ('Build:', 'Next check:'):
            if line.strip().startswith(key):
                found[key] = line.strip()
    return [found[key][:150] for key in ('Build:', 'Next check:') if key in found]


def within(bead, scope):
    return not scope or bead['id'] == scope or bead['id'].startswith(scope + '.') or parent_of(bead) == scope


def is_bundle(bead):
    return BUNDLE_LABEL in (bead.get('labels') or [])


def is_request(bead):
    return SURVEY_LABEL in (bead.get('labels') or [])


def shown_title(bead):
    """Mark a survey request, so an implement session reads it as evidence to collect and not as a fix."""
    return ('[observe] ' if is_request(bead) else '') + bead['title']


def lock_state():
    """Return (`server:lock` lease, waiter count) from `lease.py list --json`, or None when unreadable.

    The lease is `{}` when free. Each waiter is a `queue:server:lock:<owner>` record.
    """
    try:
        result = subprocess.run([sys.executable, str(ROOT / 'scripts/lease.py'), 'list', '--json'],
                                capture_output=True, text=True, timeout=30)
        leases = json.loads(result.stdout) if result.returncode == 0 else None
    except (OSError, subprocess.SubprocessError, ValueError):
        return None
    if not isinstance(leases, dict):
        return None
    lease = leases.get(LOCK_RESOURCE)
    waiting = sum(1 for name in leases if name.startswith(f'queue:{LOCK_RESOURCE}:'))
    return (lease if isinstance(lease, dict) else {}), waiting


def lock_text(state):
    """Describe the lock holder and its wait queue."""
    if state is None:
        return 'holder unknown'
    lease, waiting = state
    text = f"held by {lease.get('owner') or 'unknown'}" if lease else 'free'
    return text + (f', {waiting} waiting' if waiting else '')


def tracked_by(bundle):
    """Return the ids a bundle links with a `tracks` dependency; such members keep their own parent."""
    return {link['depends_on_id'] for link in bundle.get('dependencies') or []
            if link.get('type') == 'tracks' and link.get('issue_id') == bundle['id']}


def bundle_of(ready):
    """Map each member id to its bundle id. Members are bundle children or Beads the bundle tracks."""
    owner = {}
    for bundle in (b for b in ready if is_bundle(b)):
        for member in tracked_by(bundle):
            owner.setdefault(member, bundle['id'])
    bundle_ids = {b['id'] for b in ready if is_bundle(b)}
    for bead in ready:
        if parent_of(bead) in bundle_ids:
            owner[bead['id']] = parent_of(bead)
    return owner


def lock_bundles(ready, actor, scope='', finished=()):
    """Pair each ready lock-bundle Bead with its ready members; one lock hold serves a pair.

    Within a priority, bundles with more ready scenarios come first, so one hold scores the most work.
    A bundle in `finished` has met its acceptance. It is not offered again; close it and open a Bead per new leg.
    """
    bundles = [b for b in ready if is_bundle(b) and b.get('issue_type') != 'epic'
               and b.get('assignee') in (None, '', actor) and within(b, scope) and b['id'] not in finished]
    ids = {b['id'] for b in bundles}
    owner = bundle_of(ready)
    children = collections.defaultdict(list)
    for bead in ready:
        if not is_bundle(bead) and owner.get(bead['id']) in ids:
            children[owner[bead['id']]].append(bead)
    for members in children.values():
        members.sort(key=lambda b: (b.get('priority', 4), b['id']))
    bundles.sort(key=lambda b: (b.get('priority', 4), -len(children[b['id']]), b['id']))
    return [(b, children[b['id']]) for b in bundles]


def finished_bundles(ready, finished, scope=''):
    """Pair each ready bundle in `finished` with the count of ready Beads it keeps out of the groups.

    Such a bundle is not offered, and its members stay out of the groups until it closes, so it must be named.
    """
    owner = bundle_of(ready)
    hidden = collections.Counter(owner[b['id']] for b in ready if b['id'] in owner and not is_bundle(b))
    found = [(b, hidden[b['id']]) for b in ready if is_bundle(b) and b['id'] in finished and within(b, scope)]
    return sorted(found, key=lambda pair: (-pair[1], pair[0]['id']))


def bundle_gap_counts(gaps, records, registry, actor='', live=None):
    """Count, per bundle, the open gaps that name it and that a hold could score now.

    A gap counts when it names the bundle in `bundle` or `needs`, and census_wait classes it
    `lock bundle` or `reachable`: no open concrete blocker, and no live claim by another actor.
    Member Beads alone do not make a bundle ready; their rows may wait on fixes.
    """
    counts = collections.Counter()
    for gap in scorecard.open_gaps(gaps):
        names = {name for name in (gap.get('bundle'), gap.get('needs'))
                 if isinstance(name, str) and is_bundle(records.get(name) or {})}
        if names and census_wait.wait_class(gap, records, registry, actor, live) in ('lock bundle', 'reachable'):
            for name in names:
                counts[name] += 1
    return counts


def blocked_beads():
    result = subprocess.run(['bd', 'blocked', '--json'], capture_output=True, text=True)
    return [] if result.returncode else (json.loads(result.stdout or '[]') or [])


def open_survey_requests():
    result = subprocess.run(['bd', 'list', '--label', SURVEY_LABEL, '--status', 'open', '--json', '--limit', '0'],
                            capture_output=True, text=True)
    return {} if result.returncode else {b['id']: b for b in json.loads(result.stdout or '[]') or []}


def self_observable(blocked, requests, actor, scope=''):
    """Pair each blocked implementation Bead with its blockers when every blocker is a free open survey request."""
    free = lambda b: b.get('assignee') in (None, '', actor)
    kept = []
    for bead in blocked:
        blockers = bead.get('blocked_by') or []
        if (bead.get('issue_type') == 'epic' or bead['id'] in requests or not free(bead)
                or not within(bead, scope) or not blockers):
            continue
        if all(name in requests and free(requests[name]) for name in blockers):
            kept.append((bead, blockers))
    kept.sort(key=lambda item: (item[0].get('priority', 4), item[0]['id']))
    return kept


def dispatch_counts(now=None, directory=None):
    """Count recent worker dispatches per Bead from the flow state, or {} when it cannot be read.

    `flow_report.py` records each subagent with its agent type and the Bead ids in its description.
    Only `kuluu-worker` subagents from the last DISPATCH_WINDOW_DAYS count, so a count resets when its
    workers age out. Reviewers and other subagents that name a Bead are not dispatches of it.
    """
    try:
        import time
        if directory is None:
            import flow_report
            directory = flow_report.flow_dir()
        since = (time.time() if now is None else now) - DISPATCH_WINDOW_DAYS * 86400
        counts = collections.Counter()
        for path in Path(directory).glob('*.state.json'):
            try:
                workers = (json.loads(path.read_text()).get('agents') or {}).values()
                for worker in workers:
                    if worker.get('type') == WORKER_TYPE and worker.get('at', 0) >= since:
                        counts.update(set(worker.get('ids') or []))
            except (OSError, ValueError, AttributeError, TypeError):
                continue
        return counts
    except Exception:  # A failed read must not change a batch pick.
        return collections.Counter()


def landed_beads(root=ROOT):
    """The Beads named by a `Bead:` line of a commit on `main` in the window, or an empty set when Git cannot say."""
    try:
        log = subprocess.run(['git', 'log', 'main', f'--since={DISPATCH_WINDOW_DAYS}.days', '--format=%b'],
                             capture_output=True, text=True, cwd=root, timeout=20)
        return set(scorecard.BEAD_LINE.findall(log.stdout)) if log.returncode == 0 else set()
    except (OSError, subprocess.SubprocessError):
        return set()


def split_held(kept, counts, landed=()):
    """Split Beads into (free, held).

    A held Bead had DISPATCH_LIMIT workers in the window, no commit on `main` in the window, and no question label.
    A landed commit is the nearest available sign of progress; it does not prove a verified fix.
    """
    free, held = [], []
    for bead in kept:
        total = counts.get(bead['id'].rsplit('-', 1)[-1], 0)
        if (total >= DISPATCH_LIMIT and bead['id'] not in landed
                and QUESTION_LABEL not in (bead.get('labels') or [])):
            held.append((bead, total))
        else:
            free.append(bead)
    return free, held


def candidates(ready, mode, actor, scope=''):
    """Keep the ready Beads this mode can take: no epics, lock bundles, or their members, none held by another actor, in scope."""
    kept = []
    owner = bundle_of(ready)
    for bead in ready:
        if is_bundle(bead) or bead['id'] in owner:
            continue
        if bead.get('issue_type') == 'epic' or (mode == 'survey' and not is_request(bead)):
            continue
        if bead.get('assignee') and bead.get('assignee') != actor:
            continue
        if within(bead, scope):
            kept.append(bead)
    return kept


def busy_parents(records, actor='', live=None):
    """Return each parent with a child that another session holds, with the holders.

    A claim of this actor or of its workers (`<actor>-...`) does not count, and neither does a stale claim.
    """
    busy = collections.defaultdict(set)
    for record in records.values():
        holder = record.get('assignee') or ''
        if actor and holder.startswith(actor + '-'):
            continue
        if census_wait.claim_state(record, actor, live) == 'held' and parent_of(record):
            busy[parent_of(record)].add(holder)
    return dict(busy)


def batches(beads, unsettled, busy=()):
    """Group Beads by parent and order the groups.

    Free groups come before groups in `busy`. In each set, groups with unsettled rows come first, and the Beads
    that have no parent come last among groups that are otherwise equal.
    """
    groups = collections.defaultdict(list)
    for bead in beads:
        groups[parent_of(bead)].append(bead)

    def group_key(item):
        parent, members = item
        owners = [b for b in members if unsettled[b['id']]]
        return (parent in busy, not owners, not parent, min(b.get('priority', 4) for b in owners or members),
                -sum(unsettled[b['id']] for b in owners), -len(members), parent)

    def bead_key(bead):
        return not unsettled[bead['id']], bead.get('priority', 4), -unsettled[bead['id']], bead['id']

    return [(parent, sorted(members, key=bead_key)) for parent, members in sorted(groups.items(), key=group_key)]


def provider_rank(gap):
    triage = gap.get('triage') if isinstance(gap.get('triage'), dict) else {}
    provider = str(triage.get('provider') or '').split(maxsplit=1)
    provider = provider[0] if provider else ''
    if provider == 'no-provider':
        return len(PROVIDER_ORDER) + 1
    return PROVIDER_ORDER.index(provider) if provider in PROVIDER_ORDER else len(PROVIDER_ORDER)


def gap_priority(gap):
    """Read the priority as a number. The register holds integers; `P3` is accepted for older entries."""
    try:
        return int(str(gap.get('priority')).lstrip('Pp'))
    except (TypeError, ValueError):
        return 4


def waiting(gap, states):
    """Return the Bead a gap waits for, or '' when it names none or that Bead is closed."""
    needs = gap.get('needs')
    return needs if isinstance(needs, str) and needs and states.get(needs) != 'closed' else ''


def held_by_other(gap, records, actor, live=None):
    """Return the actor that holds the gap's owning Bead with a live claim, or ''. See census_wait.claim_state."""
    record = records.get(str(gap.get('owner_bead') or '')) or {}
    return record.get('assignee') or '' if census_wait.claim_state(record, actor, live) == 'held' else ''


def closure_rank(gap):
    """Order gaps by nearness to closure: 0 a residual branch, 1 any other gap."""
    return 0 if gap.get('residual_of') else 1


def gap_tag(gap, records=None):
    """Tag a residual branch, and a gap whose owner is closed: an unmerged branch may already score it."""
    owner = (records or {}).get(str(gap.get('owner_bead') or '')) or {}
    return ('[owner closed] ' if owner.get('status') == 'closed' else '') + ('[residual] ' if gap.get('residual_of') else '')


def bundle_tag(gap):
    """Tag a gap that a lock bundle's fixture serves, so a worker runs it on a local server."""
    return f"[{gap['bundle'].replace('kuluu-next-', '')}] " if isinstance(gap.get('bundle'), str) else ''


def scoped_gaps(gaps, scope=''):
    return [gap for gap in scorecard.open_gaps(gaps) if within({'id': str(gap.get('owner_bead') or '')}, scope)]


def charted_riders(gaps, scope=''):
    """Count the charted gaps per fixture group, most first. They justify no launch, but a running one can pair them.

    A gap that needs a Kuluu fix is left out: a trial before the fix only repeats the chart's verdict.
    """
    counts = collections.Counter(scorecard.fixture_group(gap) for gap in scorecard.charted_gaps(gaps)
                                 if gap.get('chart_kuluu') not in scorecard.CHART_FIX_FIRST
                                 and within({'id': str(gap.get('owner_bead') or '')}, scope))
    return sorted(counts.items(), key=lambda item: (-item[1], item[0]))


def split_gaps(gaps, scope='', records=None, actor='', live=None):
    """Split open gaps in scope into (reachable, waiting, held).

    `waiting` gaps name an open Bead in `needs`. `held` gaps have an owning Bead that another actor holds.
    """
    records = records or {}
    states = {name: record.get('status') for name, record in records.items()}
    reachable, blocked, held = [], [], []
    for gap in scoped_gaps(gaps, scope):
        if waiting(gap, states):
            blocked.append(gap)
        elif held_by_other(gap, records, actor, live):
            held.append(gap)
        else:
            reachable.append(gap)
    return reachable, blocked, held


def gap_batches(gaps):
    """Group gaps by fixture group and order the groups for survey work. Pass reachable gaps from `split_gaps`."""
    groups = collections.defaultdict(list)
    for gap in gaps:
        groups[scorecard.fixture_group(gap)].append(gap)

    def gap_key(gap):
        return gap_priority(gap), closure_rank(gap), provider_rank(gap), gap['family'], gap['scenario']

    def group_key(item):
        name, members = item
        return (min(gap_priority(g) for g in members), min(closure_rank(g) for g in members),
                min(provider_rank(g) for g in members), -len(members), name)

    return [(name, sorted(members, key=gap_key)) for name, members in sorted(groups.items(), key=group_key)]


def needed_resources(gaps, scope='', states=None):
    """List (Bead id, gaps that wait for it), most gaps first. One resource can unblock several gaps."""
    states = states or {}
    waiters = collections.defaultdict(list)
    for gap in scoped_gaps(gaps, scope):
        if waiting(gap, states):
            waiters[waiting(gap, states)].append(gap)
    return sorted(waiters.items(), key=lambda item: (-len(item[1]), item[0]))


def implementation_blockers(gaps, records, scope=''):
    """Rank open implementation Beads by the open census gaps that name them in `needs`, most gaps first."""
    states = {name: record.get('status') for name, record in records.items()}
    mine = [gap for gap in scoped_gaps(gaps, scope) if waiting(gap, states)]
    return census_wait.blocker_ranking(mine, records, 'implementation', census_wait.load_bundles(ROOT))


def pinned_reference():
    """Return the reference commit that HEAD pins, or '' when it cannot be read."""
    result = subprocess.run(['git', 'ls-tree', 'HEAD', REFERENCE_PATH], capture_output=True, text=True, cwd=ROOT)
    fields = result.stdout.split()
    return fields[2] if len(fields) > 2 else ''


def survey_triggers(rows, gaps, records, audit, pin, actor='', live=None):
    """List (count, label, command) for each gate that only a survey run can clear.

    Re-trials, landed Kuluu checks, and survey requests are absent: implement mode owns them.
    A gap that waits for a Kuluu change is absent for the same reason.
    A behaviour Bead with no open row or gap counts until it gets one, closes, or carries the `no-parity-row` label.
    """
    states = {name: record.get('status') for name, record in records.items()}
    reachable, blocked, _ = split_gaps(gaps, '', records, actor, live)
    tools = [gap for gap in blocked
             if census_wait.bead_class(records.get(waiting(gap, states)) or {}) == 'survey resource']
    totals = dict(scorecard.summarize({'rows': rows}))['TOTAL']
    recorded = (audit.get('identity') or {}).get('reference_commit') or ''
    census = 'python3 scripts/parity_scorecard.py --check-census --summary'
    return [
        (len(reachable), 'reachable open census gaps', 'python3 scripts/next_batch.py --mode survey'),
        (len(tools), 'open census gaps that wait for a survey tool or fixture', 'python3 scripts/next_batch.py --mode survey'),
        (totals['unverified'], 'unverified scorecard rows', census),
        (totals['undecided'], 'rows with an undecided reason class', census),
        (handoff_audit.audit(rows, records)['rows_fail'], 'needs-fix rows that fail the handoff contract',
         'python3 scripts/handoff_audit.py'),
        (len(census_audit_gates.unwitnessed_names(audit)), 'layout names with no reference witness',
         'python3 scripts/census_audit_gates.py --gate layouts'),
        (len(census_audit_gates.gate6(census_audit_gates.Register(gaps), audit)[census_audit_gates.REREAD]),
         'audit candidates to read again', 'python3 scripts/census_audit_gates.py --gate 6'),
        (int(bool(pin and recorded and pin != recorded)), 'reference pin newer than the discovery audit',
         'docs/feature-census.md, discovery audit'),
        (len(bead_coverage.untracked(list(records.values()), rows, gaps, actor, live)),
         'behaviour Beads with no open row or gap', 'python3 scripts/bead_coverage.py --list behaviour'),
    ]


def print_survey_due(triggers):
    """Print the trigger block and return True when a survey run is due."""
    due = [item for item in triggers if item[0]]
    if due:
        print(f'Survey due: yes, {len(due)} of {len(triggers)} triggers. Work only the triggers above 0.')
    else:
        print('Survey due: no. No gate needs a survey run; a survey goal is done. '
              'Implement mode owns re-trials, landed Kuluu checks, and survey requests.')
    for count, label, command in triggers:
        print(f'  {count:5}  {label:56} {command}')
    return bool(due)


def capacity_line():
    """Describe free paired slots in one line, so a session does not run host_capacity.py to choose a batch."""
    try:
        import host_capacity
        slots = host_capacity.paired_slots(host_capacity.measure())
    except Exception as error:  # the capacity gate must never hide the work list
        return f'Capacity: not read ({type(error).__name__}); run python3 scripts/host_capacity.py'
    return f'Capacity: {slots} free paired slots on this host (detail: python3 scripts/host_capacity.py)'


def scorecard_line(rows, states):
    """Give the scorecard totals that sessions copy into reports, in the SUMMARY wording of parity_scorecard.py."""
    totals = dict(scorecard.summarize({'rows': rows}))['TOTAL']
    queue, _ = scorecard.retrial_queue(rows, states)
    return (f"Scorecard: {len(rows)} rows; matched {totals['matched']}, intentional {totals['intentional']}, "
            f"different {totals['different']}, missing {totals['missing']}, unverified {totals['unverified']}; "
            f"undecided reason class {totals['undecided']}; re-trial queue {len(queue)}")


def print_ownerless(rows, states, limit):
    """List the unsettled rows that no ready Bead brings up: a closed owner, an owner not in the tracker, or none."""
    queue, unknown = scorecard.retrial_queue(rows, states)
    bare = [row for row in rows if not row.get('bead') and scorecard.is_open(row)]
    stray = queue + unknown + bare
    if not stray:
        return
    print(f'Unsettled rows without an open owner: {len(stray)}. Re-trial each row, or reopen its Bead '
          'or give the row an open one; do not leave it here.')
    for row in stray[:limit]:
        print(f"  {row.get('bead') or '(no Bead)':24} {row['status']:10} {row['family']}: {row['scenario'][:80]}")
    if len(stray) > limit:
        print(f'  ... {len(stray) - limit} more: python3 scripts/parity_scorecard.py --check-beads')


def unsettled_rows(rows):
    return collections.Counter(
        row['bead'] for row in rows
        if row.get('bead') and scorecard.is_open(row))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('--mode', choices=['implement', 'survey'], default='implement')
    parser.add_argument('--parent', default='', help='Limit both lists to this Bead and its descendants.')
    parser.add_argument('--batches', type=int, default=3, help='Groups to print (default 3).')
    parser.add_argument('--limit', type=int, default=8, help='Beads to print per group (default 8).')
    parser.add_argument('--all-bundles', action='store_true',
                        help='Also list lock bundles that no open, unblocked census gap names.')
    parser.add_argument('--due', action='store_true',
                        help=f'Print only the Survey due block; exit {SURVEY_DUE_EXIT} when a survey run is due.')
    args = parser.parse_args(argv)
    actor = os.environ.get('BEADS_ACTOR', '')
    if args.due:
        rows = scorecard_store.load_rows(root=ROOT)
        triggers = survey_triggers(rows, census_gaps_store.load_gaps(root=ROOT), scorecard.bead_records(),
                                   json.loads(census_audit_gates.AUDIT.read_text()), pinned_reference(),
                                   actor, census_wait.live_lease_owners())
        return SURVEY_DUE_EXIT if print_survey_due(triggers) else 0
    revision = subprocess.run(['git', 'rev-parse', '--short', 'HEAD'], capture_output=True, text=True, cwd=ROOT)
    stamp = datetime.now(timezone.utc).strftime('%Y-%m-%d %H:%M UTC')
    print(f"next_batch {args.mode} at {stamp}, HEAD {revision.stdout.strip() or '?'}: "
          'a snapshot; rerun it before you state that nothing is reachable')

    rows = scorecard_store.load_rows(root=ROOT)
    unsettled = unsettled_rows(rows)
    records = scorecard.bead_records()
    print(scorecard_line(rows, {name: record.get('status') for name, record in records.items()}))
    print(capacity_line())
    if args.mode == 'survey':
        print_survey_due(survey_triggers(rows, census_gaps_store.load_gaps(root=ROOT), records,
                                         json.loads(census_audit_gates.AUDIT.read_text()), pinned_reference(),
                                         actor, census_wait.live_lease_owners()))

    if args.mode == 'implement':
        cited = scorecard.cited_beads()
        landed = [item for item in scorecard.landed_queue(cited, records, rows, scorecard.commit_dates(cited))
                  if within(item, args.parent)]
        free = [item for item in landed if item['assignee'] in ('', actor)]
        line = scorecard.landed_line(landed)
        print(f'{line[0].upper()}{line[1:]}; {len(landed) - len(free)} held by other sessions')
        check, triage = scorecard.split_landed(free)
        for label, items in (('Check and score', check),
                             ('Triage: check what remains, then close, note why it stays open, or file its row', triage)):
            if items:
                print(f'  {label}: {len(items)} Beads')
            for item in items[:args.limit]:
                print(f"  {item['id']:24} {item['commit']:9} rows {item['rows']:2}  {item['title'][:70]}")
                for line in recorded_check(records.get(item['id'])):
                    print(f'      {line}')
            if len(items) > args.limit:
                print(f'  ... {len(items) - args.limit} more: python3 scripts/parity_scorecard.py --check-beads')

    if args.mode == 'implement' and not args.parent:
        print_ownerless(rows, {name: record.get('status') for name, record in records.items()}, args.limit)

    if args.mode == 'implement':
        gaps = census_gaps_store.load_gaps(root=ROOT)
        ranking = implementation_blockers(gaps, records, args.parent)
        opened = sum(len(members) for _, members in ranking)
        print(f'Census gaps blocked by implementation: {opened} gaps behind {len(ranking)} open Beads (most gaps first)')
        for name, members in ranking[:args.limit]:
            record = records.get(name) or {}
            holder = record.get('assignee') or ''
            note = f" held by {holder}" if holder and holder != actor else ''
            print(f"  {name:24} opens {len(members):2} gaps  P{record.get('priority', '?')} "
                  f"{record.get('status', '?'):11}{note}  {record.get('title', '')[:56]}")
        if len(ranking) > args.limit:
            print(f'  ... {len(ranking) - args.limit} more: next_batch.py --mode implement --limit {len(ranking)}')

    if args.mode == 'implement':
        pending = self_observable(blocked_beads(), open_survey_requests(), actor, args.parent)
        print(f'Waiting only on survey requests: {len(pending)} Beads. Claim the request, collect the evidence '
              'yourself (reference-researcher worker), close it, then implement. Do not wait for survey.')
        for bead, blockers in pending[:args.limit]:
            print(f"  P{bead.get('priority', '?')} {bead['id']:24} needs {', '.join(blockers)[:40]:40}  {bead['title'][:50]}")
        if len(pending) > args.limit:
            print(f'  ... {len(pending) - args.limit} more: next_batch.py --mode implement --limit {len(pending)}')

    ready = ready_beads()
    kept = candidates(ready, args.mode, actor, args.parent)
    held = []
    if args.mode == 'implement':
        counts = dispatch_counts()
        kept, held = split_held(kept, counts, landed_beads() if counts else ())
    busy = busy_parents(records, actor, census_wait.live_lease_owners())
    grouped = batches(kept, unsettled, busy)
    shared = sum(1 for parent, _ in grouped if parent in busy)
    owners = sum(1 for bead in kept if unsettled[bead['id']])
    print(f'Ready for {args.mode}: {len(kept)} Beads in {len(grouped)} groups, {owners} own unsettled rows and come first; '
          f'{shared} groups have a Bead that another session holds and come last')
    for parent, members in grouped[:args.batches]:
        total = sum(unsettled[b['id']] for b in members)
        note = f"; another session works here ({', '.join(sorted(busy[parent]))})" if parent in busy else ''
        print(f"Batch {parent or '(no parent)'}: {len(members)} ready, {total} unsettled rows{note}")
        for bead in members[:args.limit]:
            print(f"  P{bead.get('priority', '?')} {bead['id']:24} rows {unsettled[bead['id']]:2}  {shown_title(bead)[:70]}")
        if len(members) > args.limit:
            print(f'  ... {len(members) - args.limit} more: bd ready --parent {parent}')

    if held:
        print(f'Held: {len(held)} Beads had {DISPATCH_LIMIT} or more workers in {DISPATCH_WINDOW_DAYS} days and no commit on main; '
              f'needs one measurable question. Record the cause, then `bd update <id> --add-label {QUESTION_LABEL}` '
              'to dispatch a question-only worker; remove the label after it.')
        for bead, total in held[:args.limit]:
            print(f"  P{bead.get('priority', '?')} {bead['id']:24} {total} dispatches  {shown_title(bead)[:60]}")

    # Either mode runs lock bundles; each takes its own local server.
    registry = census_wait.load_bundles(ROOT)
    finished = {name for name, entry in registry.items() if entry.get('acceptance_met')}
    bundles = lock_bundles(ready, actor, args.parent, finished)
    gaps = census_gaps_store.load_gaps(root=ROOT)
    live = census_wait.live_lease_owners()
    open_for = bundle_gap_counts(gaps, records, registry, actor, live)
    idle = [b for b, _ in bundles if not open_for[b['id']]]
    if not args.all_bundles:
        bundles = [(b, members) for b, members in bundles if open_for[b['id']]]
    bundles.sort(key=lambda pair: (pair[0].get('priority', 4), -open_for[pair[0]['id']], pair[0]['id']))
    holder = lock_text(lock_state()) if bundles else 'not checked'
    print(f'Lock bundles: {len(bundles)} ready; run each on its own local server '
          f'(synthetic_provider.py local any lock acquire); fallback {LOCK_RESOURCE} ({holder})')
    for bundle, scenarios in bundles[:args.batches]:
        print(f"Bundle {bundle['id']}: {open_for[bundle['id']]} open gaps, {len(scenarios)} ready member Beads, one hold")
        print(f"  P{bundle.get('priority', '?')} {bundle['title'][:80]}")
        for bead in scenarios[:args.limit]:
            print(f"    P{bead.get('priority', '?')} {bead['id']:24} {bead['title'][:70]}")
        if len(scenarios) > args.limit:
            print(f"    ... {len(scenarios) - args.limit} more: bd children {bundle['id']}")
    if idle and not args.all_bundles:
        print(f'  {len(idle)} ready bundles have no open, unblocked gap: check acceptance and close them, '
              'or list them with --all-bundles')
    if len(bundles) > args.batches:
        print(f'... {len(bundles) - args.batches} more bundles: next_batch.py --mode {args.mode} --batches {len(bundles)}')
    done = finished_bundles(ready, finished, args.parent)
    if done:
        print(f'Finished bundles still open: {len(done)}, hiding {sum(count for _, count in done)} ready Beads '
              'from the groups. Close each one; a new leg needs a new Bead.')
        for bundle, count in done:
            print(f"  {bundle['id']:24} hides {count:2}  {bundle['title'][:70]}")

    if args.mode == 'survey':
        states = {name: record.get('status') for name, record in records.items()}
        resources = needed_resources(gaps, args.parent, states)
        concrete = [(name, members) for name, members in resources if not is_bundle(records.get(name) or {})]
        print(f'Resources that open gaps wait for: {len(concrete)} open Beads. '
              'Build harness tools and fixtures with non-client workers; implementation Beads go to an implement session.')
        for name, members in concrete[:args.limit]:
            record = records.get(name) or {}
            tag = {'implementation': '[impl] ', 'survey resource': '[tool] '}.get(
                census_wait.bead_class(record) if record else '', '')
            if name.startswith(census_wait.UNKNOWN):
                tag = '[unknown] '
            print(f"  {name:24} unblocks {len(members):2}  {tag}{record.get('title', '')[:60]}")
        if len(concrete) > args.limit:
            print(f'  ... {len(concrete) - args.limit} more: next_batch.py --mode survey --limit {len(concrete)}')
        reachable, blocked, held = split_gaps(gaps, args.parent, records, actor, live)
        stale = [gap for gap in reachable
                 if census_wait.claim_state(records.get(str(gap.get('owner_bead') or '')), actor, live) == 'stale']
        grouped = gap_batches(reachable)
        bundled = [gap for gap in blocked if is_bundle(records.get(waiting(gap, states)) or {})]
        unknown = [gap for gap in blocked if waiting(gap, states).startswith(census_wait.UNKNOWN)]
        print(f'Reachable open census gaps: {len(reachable)} in {len(grouped)} fixture groups; '
              f'{len(blocked) - len(bundled) - len(unknown)} wait for a Bead above, '
              f'{len(unknown)} have an unknown blocker, '
              f'{len(held)} have an owning Bead that another session holds')
        if stale:
            print(f'  {len(stale)} reachable gaps have a stale owner claim (expired, no live lease). '
                  'Reclaim it: bd update <id> --status open --assignee "" --force, and comment why.')
        if unknown:
            print(f'  Unknown blockers: {len(unknown)} gaps ran in a bundle leg and the blocker is not identified. '
                  'Diagnose from the gap state and file the blocker Bead; do not send the bundle again.')
        if bundled:
            print(f'  {len(bundled)} gaps name a lock bundle in needs and no concrete blocker. '
                  'Record the real blocker (python3 scripts/parity_scorecard.py --check-census lists them); '
                  'do not dispatch from the bundle alone.')
        print('  Give each paired worker one group on a proven fixture. '
              '(totals: python3 scripts/parity_scorecard.py --check-census --summary)')
        for name, members in grouped[:args.batches]:
            providers = collections.Counter(
                str((g.get('triage') or {}).get('provider') or 'unknown').split()[0] for g in members)
            print(f"Gap group {name}: {len(members)} reachable; "
                  + ', '.join(f'{p} {n}' for p, n in providers.most_common()))
            for gap in members[:args.limit]:
                label = f"{gap['family']}: {gap['scenario']}"
                print(f"  P{gap_priority(gap)} {str(gap.get('owner_bead')):24} {gap_tag(gap, records)}{bundle_tag(gap)}{label[:80]}")
            if len(members) > args.limit:
                print(f'  ... {len(members) - args.limit} more: next_batch.py --mode survey --limit {len(members)}')
        riders = charted_riders(gaps, args.parent)
        if riders:
            print('Charted gaps to pair when a launch already has the fixture (no Kuluu fix is due first): '
                  + ', '.join(f'{name} {count}' for name, count in riders))
        if len(grouped) > args.batches:
            print(f'... {len(grouped) - args.batches} more gap groups: next_batch.py --mode survey --batches {len(grouped)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
