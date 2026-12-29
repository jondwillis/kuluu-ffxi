#!/usr/bin/env python3
"""Validate the sharded scorecard in docs/parity-scorecard/ and print parity and Bead coverage per family.

usage: parity_scorecard.py [--check-beads] [--check-census] [--check-trials] [--summary] [register.json]

The optional argument is a monolithic scorecard file or a shard directory. Loading goes through scorecard_store.

A row's status is the observation. Its reason_class is the decision about a difference.
A `different` row that is `intentional` is settled: it counts with matched rows, not as debt.
With --check-beads, count re-trials for unsettled rows whose owning Bead, or every fix Bead in their needs, is closed.
It also lists landed Beads: ones a commit cites that are still open and wait for their Kuluu check.
The summary then counts what each open row waits for, with the same classes as the dashboard.
With --check-trials, list matched rows whose paired trial ran on a build that lacks the newest client-source
commit of the row's Bead. Each is a WARN line to re-trial; it does not fail the check.
Only rows that went stale after the last automated review are listed. The review-ledger branch gives that time.
--trials-since REVISION_OR_DATE sets another start, and --all-trials lists every row. The summary counts all of them.
With --check-census, also check the census gap register next to the scorecard.
It reports per-feature coverage and requires every gap and audit candidate to carry its canonical feature ID.
Open census gaps are the remaining survey work, not register errors; they are counted by family and fixture group.
A `retail-only` gap waits for input that only a retail server can supply. It is counted apart and is not survey work.
A `charted` gap has its reference rule read from the pinned binary and data, and no trial. It is counted apart, is not
survey work, and is never matched. It counts as open again when the pinned game version changes.
The command exits nonzero while an ERROR or an open census gap remains.
The SUMMARY block at the end holds the authoritative totals. --summary prints only that block.
Its result line names the checks that ran, because a plain run checks the rows only.
"""
import argparse
import collections
import functools
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import census_gaps_store  # noqa: E402
import census_feature_ids  # noqa: E402
import census_wait  # noqa: E402
import review_ledger  # noqa: E402
import scorecard_store  # noqa: E402

STATUSES = {'matched', 'different', 'missing', 'unverified', 'excluded'}
REASON_CLASSES = {'needs-fix', 'intentional', 'undecided'}
INTENTS = {'remaster-presentation', 'port-addition', 'reference-defect'}
SCORECARD_PATH = scorecard_store.SHARD_DIR
BEAD_ID = re.compile(r'\bkuluu-next-[a-z0-9]+(?:\.[0-9]+)*')
# A `Bead:` line of a commit body. Git's `%(trailers)` misses the line when a blank line parts it from
# `Co-Authored-By:`, so the readers below match the line itself.
BEAD_LINE = re.compile(r'^Bead:[ \t]*(\S+)[ \t]*$', re.MULTILINE)


def settled(row):
    """Report whether the row needs no further work: matched, or different by decision."""
    return row.get('status') == 'matched' or (
        row.get('status') in ('different', 'missing') and row.get('reason_class') == 'intentional')


def is_open(row):
    """Report whether the row is in scope and needs work."""
    return not settled(row) and row.get('status') != 'excluded'


def shown_status(row):
    """Return the row status for reports, with a difference that is settled by decision as `intentional`."""
    return 'intentional' if settled(row) and row['status'] != 'matched' else row['status']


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
        family, scenario = row.get('family'), row.get('scenario')
        if family and isinstance(scenario, str) and scenario.startswith(f'{family}: '):
            errors.append(f"{where}: scenario repeats its family prefix; drop '{family}: ' and the key is "
                          f"'{family}: <scenario>'")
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
        if 'identity' not in row and not row.get('identity_pending'):
            errors.append(f'{where}: no evidence identity; set identity from the cited reference commit and game, '
                          'or name the re-trial Bead in identity_pending')
    return errors


def identity_mix(doc):
    """Count rows per evidence identity; rows without one count as unrecorded."""
    return collections.Counter(row.get('identity', 'unrecorded') for row in doc['rows'])


def bead_records():
    """Return every Bead by id."""
    result = subprocess.run(['bd', 'list', '--all', '--json', '--limit', '0'], capture_output=True, text=True)
    if result.returncode:
        sys.exit(f'bd list failed: {result.stderr.strip()}')
    return {bead['id']: bead for bead in json.loads(result.stdout)}


def bead_states():
    """Return the status of every Bead by id."""
    return {name: bead['status'] for name, bead in bead_records().items()}


def cited_beads(days=30):
    """Return the Bead ids that commits of the last `days` days cite, each with its newest commit.

    A commit cites a Bead in its subject or on a `Bead:` line of its body.
    `bd orphans` reports one Bead per commit. A commit can cite several, so this reads Git itself.
    """
    result = subprocess.run(['git', 'log', f'--since={days} days ago', '--pretty=%x01%h %s%x02%b%x02', '--name-only'],
                            capture_output=True, text=True)
    if result.returncode:
        sys.exit(f'git log failed: {result.stderr.strip()}')
    return cited_in(implementation_subjects(result.stdout))


def commit_entries(log):
    """Yield `(head, cited, files)` for each commit of a `git log --name-only` listing.

    The format is `%x01<head>%x02%b%x02`, where `head` is the hash and the subject. `cited` holds the ids on the
    body's `Bead:` lines, so prose that names another Bead cites nothing.
    """
    for entry in log.split('\x01')[1:]:
        head, body, names = entry.split('\x02')
        yield head.strip(), ' '.join(BEAD_LINE.findall(body)), [line for line in names.splitlines() if line]


def implementation_subjects(log):
    """Return a `<hash> <subject> <cited ids>` line for each commit that changes client source.

    `log` is `git log --pretty=%x01%h %s%x02%b%x02 --name-only` output. A commit that touches only the scorecard,
    docs, scripts, Beads or agent files changes no client behavior, so it does not make the Beads it cites landed.
    """
    return [f'{head} {cited}'.rstrip() for head, cited, files in commit_entries(log)
            if any(is_client_path(name) for name in files)]


CRATE_SOURCE = re.compile(r'^[\w.-]+/src/')


def is_client_path(name):
    """Report whether a path is client source: a workspace crate's `src/`, a shader or `vendor/`."""
    return bool(CRATE_SOURCE.match(name)) or name.endswith('.wesl') or name.startswith('vendor/')


def cited_in(subjects):
    """Map each Bead id in `<hash> <subject>` lines, newest first, to the first hash that cites it."""
    cited = {}
    for line in subjects:
        commit, _, subject = line.partition(' ')
        for name in BEAD_ID.findall(subject):
            cited.setdefault(name, commit)
    return cited


EVIDENCE_DATE = re.compile(r'(20\d\d)-(\d\d)-(\d\d)|(?<!\d)(20\d\d)(\d\d)(\d\d)(?!\d)')


def latest_evidence_date(rows, bead):
    """Return the newest `YYYY-MM-DD` date that the open rows of `bead` cite in evidence or reason, or ''."""
    found = []
    for row in rows:
        if row.get('bead') != bead or not is_open(row):
            continue
        for match in EVIDENCE_DATE.finditer(f"{row.get('evidence', '')} {row.get('reason', '')}"):
            year, month, day = (match.group(1, 2, 3) if match.group(1) else match.group(4, 5, 6))
            found.append(f'{year}-{month}-{day}')
    return max(found, default='')


def commit_dates(cited):
    """Map each cited abbreviated hash to its commit date as `YYYY-MM-DD`."""
    hashes = sorted(set(cited.values()))
    if not hashes:
        return {}
    result = subprocess.run(['git', 'log', '--no-walk', '--format=%h %cs', *hashes], capture_output=True, text=True)
    return dict(line.split() for line in result.stdout.splitlines() if line.strip())


LANDED_CHECK = re.compile(r'(20\d\d-\d\d-\d\d)([^\n]*?landed[ -]check[^\n]*)', re.IGNORECASE)


def checked_since(bead, commit, date):
    """Report whether the Bead's notes record a landed check that ran on a build holding `commit`.

    A check dated after the commit holds it. A check on the commit's own day holds it only when its line names the
    commit, because a later commit that day can postdate the check.
    """
    for day, line in LANDED_CHECK.findall((bead or {}).get('notes') or ''):
        if day > date or (day == date and commit in line):
            return True
    return False


def landed_queue(cited, records, rows, dates=None):
    """List the cited Beads that hold landed work, each with its count of rows to check.

    A commit that cites a Bead usually implements it. While the Bead stays open, its rows are
    not in the re-trial queue, so this list is where that work stays visible.
    An epic is cited by commits for its children and is left out.
    With `dates` (hash to commit date), a commit older than the newest evidence date of the
    Bead's unsettled rows is left out: a later check already ran on a build that holds it.
    A commit that a dated `landed check` note postdates is left out for the same reason. Such a Bead waits on its
    children, a dependency or a live trial, and its own notes carry that next check.
    A row in the re-trial queue is not counted here, so the two queues share no row.
    """
    waits = row_waits(rows, {name: bead.get('status') for name, bead in records.items()}, cited)
    to_check = collections.Counter(row['bead'] for row in rows if waits.get(id(row)) == 'check')
    queue = []
    for name, commit in cited.items():
        bead = records.get(name)
        if not bead or bead.get('issue_type') == 'epic' or bead.get('status') not in ('open', 'in_progress'):
            continue
        newest = latest_evidence_date(rows, name) if dates else ''
        if newest and dates.get(commit, '9999') < newest:
            continue
        if dates and checked_since(bead, commit, dates.get(commit, '9999')):
            continue
        queue.append({'id': name, 'status': bead['status'], 'assignee': bead.get('assignee') or '',
                      'commit': commit, 'title': bead.get('title', ''), 'rows': to_check[name]})
    return sorted(queue, key=lambda item: (-item['rows'], item['id']))


def retrial_queue(rows, states):
    """Split unsettled rows by owner: rows whose Bead is closed, and rows whose Bead is unknown.

    A closed owner means the implementation landed and the row waits for a paired re-trial.
    A row under an open owner, such as a family epic, also waits for one when it names fix Beads in `needs`
    and every one of them is closed.
    """
    queue, unknown = [], []
    for row in rows:
        if not is_open(row) or not row.get('bead'):
            continue
        state = states.get(row['bead'])
        needs = row.get('needs') or []
        if state is None:
            unknown.append(row)
        elif state == 'closed' or (needs and all(states.get(need) == 'closed' for need in needs)):
            queue.append(row)
    return queue, unknown


def split_landed(landed):
    """Split the landed queue into Beads with rows to check and Beads without one, which need triage."""
    return [item for item in landed if item['rows']], [item for item in landed if not item['rows']]


def landed_line(landed):
    """Summarize the landed queue in rows and Beads."""
    check, triage = split_landed(landed)
    return (f"landed, awaiting a Kuluu check: {sum(item['rows'] for item in check)} rows on {len(check)} open Beads; "
            f'{len(triage)} more landed Beads have no row to check')


# What each open row waits for, with the label that the dashboard shows.
ROW_WAITS = {'fix': 'waiting for a fix', 'ruling': 'waiting for a ruling', 'check': 'fix landed, to check',
             'retrial': 'awaiting re-trial', 'trial': 'never trialled'}


def row_waits(rows, states, landed):
    """Map the `id()` of each open row to its one `ROW_WAITS` class, so the classes add up to the open rows.

    `retrial`: its fix Beads are closed. `check`: its open Bead is in `landed`, the ids of the landed queue.
    `trial`: unverified, with no fix landed. `ruling`: its reason class is undecided. `fix`: Kuluu must change.
    """
    due = {id(row) for row in retrial_queue(rows, states)[0]}
    return {id(row): 'retrial' if id(row) in due else 'check' if row.get('bead') in landed
            else 'trial' if row['status'] == 'unverified' else 'ruling' if row.get('reason_class') == 'undecided'
            else 'fix'
            for row in rows if is_open(row)}


RESOLVED_GAP_STATES = ('scored', 'alias', 'excluded')
# The reference response needs server input that only a retail server can supply, and no synthetic input can stand in.
# Such a gap is not resolved and is not survey work. It reopens when a retail capture exists.
RETAIL_ONLY = 'retail-only'
# Static reading of the pinned game settled what the reference does, and no trial compared the clients.
# Such a gap is not survey work and is not resolved. A trial that reaches its fixture later turns it into `scored`.
CHARTED = 'charted'
CHART_KULUU = ('same', 'differs', 'missing', 'unknown')
# Kuluu needs a fix before a trial can match the gap, so a trial waits until the fix sets the verdict to `same`.
CHART_FIX_FIRST = ('differs', 'missing')
# The first word of a gap `state` names its disposition. Any other first word is a register defect and counts as open.
GAP_STATES = {
    'open': 'No paired trial yet. Needs survey work.',
    'partial': 'Some behaviour is paired; the rest still needs survey work. Counts as open.',
    'scored': 'A paired trial produced classified scorecard rows.',
    'alias': 'Covered by the scorecard rows of an equivalent feature, with one paired sample.',
    'excluded': 'Out of scope, with a reason.',
    RETAIL_ONLY: 'Needs server input that only a retail server supplies. Parked; not survey work.',
    CHARTED: 'Reference rule read statically, no trial. Not survey work and not matched.',
}
UNRECOGNIZED = 'unrecognized'


def gap_disposition(gap):
    """Return the first word of the gap state without closing punctuation, such as `open` or `scored`."""
    words = str(gap.get('state') or '').split(maxsplit=1)
    return words[0].rstrip(':;') if words else ''


def gap_kind(gap):
    """Return the disposition of a gap if it is a known state word, else `unrecognized`."""
    disposition = gap_disposition(gap)
    return disposition if disposition in GAP_STATES else UNRECOGNIZED


def unrecognized_warnings(gaps):
    return [f"{gap['family']}: {gap['scenario']}: state starts with {gap_disposition(gap)!r}, not one of "
            f"{', '.join(GAP_STATES)}; it counts as open" for gap in gaps
            if well_formed(gap) and gap_kind(gap) == UNRECOGNIZED]


def well_formed(gap):
    return isinstance(gap, dict) and bool(gap.get('family')) and bool(gap.get('scenario'))


def open_gaps(gaps):
    """Return the well-formed gaps that still need survey work: not resolved, retail-only or charted on this game."""
    return [gap for gap in gaps if well_formed(gap)
            and gap_disposition(gap) not in RESOLVED_GAP_STATES + (RETAIL_ONLY,) and not chart_is_current(gap)]


def retail_only_gaps(gaps):
    return [gap for gap in gaps if well_formed(gap) and gap_disposition(gap) == RETAIL_ONLY]


@functools.cache
def baseline_game():
    """Return the pinned game version, or None when the baseline file is unreadable."""
    try:
        return json.loads((census_wait.ROOT / 'reference/baseline.json').read_text())['game_version']
    except (OSError, ValueError, KeyError):
        return None


def chart_is_current(gap):
    """Report whether a gap is charted from the pinned game. A chart of another game version has to be read again."""
    return gap_disposition(gap) == CHARTED and gap.get('chart_game') == baseline_game()


def charted_gaps(gaps):
    return [gap for gap in gaps if well_formed(gap) and chart_is_current(gap)]


def chart_errors(scenario, gap):
    """Return the defects of a chart. A chart without its unknowns reads as more certain than static reading is."""
    errors = []
    chart = str(gap.get('chart') or '')
    if not chart.startswith('docs/') or not (census_wait.ROOT / chart.split('#')[0]).is_file():
        errors.append(f'{scenario}: charted census gap needs chart, a file under docs/ ({chart!r})')
    game = gap.get('chart_game')
    if not re.fullmatch(r'\d{8}_\d+', str(game or '')):
        errors.append(f'{scenario}: charted census gap needs chart_game, the game version that was read, '
                      f'written like game_version in reference/baseline.json ({game!r})')
    unknowns = gap.get('chart_unknowns')
    if (not isinstance(unknowns, list) or not unknowns
            or any(not isinstance(item, str) or not item.strip() for item in unknowns)):
        errors.append(f'{scenario}: charted census gap needs chart_unknowns, a list of what the reading did not settle')
    if gap.get('chart_kuluu') not in CHART_KULUU:
        errors.append(f"{scenario}: charted census gap needs chart_kuluu, one of {', '.join(CHART_KULUU)}")
    return errors


def chart_warnings(gaps):
    return [f"{gap['family']}: {gap['scenario']}: charted from game {gap.get('chart_game')}, not the pinned "
            f'{baseline_game()}; it counts as open until it is read again' for gap in gaps
            if well_formed(gap) and gap_disposition(gap) == CHARTED and not chart_is_current(gap)]


def chart_summary(gaps):
    """Return the summary line of the charts: Kuluu verdicts, and how many charts later trials confirmed."""
    kuluu = collections.Counter(gap.get('chart_kuluu') for gap in charted_gaps(gaps))
    paired = [gap['chart_held'] for gap in gaps
              if well_formed(gap) and gap_disposition(gap) == 'scored' and isinstance(gap.get('chart_held'), bool)]
    return (f'  charted, not matched: {sum(kuluu.values())} (Kuluu '
            + ', '.join(f'{name} {kuluu[name]}' for name in CHART_KULUU)
            + f'); charts a later trial confirmed: {sum(paired)} of {len(paired)}')


def fixture_group(gap):
    triage = gap.get('triage')
    return (triage.get('fixture_group') if isinstance(triage, dict) else None) or '(no fixture group)'


def known_blocker(needs, states):
    """Accept a known Bead id, or `unknown-blocker:<id>` naming a known bundle Bead."""
    if not isinstance(needs, str):
        return False
    return needs in states or (needs.startswith(census_wait.UNKNOWN)
                               and needs[len(census_wait.UNKNOWN):] in states)


def census_errors(gaps, rows, states):
    """Check dispositions against the scorecard and the same Bead snapshot.

    Open gaps are not errors here; `open_gaps` lists them.
    """
    by_scenario = {f"{row['family']}: {row['scenario']}": row for row in rows
                   if row.get('family') and row.get('scenario')}
    errors = []
    for gap in gaps:
        if not isinstance(gap, dict) or not gap.get('family') or not gap.get('scenario'):
            errors.append('census gap needs a family and scenario')
            continue
        scenario = f"{gap['family']}: {gap['scenario']}"
        owner = gap.get('owner_bead')
        disposition = gap_disposition(gap)
        if not isinstance(owner, str) or owner not in states:
            errors.append(f'{scenario}: census gap has no known owning Bead ({owner!r})')
        needs = gap.get('needs')
        if needs is not None and not known_blocker(needs, states):
            errors.append(f'{scenario}: needs must name a known Bead or {census_wait.UNKNOWN}<bundle> ({needs!r})')
        if disposition in ('excluded', RETAIL_ONLY):
            if not str(gap.get('reason') or '').strip():
                errors.append(f'{scenario}: {disposition} census gap needs a reason')
        elif disposition == CHARTED:
            errors.extend(chart_errors(scenario, gap))
        elif disposition in ('scored', 'alias'):
            links = gap.get('scorecard_rows', [scenario] if disposition == 'scored' else [])
            if not isinstance(links, list) or not links or any(
                not isinstance(link, str) for link in links
            ):
                errors.append(f'{scenario}: {disposition} census gap needs scorecard_rows')
                continue
            if disposition == 'scored' and gap.get('chart') and not isinstance(gap.get('chart_held'), bool):
                errors.append(f'{scenario}: a scored gap with a chart needs chart_held, true when the trial confirmed it')
            if disposition == 'alias' and gap.get('alias_sample') not in links:
                errors.append(f'{scenario}: alias census gap needs alias_sample, '
                              'one of its scorecard_rows from a paired trial of this feature')
            for link in links:
                row = by_scenario.get(link, {})
                status = row.get('status')
                if status == 'matched' or (
                    status in ('different', 'missing')
                    and row.get('reason_class') in ('needs-fix', 'intentional')
                ):
                    continue
                errors.append(f'{scenario}: no classified scorecard coverage for {link!r}')
    return errors


def commit_at(since):
    """Return the commit of `since`: a revision, or the last one before a date such as `2026-12-04`. None without one."""
    for args in (['rev-parse', '--verify', '--quiet', f'{since}^{{commit}}'],
                 ['rev-list', '-1', f'--before={since}', 'HEAD']):
        result = subprocess.run(['git', *args], capture_output=True, text=True, cwd=census_wait.ROOT)
        revision = result.stdout.strip()
        if result.returncode == 0 and revision:
            return revision
    return None


def period_gaps(since):
    """Return the register at the last commit before `since` (a revision, or a date such as `2026-12-04`), or None."""
    revision = commit_at(since)
    if not revision:
        return None
    try:
        doc = census_gaps_store.load_at(revision, root=census_wait.ROOT)
    except (subprocess.SubprocessError, ValueError, KeyError, OSError):
        return None
    return doc['gaps'] if doc else None


def ranked(counter):
    """Return (name, count) pairs by falling count, then name, so the order never depends on gap order."""
    return sorted(counter.items(), key=lambda item: (-item[1], str(item[0])))


def top_counts(counter, limit=6):
    shown = ', '.join(f'{name} {count}' for name, count in ranked(counter)[:limit])
    rest = len(counter) - limit
    return shown + (f', +{rest} more' if rest > 0 else '')


def summarize(doc):
    table = collections.defaultdict(collections.Counter)
    for row in doc['rows']:
        table[row['family']][shown_status(row)] += 1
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


HEX_TOKEN = re.compile(r'(?<![0-9a-fA-F])[0-9a-f]{7,40}(?![0-9a-fA-F])')


def newest_code_commits(log):
    """Map each Bead id to the newest commit that cites it and changes client source.

    `log` is `git log --no-merges --format=%x01%H %s%x02%b%x02 --name-only` output, newest first.
    A Bead is cited by the subject or by a `Bead:` line of the body.
    """
    newest = {}
    for head, cited, files in commit_entries(log):
        if not any(is_client_path(name) for name in files):
            continue
        commit, _, subject = head.partition(' ')
        for name in BEAD_ID.findall(f'{subject} {cited}'):
            newest.setdefault(name, commit)
    return newest


def stale_trials(rows, newest, resolve, is_ancestor):
    """List the matched rows whose paired trial ran on a build without the newest code commit of their Bead.

    The trial build is each evidence token that `resolve` maps to a commit of this repository. A row passes when any
    of them holds the code commit, and a row that names no such build is left out, since its build is unknown.
    """
    stale = []
    for row in rows:
        code = newest.get(row.get('bead'))
        if row.get('status') != 'matched' or not code:
            continue
        builds = [resolve[token] for token in HEX_TOKEN.findall(row.get('evidence', '')) if token in resolve]
        if builds and not any(is_ancestor(code, build) for build in builds):
            stale.append((row, code))
    return stale


def newly_stale(stale, base_rows, in_base):
    """Drop the stale trials that were already stale at an earlier commit.

    A trial was stale there when its code commit was in that history and the row had the same evidence.
    """
    def key(row):
        return row.get('family'), row.get('scenario'), row.get('status'), row.get('evidence')

    before = {key(row) for row in base_rows}
    return [(row, code) for row, code in stale if key(row) not in before or not in_base(code)]


def last_review_time():
    """The time of the last automated review, or None when this clone has no ledger."""
    try:
        return review_ledger.last_review_time(review_ledger.read())
    except (subprocess.SubprocessError, ValueError, KeyError):
        return None


def git_newly_stale(stale, since):
    """Run `newly_stale` against the last commit at or before `since`."""
    revision = commit_at(since)
    if not revision:
        sys.exit(f'no commit at or before {since}')
    base_rows = scorecard_store.load_at(revision)['rows']
    history = set(subprocess.run(['git', 'rev-list', revision], capture_output=True, text=True,
                                 check=True).stdout.split())
    return newly_stale(stale, base_rows, history.__contains__)


def git_stale_trials(rows):
    """Run `stale_trials` against this repository's history."""
    log = subprocess.run(['git', 'log', '--no-merges', '--name-only',
                          '--format=%x01%H %s%x02%b%x02'],
                         capture_output=True, text=True)
    if log.returncode:
        sys.exit(f'git log failed: {log.stderr.strip()}')
    newest = newest_code_commits(log.stdout)
    tokens = sorted({token for row in rows if row.get('bead') in newest
                     for token in HEX_TOKEN.findall(row.get('evidence', ''))})
    batch = subprocess.run(['git', 'cat-file', '--batch-check=%(objectname) %(objecttype) %(rest)'],
                           input=''.join(f'{token} {token}\n' for token in tokens), capture_output=True, text=True)
    resolve = {}
    for line in batch.stdout.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[1] == 'commit':
            resolve[parts[2]] = parts[0]
    known = {}

    def is_ancestor(code, build):
        if (code, build) not in known:
            known[code, build] = subprocess.run(['git', 'merge-base', '--is-ancestor', code, build]).returncode == 0
        return known[code, build]

    return stale_trials(rows, newest, resolve, is_ancestor)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter,
                                     allow_abbrev=False)
    parser.add_argument('register', nargs='?', default=SCORECARD_PATH)
    parser.add_argument('--check-beads', action='store_true')
    parser.add_argument('--check-census', action='store_true', help='implies --check-beads')
    parser.add_argument('--check-trials', action='store_true')
    parser.add_argument('--summary', action='store_true')
    parser.add_argument('--since', default='yesterday', metavar='REVISION_OR_DATE',
                        help='start of the period for the census counts (default: yesterday)')
    parser.add_argument('--trials-since', metavar='REVISION_OR_DATE')
    parser.add_argument('--all-trials', action='store_true')
    args = parser.parse_args(argv)
    since, trials_since = args.since, args.trials_since
    check_census, check_trials, summary_only = args.check_census, args.check_trials, args.summary
    check_beads = args.check_beads or check_census
    path = Path(args.register)
    doc = scorecard_store.load(path)
    errors = validate(doc)
    queue, landed = [], []
    if check_beads:
        records = bead_records()
        states = {name: bead['status'] for name, bead in records.items()}
        cited = cited_beads()
        landed = landed_queue(cited, records, doc['rows'], commit_dates(cited))
        queue, unknown = retrial_queue(doc['rows'], states)
        for row in unknown:
            errors.append(f"{row['scenario']!r}: owning Bead {row['bead']} is unknown")
    gaps, unresolved, warnings, dangling, features = [], [], [], [], None
    stale = git_stale_trials(doc['rows']) if check_trials else []
    listed = stale
    if check_trials and not args.all_trials:
        trials_since = trials_since or last_review_time()
        if trials_since:
            listed = git_newly_stale(stale, trials_since)
        else:
            warnings.append('no review-ledger branch in this clone, so every stale trial is listed')
    if check_census:
        census_path = path.with_name('feature-census-gaps')
        try:
            gaps = census_gaps_store.load_gaps(path.parent)
        except (OSError, ValueError, KeyError, TypeError) as error:
            sys.exit(f'{census_path}: {error}')
        if not isinstance(gaps, list):
            sys.exit(f"{census_path}: 'gaps' must be a list")
        errors.extend(census_errors(gaps, doc['rows'], states))
        audit_path = path.parent / 'feature-census-discovery-audit.json'
        try:
            audit = json.loads(audit_path.read_text(encoding='utf-8'))
        except (OSError, ValueError) as error:
            errors.append(f'{audit_path}: {error}')
            audit = None
        features = census_feature_ids.summary(gaps, doc['rows'], audit)
        errors.extend(features['errors'])
        unresolved = open_gaps(gaps)
        warnings = census_wait.census_warnings(gaps, unresolved, records, census_wait.load_bundles())
        warnings += unrecognized_warnings(gaps) + chart_warnings(gaps)
        dangling = census_wait.dangling_residual_warnings(gaps)
        warnings += dangling
    totals = collections.Counter()
    out = (lambda line: None) if summary_only else print
    for family, counts in summarize(doc):
        if family == 'TOTAL':
            totals = counts
        scope = sum(v for k, v in counts.items() if k not in ('excluded', 'undecided'))
        done = counts['matched'] + counts['intentional']
        ratio = done / scope if scope else 0.0
        out(f"{family:16} settled {done:4} / {scope:4} = {ratio:.2f}   "
            f"matched {counts['matched']:<5}intentional {counts['intentional']:<4}different {counts['different']:<5}"
            f"missing {counts['missing']:<4}unverified {counts['unverified']:<4}undecided {counts['undecided']}")
    if check_beads:
        out(f're-trial queue: {len(queue)} rows whose owning Bead or every needed fix Bead is closed')
        by_family = collections.Counter(row['family'] for row in queue)
        for family, count in by_family.most_common():
            out(f'  {family:16} {count}')
        for row in queue:
            out(f"    {row['family']}: {row['scenario'][:110]}  [{row.get('bead')}]")
        out(landed_line(landed))
        for item in landed:
            out(f"  {item['id']:24} {item['commit']:9} rows {item['rows']:2}  {item['status']:11} {item['assignee']}")
    if check_census:
        groups = collections.Counter(fixture_group(gap) for gap in unresolved)
        out(f'open census gaps: {len(unresolved)} in {len(groups)} fixture groups '
            '(worklist: python3 scripts/next_batch.py --mode survey)')
        for group, count in ranked(groups):
            out(f'  {group:32} {count}')
        out(f"feature coverage: {features['features']} features; "
            f"gaps with feature_id {features['gaps_pinned']}/{features['gaps']}; "
            f"audit candidates with feature_ids {features['candidates_pinned']}/{features['candidates']}")
        for family, counts in sorted(features['per_family'].items()):
            out(f'  feature {family:20} ' + ' '.join(f'{k}={v}' for k, v in sorted(counts.items())))
    mix = identity_mix(doc)
    out('evidence identity ' + '  '.join(f'{name} {count}' for name, count in sorted(mix.items())))
    if not summary_only:
        for error in errors:
            print('ERROR', error)
        for warning in warnings:
            print('WARN', warning)
        for row, code in listed:
            print('WARN', f"{row['family']}: {row['scenario']!r} matched on a build without {code[:9]} of {row['bead']}")

    print('SUMMARY')
    print(f"  scorecard: {len(doc['rows'])} rows; matched {totals['matched']}, "
          f"intentional {totals['intentional']}, different {totals['different']}, missing {totals['missing']}, "
          f"unverified {totals['unverified']}; undecided reason class {totals['undecided']}")
    if check_trials:
        scope = f'; {len(listed)} new since {trials_since}' if trials_since else ''
        print(f'  matched rows to re-trial on a newer build: {len(stale)}{scope}')
    if check_beads:
        print(f'  re-trial queue {len(queue)} rows; {landed_line(landed)}')
        waits = collections.Counter(row_waits(doc['rows'], states, {item['id'] for item in landed}).values())
        print(f'  open rows by wait: {sum(waits.values())}; ' + ', '.join(f'{name} {waits[name]}' for name in ROW_WAITS))
    if check_census:
        resolved = collections.Counter(gap_disposition(gap) for gap in gaps
                                       if isinstance(gap, dict) and gap_disposition(gap) in RESOLVED_GAP_STATES)
        before = period_gaps(since)
        period = ''
        if before is not None:
            scored, split = census_wait.period_counts(gaps, before)
            period = f' (scored since {since} {scored}, split {split})'
        print(f'  census: {len(gaps)} gaps; open {len(unresolved)}{period}, '
              + ', '.join(f'{state} {resolved[state]}' for state in RESOLVED_GAP_STATES)
              + f', {RETAIL_ONLY} {len(retail_only_gaps(gaps))}, {CHARTED} {len(charted_gaps(gaps))}')
        print(chart_summary(gaps))
        if unresolved:
            residual = sum(1 for gap in unresolved if gap.get('residual_of'))
            counts = census_wait.wait_counts(unresolved, records, census_wait.load_bundles(),
                                             os.environ.get('BEADS_ACTOR', ''), census_wait.live_lease_owners())
            print('  open by wait: ' + ', '.join(f'{name} {counts[name]}' for name in census_wait.CLASSES)
                  + f'; residual branches {residual}')
            print('  open by family: ' + top_counts(collections.Counter(gap['family'] for gap in unresolved)))
        print(f'  census warnings: {len(warnings)} (listed without --summary); dangling residual_of {len(dangling)}')
        coverage = features['coverage']
        print(f"  features: {features['features']} features; "
              + ', '.join(f'{name} {coverage.get(name, 0)}' for name in census_feature_ids.FEATURE_CLASSES)
              + f"; candidate-only {features['candidate_only']}, rows without a gap {features['row_only']}")
        print(f"  feature IDs: gaps {features['gaps_pinned']}/{features['gaps']} pinned; "
              f"audit candidates {features['candidates_pinned']}/{features['candidates']} pinned")
    incomplete = len(unresolved) if check_census else 0
    checks = {'rows': True, 'Beads': check_beads, 'census': check_census, 'trials': check_trials}
    ran = 'checked ' + ', '.join(name for name, on in checks.items() if on)
    skipped = ', '.join(name for name, on in checks.items() if not on)
    ran += f'; not checked: {skipped}' if skipped else ''
    if errors or incomplete:
        reasons = [f'{len(errors)} ERROR lines'] if errors else []
        reasons += [f'{incomplete} open census gaps'] if incomplete else []
        print(f"  result: FAIL ({', '.join(reasons)}; {ran})")
        if errors and summary_only:
            print('  rerun without --summary to list the ERROR lines')
        return 1
    print(f'  result: PASS ({ran})')
    return 0

if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
