#!/usr/bin/env python3
"""Classify what each open census gap waits for, and check that its `needs` names a real blocker.

Classes, from the Bead that `needs` names:
  reachable         no blocker, or the named Bead is closed, and nobody else holds the owning Bead
  held              reachable, but another actor holds the owning Bead with a live claim
  lock bundle       the gap names a `bundle` that is still open, or (older entries) `needs` is a lock bundle
  survey resource   a harness, provider, fixture or driver Bead that survey workers build
  implementation    a bug, feature or `implement` Bead: Kuluu behaviour that must change first
  unknown blocker   `needs` is `unknown-blocker:<bundle>`: a leg ran and the blocker is not identified
  other             any other open Bead

A lock bundle is a finite batch. Its members are fixed in docs/feature-census-bundles.json,
and it closes when its acceptance holds. A new leg needs a new Bead, not a new bundle send.
A gap names its bundle in `bundle`. That field never blocks. `needs` names the real blocker.

A claim is stale when its assignee holds no live lease in scripts/lease.py, and its Beads lease has expired.
A claim with no Beads lease is stale after STALE_HOURS without an update, as backlog_hygiene.py decides.
A stale claim does not hold a gap: the gap counts as reachable, and the claim can be reclaimed.
next_batch.py and parity_scorecard.py both classify through `wait_class`, so their counts agree.

  python3 scripts/census_wait.py            print the warnings for the current register
"""
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
BUNDLES_FILE = 'docs/feature-census-bundles.json'
BUNDLE_LABEL = 'lock-bundle'
UNKNOWN = 'unknown-blocker:'
CLASSES = ('reachable', 'held', 'lock bundle', 'survey resource', 'implementation', 'unknown blocker', 'other')
RESOURCE_LABELS = {'harness', 'synthetic-provider', 'lock-fixture', 'fixture', 'infra', 'trial-server', 'survey-resource'}
IMPLEMENT_LABELS = {'implement', 'needs-fix'}
IMPLEMENT_TYPES = {'bug', 'feature'}
RESOURCE_TITLE = re.compile(
    r'^(kuluu |reference )?(harness|provider|fixture|synthetic|lock-server|add text entry|build the)\b|control port', re.I)
MAX_RESIDUAL_DEPTH = 2
STALE_HOURS = 36  # backlog_hygiene.py --stale-hours default


def load_bundles(root=None):
    """Return {bundle id: entry} from the bundle register, or {} when the file is absent."""
    path = Path(root or ROOT) / BUNDLES_FILE
    if not path.exists():
        return {}
    return json.loads(path.read_text(encoding='utf-8')).get('bundles', {})


def is_bundle(record):
    return BUNDLE_LABEL in ((record or {}).get('labels') or [])


def bead_class(record):
    """Return the wait class of an open Bead record: lock bundle, implementation, survey resource or other."""
    labels = set(record.get('labels') or [])
    if BUNDLE_LABEL in labels:
        return 'lock bundle'
    title = bool(RESOURCE_TITLE.search(record.get('title') or ''))
    if 'harness' in labels or title:
        return 'survey resource'
    if labels & IMPLEMENT_LABELS or record.get('issue_type') in IMPLEMENT_TYPES:
        return 'implementation'
    if labels & RESOURCE_LABELS or record.get('issue_type') == 'chore':
        return 'survey resource'
    return 'other'


def blocker_of(gap):
    """Return the Bead id or `unknown-blocker:<bundle>` that a gap names in `needs`, or ''."""
    needs = gap.get('needs')
    return needs if isinstance(needs, str) else ''


def bundle_open(name, records, bundles):
    """Report whether a bundle can still take a hold: open, and its acceptance not yet met."""
    if (records.get(name) or {}).get('status') in (None, 'closed'):
        return False
    return not (bundles.get(name) or {}).get('acceptance_met')


def live_lease_owners():
    """Return the owners of live leases in scripts/lease.py, or None when the store cannot be read."""
    try:
        sys.path.insert(0, str(ROOT / 'scripts'))
        import lease
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            return {item.get('owner') for item in state.values()}
    except Exception:  # an unreadable store must not hide claims as stale
        return None


def claim_state(record, actor='', live=None, now=None):
    """Return `free`, `mine`, `stale`, or `held` for a Bead record's claim.

    `live` is the set of live lease owners; None means unknown, and then no claim counts as stale.
    """
    holder = (record or {}).get('assignee') or ''
    if (record or {}).get('status') != 'in_progress' or not holder:
        return 'free'
    if holder == actor:
        return 'mine'
    if live is None or holder in live:
        return 'held'
    now = now or datetime.now(timezone.utc)
    expires = record.get('lease_expires_at')
    if expires:
        return 'stale' if parse_time(expires) < now else 'held'
    updated = record.get('updated_at')
    if updated and (now - parse_time(updated)).total_seconds() > STALE_HOURS * 3600:
        return 'stale'
    return 'held'


def parse_time(text):
    return datetime.fromisoformat(text.replace('Z', '+00:00'))


def wait_class(gap, records, bundles=None, actor='', live=None):
    """Return the wait class of an open gap. `actor` and `live` decide whether its owner claim holds it."""
    bundles = bundles or {}
    needs = blocker_of(gap)
    if needs.startswith(UNKNOWN):
        return 'unknown blocker'
    record = records.get(needs)
    if needs and (record is None or record.get('status') != 'closed'):
        return bead_class(record or {})
    bundle = gap.get('bundle')
    if isinstance(bundle, str) and bundle_open(bundle, records, bundles):
        return 'lock bundle'
    owner = records.get(str(gap.get('owner_bead') or ''))
    if claim_state(owner, actor, live) == 'held':
        return 'held'
    return 'reachable'


def wait_counts(gaps, records, bundles=None, actor='', live=None):
    counts = dict.fromkeys(CLASSES, 0)
    for gap in gaps:
        counts[wait_class(gap, records, bundles, actor, live)] += 1
    return counts


def blocker_ranking(gaps, records, klass, bundles=None):
    """List (Bead id, gaps it opens) for open Beads of one wait class, most gaps first."""
    opened = {}
    for gap in gaps:
        needs = blocker_of(gap)
        if needs and wait_class(gap, records, bundles) == klass and not needs.startswith(UNKNOWN):
            opened.setdefault(needs, []).append(gap)
    return sorted(opened.items(), key=lambda item: (-len(item[1]), item[0]))


def residual_depth(gap, by_key):
    """Count the `residual_of` links from a gap up to its root; a loop stops the count."""
    depth, seen = 0, set()
    while gap and gap.get('residual_of') and gap['residual_of'] not in seen:
        seen.add(gap['residual_of'])
        depth += 1
        gap = by_key.get(gap['residual_of'])
    return depth


def census_warnings(all_gaps, open_gaps, records, bundles=None):
    """Return advisory lines about open gaps: weak blockers, finished bundles and residual sprawl.

    These are warnings, not errors, so a survey that still writes the older style is not blocked.
    """
    bundles = bundles or {}
    by_key = {f"{g['family']}: {g['scenario']}": g for g in all_gaps if g.get('family') and g.get('scenario')}
    lines = []
    for gap in open_gaps:
        name = f"{gap['family']}: {gap['scenario']}"
        needs = blocker_of(gap)
        record = records.get(needs)
        if needs and needs == gap.get('owner_bead'):
            lines.append(f'{name}: needs names the gap\'s own owner Bead {needs}; remove it or name the real blocker')
        if needs and is_bundle(record) and (record or {}).get('status') != 'closed':
            met = (bundles.get(needs) or {}).get('acceptance_met')
            if met:
                lines.append(f'{name}: needs names lock bundle {needs}, whose acceptance is met ({met}); '
                             'close the bundle and name the real blocker')
            else:
                lines.append(f'{name}: needs names lock bundle {needs}, not a blocker; name the member Bead, '
                             f'harness or fixture Bead, or {UNKNOWN}{needs}')
        parent = by_key.get(gap.get('residual_of') or '')
        if parent is not None and needs and needs == blocker_of(parent):
            lines.append(f'{name}: residual repeats the blocker {needs} of its parent; update the parent state instead')
        depth = residual_depth(gap, by_key)
        if depth > MAX_RESIDUAL_DEPTH:
            lines.append(f'{name}: residual chain is {depth} deep (limit {MAX_RESIDUAL_DEPTH}); '
                         'fold the branch into the parent state unless it is reachable now with a new blocker')
    return lines


def dangling_residual_warnings(all_gaps):
    """Return one line per gap whose `residual_of` names no gap, by `family: scenario` or bare scenario."""
    keys = {f"{g['family']}: {g['scenario']}" for g in all_gaps if g.get('family') and g.get('scenario')}
    bare = {g['scenario'] for g in all_gaps if g.get('scenario')}
    return [f"{g['family']}: {g['scenario']}: residual_of {g['residual_of']!r} names no gap; relink it to the "
            'renamed parent or clear it' for g in all_gaps
            if g.get('family') and g.get('scenario') and g.get('residual_of')
            and g['residual_of'] not in keys and g['residual_of'] not in bare]


def period_counts(now, then):
    """Return (scored, split) counts between two gap lists.

    scored: gaps resolved now that were not resolved then. split: residual gaps that did not exist then.
    A gap is resolved when its state starts with scored, alias or excluded.
    """
    def resolved(gap):
        words = str(gap.get('state') or '').split(maxsplit=1)
        return bool(words) and words[0].rstrip(':;') in ('scored', 'alias', 'excluded')

    before = {f"{g['family']}: {g['scenario']}": g for g in then if g.get('family') and g.get('scenario')}
    scored = split = 0
    for gap in now:
        if not (gap.get('family') and gap.get('scenario')):
            continue
        old = before.get(f"{gap['family']}: {gap['scenario']}")
        if resolved(gap) and not (old and resolved(old)):
            scored += 1
        if old is None and gap.get('residual_of'):
            split += 1
    return scored, split


def main():
    import census_gaps_store
    import parity_scorecard
    gaps = census_gaps_store.load_gaps(root=ROOT)
    records = parity_scorecard.bead_records()
    open_list = parity_scorecard.open_gaps(gaps)
    for line in census_warnings(gaps, open_list, records, load_bundles()):
        print('WARN', line)
    return 0


if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    sys.exit(main())
