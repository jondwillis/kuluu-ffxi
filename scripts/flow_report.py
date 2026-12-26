#!/usr/bin/env python3
"""Report what the sessions produce and what it costs, per day, and judge the topology trial.

usage: flow_report.py [--update] [--notify] [--summary | --line | --flags | --verdict | --json]
                      [--since YYYY-MM-DD] [--baseline YYYY-MM-DD..YYYY-MM-DD]

Per day it reports:
  rows     scorecard rows left unsettled, settled, and reopened, from Git history. A settled row is matched, or
           different by decision. `settled` adds the rows that were open the day before and the rows that a bug
           Bead added already settled, because a fault found and fixed in one day never shows as an open row.
           `fixed` (different or missing to matched) stays for the trial rule, whose baseline uses it
  beads    Beads created and closed by actor kind (survey, implement, other), from the Beads event log
  tokens   input, cache write, cache read, and output tokens by session mode, model, and effort,
           from the Claude Code, Codex, and pi transcripts on each host
  slots    paired-trial seconds, admission wait, and admission timeouts, from build/trial-timing/
  waits    worker turns that run a wait, commands that the harness sent to the background, workers above
           200K tokens of context, and worker compactions, from the Claude Code worker transcripts
  buckets  workers, weighted tokens, turns, wait turns, and outcomes (landed a commit, closed a Bead, neither,
           escalated) per capability bucket, and the latency of one cheap bd read
  builds   compilations, their wait for a build slot, and their run time, from the build log of scripts/cargo.py
It does not print matched rows divided by recorded rows; AGENTS.md forbids that score.
A worker's bucket is the [light], [standard], [deep], or [frontier] tag that starts its Agent description, read from
the .meta.json beside its transcript; other workers count as untagged. A worker landed when a `git commit` command
returned no error and not "nothing to commit". It closed when `bd close` returned `Closed`. It was escalated when a
later worker of the same session has a higher bucket and a Bead id in common (full id or short form such as f6s0.30).
Workers of type reference-researcher and `no-build` workers are not expected to commit. They fill the `researcher` and
`no-build` cells, not the bucket cells, so the bucket rates leave them out. Their cells add `noted`: a successful
`bd update` with a notes flag. Days stored before this change still count them in the bucket cells.
Each `--update` also times one bd read (20 s limit). The flags bd-latency (day median above 3 s) and bd-timeout
(a timeout within 6 h) report a slow Dolt server.
Flags also count the friction notes that sessions record with scripts/friction.py.
The JSON report carries `decisions`: scripts/decisions.py entries and the trial's workflow changes.

`--update` reads the bytes that each transcript gained since the last update, then writes
build/flow/<host>.json in the main checkout. scripts/goal runs it from its lease loop.
Every other view reads those host files and Git, so it is fast and safe to run often.
A host also reads the other host's files from KULUU_FLOW_PEERS (default: the Mac mini's checkout on /Volumes/Kuluu).
Where such a folder does not exist, the views first copy it from the mini over ssh into build/flow/peers/.

Views: `--summary` (default) prints the FLOW lines for a batch report. `--line` prints one status line.
`--flags` lists measured inefficiencies. `--verdict` applies the rule in .agents/goals/trial.json.
`--since` prints one line per day. `--baseline A..B` prints the numbers a trial file needs.
`--notify`, with `--update`, raises one macOS notification for each flag that is new today.

Weighted tokens are list-price cost. One weighted token costs what one Sonnet 5.5 input token costs.
The PRICES table holds each model's rates, so a costlier model weighs more for the same token counts.
A model without a list price counts at Sonnet 5.5 rates, and the views print the share of such models.
A session's mode comes from its first prompt, which scripts/goal writes; other sessions count as `other`.
"""

import argparse
import collections
from datetime import date, datetime, timedelta, timezone
import functools
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import parity_scorecard  # noqa: E402
import scorecard_store  # noqa: E402

# Anthropic list prices of 2026-12-10 in USD per million tokens: (input, output, cache read).
# An exact model id wins; otherwise the longest prefix that matches wins. A 5-minute cache write costs 1.25 x input and a 1-hour write 2 x.
# Fast mode doubles every rate. Haiku 5.5 costs more above a 100K prompt; this table holds its base rate.
ANTHROPIC_PRICES = {
    'claude-fable-5-2': (8, 40, 0.20), 'claude-mythos-5-2': (8, 40, 0.20),
    'claude-fable-5-1': (10, 50, 0.25), 'claude-fable-5': (10, 50, 1.0),
    'claude-opus-5-6': (4, 20, 0.20), 'claude-opus-5-5': (4, 20, 0.20), 'claude-opus-5': (5, 25, 0.5), 'claude-opus-4': (5, 25, 0.5),
    'claude-sonnet-5-6': (2, 10, 0.10), 'claude-sonnet-5-5': (2, 10, 0.10), 'claude-sonnet-5': (2, 10, 0.2), 'claude-sonnet-4': (3, 15, 0.3),
    'claude-haiku-5-5': (0.1, 0.5, 0.01), 'claude-haiku-4': (1, 5, 0.1),
}
# Fireworks serverless list prices of 2026-12-18 in USD per million tokens: (input, output, cached input).
# Router aliases carry the price of the model they serve. A dynamic `auto` response names the served model.
FIREWORKS_PRICES = {
    'deepseek-flash-latest': (0.3, 1.2, 0.006),
    'deepseek-v4p1-flash': (0.3, 1.2, 0.006),
    'deepseek-v4p1-flash-1017': (0.3, 1.2, 0.006),
    'deepseek-v4p1-flash-1017-ultrafast': (1.2, 4.8, 0.024),
    'deepseek-v4p1-flash-1214': (0.15, 0.6, 0.003),
    'deepseek-v4p1-flash-1214-ultrafast': (0.375, 1.5, 0.0075),
    'ember-1': (3, 15, 0.3),
    'glm-fast-latest': (2.1, 6.6, 0.39),
    'glm-flash-latest': (0.15, 0.5, 0.03),
    'glm-latest': (1.4, 4.4, 0.26),
    'glm-5p3': (1.4, 4.4, 0.26),
    'glm-5p3-fast': (2.1, 6.6, 0.39),
    'glm-5p3-flash': (0.15, 0.5, 0.03),
    'kimi-fast-latest': (4.5, 22.5, 0.45),
    'kimi-k3': (3, 15, 0.3),
    'kimi-k3-fast': (4.5, 22.5, 0.45),
    'kimi-k3p1-pro': (2, 10, 0.2),
    'kimi-k3p1-pro-ultrafast': (5, 25, 0.5),
    'kimi-latest': (2, 10, 0.2),
    'minimax-latest': (0.3, 1.2, 0.06),
    'minimax-m3': (0.3, 1.2, 0.06),
    'minimax-m3p1-flash': (0.15, 0.6, 0.015),
    'minimax-m4': (0.8, 3.1, 0.05),
    'muse-spark-open': (1.25, 4.25, 0.15),
}
PRICES = {**ANTHROPIC_PRICES, **FIREWORKS_PRICES}
PRICE_PREFIXES = sorted(PRICES, key=len, reverse=True)
UNIT_USD = 2.0  # USD per million weighted tokens: the Sonnet 5.5 input price
UNPRICED_AS = 'claude-sonnet-5-5'
KINDS = ('in', 'cw', 'cr', 'out')
# The model-blind weights of schema 1. They price a host file that the current script has not rewritten yet.
LEGACY_WEIGHTS = {'in': 1.0, 'cw': 1.25, 'cr': 0.1, 'out': 5.0}
# Version of the stored cost model. A state file with another version is read again from the transcripts.
SCHEMA = 6
# The longest pause between two messages of one worker that still counts as time at work.
WORKER_GAP = 1800
MODES = ('implement', 'survey', 'other')
# The goal prompt as each harness records it: a goal condition, a /goal command, or the first user text.
# The anchors keep a session that only reads or reviews a goal file out of the goal modes.
GOAL_PROMPT = re.compile(rb'(?:"condition":"|<command-args>|Goal set: |"text":"(?:/goal )?)'
                         rb'Load the bead-cycle skill in (survey|implement) mode')
GOAL_PROMPT_LINES = 60
# A gate script counts as a poll only when a command runs it. A search, an edit, or its test file does not count.
POLL = re.compile(r'python3?\s+(?:\S*/)?(host_capacity|parity_scorecard|next_batch)\.py')
PROGRESS = re.compile(r'\bbd close\b|\bgit commit\b')
# A command that waits: a sleep, a wait script, a polling loop, or a capacity watch. WAIT_TOOLS read a background task.
WAIT = re.compile(r'(?:^|[;&|(]\s*)sleep \d|\bwait_for\.py|\buntil \S|host_capacity\.py\s+watch')
WAIT_TOOLS = ('TaskOutput', 'BashOutput')
# Claude Code prints this when a foreground command passes its time limit and continues in the background.
MOVED = re.compile(rb'(?:Command|timeout and) was moved to the background')
WORKER_COUNTS = ('workers', 'turns', 'wait_n', 'wait_cost', 'moved', 'compact', 'big')
BUILD_COUNTS = ('builds', 'build_wait_s', 'build_s', 'one_job', 'cold_builds', 'cold_miss_s')
# A build in a fresh target with this few cache hits, over this many cacheable crates, is a cold build.
COLD_HIT_RATE = 0.5
COLD_MIN_CRATES = 20
# Paired-trial seconds before this day counted script mode only; single verb calls count from this day.
CALL_TIMING_SINCE = '2026-12-13'
OPEN = ('different', 'missing')
# A worker's Agent description starts with its capability bucket. Index order is the escalation order.
BUCKETS = ('light', 'standard', 'deep', 'frontier')
BUCKET_TAG = re.compile(r'^\s*\[(light|standard|deep|frontier)\]', re.IGNORECASE)
# A worker that must not compile: `no-build` follows the bucket tag. Its counts fill the `no-build` cell, not its bucket cell.
NO_BUILD = re.compile(r'^\s*\[\w+\]\s*no-build\b', re.IGNORECASE)
NO_BUILD_CELL = 'no-build'
# Agents that are not expected to commit. They fill their own cells, not the bucket cells, so the bucket rates stay honest.
RESEARCHER_TYPE = 'reference-researcher'
RESEARCHER_CELL = 'researcher'
QUIET_CELLS = (RESEARCHER_CELL, NO_BUILD_CELL)
NOTE = re.compile(r'\bbd update\b.*--(?:append-)?notes?\b', re.DOTALL)
BUCKET_COUNTS = ('workers', 'turns', 'wait_n', 'cost', 'landed', 'closed', 'either', 'noted', 'escalated')
# A Bead id in a worker description: the full id, or a short form that holds a dot suffix or a digit (fk50.61, f6s0).
BEAD_ID = re.compile(r'\b(?:kuluu-next-)?([a-z0-9]{4}(?:\.\d+)*)\b')
COMMIT = re.compile(r'\bgit commit\b')
CLOSE = re.compile(r'\bbd close\b')
NO_COMMIT = re.compile(r'nothing (?:added )?to commit|no changes added to commit')
CLOSED = re.compile(r'\bClosed\b')
# The Beads probe: one cheap read with a time limit, kept for PROBE_KEEP seconds.
PROBE_COMMAND = ['bd', 'list', '--status', 'in_progress', '--limit', '1', '--json']
PROBE_TIMEOUT = 20
PROBE_KEEP = 2 * 86400
PROBE_MAX = 500
PROBE_MEDIAN_SECONDS = 3
PROBE_TIMEOUT_HOURS = 6
# First-update horizon. Older transcripts are skipped, so the first parse stays within minutes.
HORIZON_DAYS = int(os.environ.get('KULUU_FLOW_HORIZON_DAYS', '21'))
# Flag thresholds. Each flag prints its measured value beside the threshold.
ADMIT_SHARE = 0.15
ADMIT_MINUTES = 10
POLLS_PER_HOUR = 20
QUESTION_MINUTES = 10
SPIN_HOURS = 6
SPIN_COST = 20_000_000
RESERVATION_MINUTES = 15
BIG_CONTEXT = 200_000
WAIT_SHARE = 0.2
WAIT_TURNS = 30
BUILD_WAIT_SHARE = 0.3
BUILD_WAIT_MINUTES = 30
STALE_MINUTES = 30
MERGED_WORKTREES = 20


def main_checkout():
    """Return the main worktree. Data in build/ and the Beads database live there, not in a linked worktree."""
    result = subprocess.run(['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'],
                            capture_output=True, text=True, cwd=ROOT)
    common = Path(result.stdout.strip() or ROOT / '.git')
    return common.parent if common.name == '.git' else ROOT


MAIN = main_checkout()
HOST = socket.gethostname()
PEER_DEFAULT = '/Volumes/Kuluu/src/kuluu/build/flow'


def flow_dir():
    return Path(os.environ.get('KULUU_FLOW_DIR') or MAIN / 'build' / 'flow')


def peer_names():
    return [name for name in os.environ.get('KULUU_FLOW_PEERS', PEER_DEFAULT).split(os.pathsep) if name]


def peer_dirs():
    """Return the peer flow folders: each readable configured one that is not this host's, then the ssh copies.

    sync_peers copies a configured folder only while this host cannot read it. When every configured folder
    is readable, an older copy repeats its records, so the copies count only while one folder is unreadable.
    """
    own = flow_dir().resolve()
    names = [Path(name) for name in peer_names() if Path(name).resolve() != own]
    found = [path for path in names if path.is_dir()]
    copies = flow_dir() / 'peers'
    if (names and len(found) == len(names)) or not copies.is_dir():
        return found
    return found + sorted(path for path in copies.iterdir() if path.is_dir())


def sync_peers():
    """Copy each configured peer folder that this host cannot read from the Mac mini over ssh into peers/.

    The default peer folder is a path on the mini, so only the mini reads it directly. The copy leaves out
    the large *.state.json transcript offsets, which only their own host reads. Return the folders that failed.
    """
    import synthetic_provider
    target = os.environ.get('KULUU_LOCK_SSH') or synthetic_provider.DEFAULT_SSH
    failed = []
    for name in peer_names():
        if Path(name).is_dir():
            continue
        copy = flow_dir() / 'peers' / target
        copy.mkdir(parents=True, exist_ok=True)
        command = ['rsync', '-rt', '--timeout=20', '-e', 'ssh -o BatchMode=yes -o ConnectTimeout=5',
                   '--exclude=*.state.json', '--include=*.json', '--include=*.jsonl', '--exclude=*',
                   f'{target}:{name.rstrip("/")}/', f'{copy}/']
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=40)
        except subprocess.TimeoutExpired:
            failed.append(f'{target}:{name} (timed out)')
            continue
        if result.returncode:
            failed.append(f"{target}:{name} ({(result.stderr.strip().splitlines() or ['rsync failed'])[-1]})")
    return failed


def read_json(path, default):
    try:
        return json.loads(Path(path).read_text())
    except (OSError, ValueError):
        return default


def write_json(path, data):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    scratch = path.with_suffix(path.suffix + f'.{os.getpid()}.tmp')
    scratch.write_text(json.dumps(data, separators=(',', ':')))
    scratch.replace(path)


def append_event(name, **fields):
    """Append one record to a flow log; scripts/goal and the limit hook write through this. It never raises."""
    try:
        directory = flow_dir()
        directory.mkdir(parents=True, exist_ok=True)
        with open(directory / name, 'a', encoding='utf-8') as log:
            log.write(json.dumps({'at': round(time.time(), 1), 'host': HOST, **fields}) + '\n')
    except OSError:
        pass


def local_day(stamp):
    """Return the local date of an ISO time or a Unix time. Scorecard days are local commit dates."""
    if isinstance(stamp, (int, float)):
        return datetime.fromtimestamp(stamp).strftime('%Y-%m-%d')
    return datetime.fromisoformat(stamp.replace('Z', '+00:00')).astimezone().strftime('%Y-%m-%d')


def local_hour(stamp):
    return datetime.fromisoformat(stamp.replace('Z', '+00:00')).astimezone().strftime('%Y-%m-%dT%H')


@functools.lru_cache(maxsize=None)
def _nexus_plan():
    """Return (tier, state) from the Nexus catalog cache, or ('', '') when it is absent or unreadable."""
    path = os.environ.get('KULUU_NEXUS_CATALOG') or os.path.expanduser('~/.nexus/catalog-cache.json')
    try:
        snapshot = json.loads(Path(path).read_text()).get('snapshot') or {}
    except (OSError, ValueError):
        return '', ''
    return str(snapshot.get('planTier') or ''), str(snapshot.get('planState') or '')


def ultrafast_at_standard():
    """Whether Nexus bills Ultra-fast calls at the standard model's rates: an active Pro plan, unless disabled."""
    if os.environ.get('NEXUS_ULTRAFAST_STANDARD_PRICING') == '0':
        return False
    tier, state = _nexus_plan()
    return tier == 'PRO' and state not in ('ENDED', 'PENDING_PAYMENT')


def billed_model(line, message):
    """Return the model id to price: a requested serving-mode router wins over the served base model."""
    requested = str(line.get('requestedModel') or '').lower().strip()
    requested = requested[:-4] if requested.endswith('[1m]') else requested
    served = message.get('model')
    if requested.endswith(('-fast', '-ultrafast')) and requested != served:
        return requested
    return served


@functools.lru_cache(maxsize=None)
def rates(model):
    """Return a model's price per token kind in weighted tokens, or None when the model has no list price."""
    name = (model or '').lower().strip()
    if name.endswith('[1m]'):
        name = name[:-4]
    for prefix in ('accounts/fireworks/models/', 'accounts/fireworks/routers/'):
        if name.startswith(prefix):
            name = name[len(prefix):]
    if 'claude-' in name:
        name = name[name.find('claude-'):]
    if name.endswith('-ultrafast') and ultrafast_at_standard():
        name = name[:-len('-ultrafast')]
    key = name if name in PRICES else next((prefix for prefix in PRICE_PREFIXES if name.startswith(prefix)), None)
    if key is None:
        return None
    price_in, price_out, price_read = PRICES[key]
    return {'in': price_in / UNIT_USD, 'cw': 1.25 * price_in / UNIT_USD, 'cw1h': 2 * price_in / UNIT_USD,
            'cr': price_read / UNIT_USD, 'out': price_out / UNIT_USD}


def weighted(tokens, model=None, fast=False):
    """Return (cost in weighted tokens, whether the model has a list price). `cw1h` is the 1-hour part of `cw`."""
    own = rates(model)
    rate = own or rates(UNPRICED_AS)
    long = min(tokens.get('cw1h', 0), tokens.get('cw', 0))
    cost = (tokens.get('in', 0) * rate['in'] + (tokens.get('cw', 0) - long) * rate['cw'] + long * rate['cw1h']
            + tokens.get('cr', 0) * rate['cr'] + tokens.get('out', 0) * rate['out'])
    return cost * (2 if fast else 1), own is not None


def dollars(cost):
    return cost * UNIT_USD / 1e6


# --- transcripts ---------------------------------------------------------------------------------

def transcript_files(home=None):
    """Yield (harness, session id, is_subagent, path) for this checkout's transcripts, main sessions first."""
    home = Path(home or Path.home())
    slug = re.sub(r'[^A-Za-z0-9]', '-', str(MAIN))
    projects = home / '.claude' / 'projects'
    folders = [projects / slug, *sorted(projects.glob(slug + '--claude-worktrees-*'))]
    workers = []
    for folder in folders:
        for path in sorted(folder.glob('*.jsonl')):
            yield 'claude', path.stem, False, path
        workers += [(path.parent.parent.name, path) for path in sorted(folder.glob('*/subagents/*.jsonl'))]
    for session, path in workers:
        yield 'claude', session, True, path
    for path in sorted((home / '.codex' / 'sessions').glob('*/*/*/rollout-*.jsonl')):
        yield 'codex', path.stem, False, path
    pi_slug = '--' + str(MAIN).strip('/').replace('/', '-') + '--'
    for path in sorted((home / '.pi' / 'agent' / 'sessions' / pi_slug).glob('*.jsonl')):
        yield 'pi', path.stem, False, path


class Sink:
    """Collect token and activity counts from transcript lines into the host state."""

    def __init__(self, state):
        self.days = state.setdefault('days', {})
        self.hours = state.setdefault('hours', {})
        self.sessions = state.setdefault('sessions', {})
        self.buckets = state.setdefault('buckets', {})
        self.agents = state.setdefault('agents', {})

    def mode(self, session):
        return (self.sessions.get(session) or {}).get('mode') or 'other'

    def tokens(self, session, stamp, tokens, model, effort, subagent, fast=False):
        cell = self.days.setdefault(local_day(stamp), {}).setdefault(self.mode(session), {})
        for kind in KINDS:
            cell[kind] = cell.get(kind, 0) + tokens.get(kind, 0)
        cost, priced = weighted(tokens, model, fast)
        cell['cost'] = cell.get('cost', 0) + cost
        if not priced:
            cell['unpriced'] = cell.get('unpriced', 0) + cost
        if subagent:
            cell['sub'] = cell.get('sub', 0) + cost
        label = f"{model or 'unknown'} {effort or '-'} {'worker' if subagent else 'main'}"
        models = cell.setdefault('models', {})
        models[label] = models.get(label, 0) + cost
        self.hour(session, stamp)[0] += cost
        return cost

    def worker(self, session, stamp, key, amount=1):
        cell = self.days.setdefault(local_day(stamp), {}).setdefault(self.mode(session), {})
        cell[key] = cell.get(key, 0) + amount

    def worker_turn(self, session, stamp, entry, tokens):
        """Count one worker turn, and the worker itself when its prompt first passes BIG_CONTEXT."""
        if 'context' not in entry:
            self.worker(session, stamp, 'workers')
            self.bucket(stamp, entry, 'workers')
            self.register(session, stamp, entry)
        self.worker(session, stamp, 'turns')
        self.bucket(stamp, entry, 'turns')
        self.bucket(stamp, entry, 'cost', entry.get('last_cost', 0))
        before, context = entry.get('context', 0), tokens['in'] + tokens['cw'] + tokens['cr']
        entry['context'] = max(before, context)
        if before < BIG_CONTEXT <= context:
            self.worker(session, stamp, 'big')

    def bucket(self, stamp, entry, key, amount=1):
        names = quiet_cells(entry) or (entry.get('bucket') or 'untagged',)
        for name in names:
            cell = self.buckets.setdefault(local_day(stamp), {}).setdefault(name, {})
            cell[key] = cell.get(key, 0) + amount

    def register(self, session, stamp, entry):
        """Remember a worker's bucket, Bead ids, and start, so a later worker on the same Bead can mark it escalated."""
        entry.setdefault('agent', f'{session}/{len(self.agents)}')
        self.agents[entry['agent']] = {
            'session': session, 'bucket': entry.get('bucket') or 'untagged', 'ids': entry.get('ids') or [],
            'nobuild': bool(entry.get('nobuild')), 'quiet': bool(quiet_cells(entry)),
            'at': datetime.fromisoformat(stamp.replace('Z', '+00:00')).timestamp(), 'day': local_day(stamp)}

    def outcome(self, stamp, entry, kind):
        """Count a worker's first commit or first close, and the worker's first outcome of either kind."""
        if entry.get(kind):
            return
        entry[kind] = True
        self.bucket(stamp, entry, kind)
        if not entry.get('either'):
            entry['either'] = True
            self.bucket(stamp, entry, 'either')

    def worker_time(self, session, stamp, entry):
        """Add the time since this worker's previous message, up to WORKER_GAP, to its mode's worker seconds."""
        now = datetime.fromisoformat(stamp.replace('Z', '+00:00')).timestamp()
        before, entry['last_t'] = entry.get('last_t'), now
        if before is not None and now > before:
            cell = self.days.setdefault(local_day(stamp), {}).setdefault(self.mode(session), {})
            cell['worker_s'] = round(cell.get('worker_s', 0) + min(now - before, WORKER_GAP), 1)

    def hour(self, session, stamp):
        """Return [weighted tokens, gate-script calls in the main thread, progress commands] for the session hour."""
        return self.hours.setdefault(session, {}).setdefault(local_hour(stamp), [0, 0, 0])

    def command(self, session, stamp, text, subagent):
        cell = self.hour(session, stamp)
        if not subagent and POLL.search(text):
            cell[1] += 1
        if PROGRESS.search(text):
            cell[2] += 1

    def seen(self, session, harness, stamp, question=False):
        record = self.sessions.setdefault(session, {'harness': harness})
        record['last'] = stamp
        record['question'] = stamp if question else None


def detect_mode(raw, record, entry):
    """Set the session mode from the goal prompt, which a goal session records in its first lines."""
    if 'mode' in record:
        return
    entry['head'] = entry.get('head', 0) + 1
    found = GOAL_PROMPT.search(raw)
    if found:
        record['mode'] = found.group(1).decode()
    elif entry['head'] >= GOAL_PROMPT_LINES:
        record['mode'] = 'other'


def parse_claude(lines, session, subagent, entry, sink):
    """Count one Claude Code transcript. A message spans several lines that repeat its usage; count it once."""
    record = sink.sessions.setdefault(session, {'harness': 'claude'})
    for raw in lines:
        if not subagent:
            detect_mode(raw, record, entry)
        if b'"type":"assistant"' not in raw:
            if subagent:
                worker_event(raw, session, sink)
                worker_outcomes(raw, sink, entry)
            continue
        try:
            line = json.loads(raw)
        except ValueError:
            continue
        message = line.get('message') or {}
        stamp = line.get('timestamp')
        if line.get('type') != 'assistant' or not stamp:
            continue
        usage = message.get('usage')
        if usage and message.get('id') != entry.get('last_id'):
            entry['last_id'] = message.get('id')
            tokens = {'in': usage.get('input_tokens', 0), 'cw': usage.get('cache_creation_input_tokens', 0),
                      'cr': usage.get('cache_read_input_tokens', 0), 'out': usage.get('output_tokens', 0),
                      'cw1h': (usage.get('cache_creation') or {}).get('ephemeral_1h_input_tokens', 0)}
            entry['last_cost'] = sink.tokens(session, stamp, tokens, billed_model(line, message), line.get('effort'), subagent,
                                             usage.get('speed') == 'fast')
            if subagent:
                sink.worker_turn(session, stamp, entry, tokens)
        question = False
        for block in message.get('content') or []:
            if isinstance(block, dict) and block.get('type') == 'tool_use':
                question = question or block.get('name') == 'AskUserQuestion'
                command = (block.get('input') or {}).get('command')
                if isinstance(command, str):
                    sink.command(session, stamp, command, subagent)
                    kinds = [kind for kind, found in (('landed', COMMIT), ('closed', CLOSE)) if found.search(command)]
                    if quiet_cells(entry) and NOTE.search(command):
                        kinds.append('noted')
                    if subagent and kinds and block.get('id'):
                        entry.setdefault('pending', {})[block['id']] = kinds
                waits = block.get('name') in WAIT_TOOLS or (isinstance(command, str) and WAIT.search(command))
                if subagent and waits and entry.get('wait_id') != message.get('id'):
                    entry['wait_id'] = message.get('id')
                    sink.worker(session, stamp, 'wait_n')
                    sink.bucket(stamp, entry, 'wait_n')
                    sink.worker(session, stamp, 'wait_cost', entry.get('last_cost', 0))
        if subagent:
            sink.worker_time(session, stamp, entry)
        else:
            sink.seen(session, 'claude', stamp, question)


def worker_event(raw, session, sink):
    """Count a worker command that the harness moved to the background, and a worker compaction."""
    moved = b'"tool_result"' in raw and MOVED.search(raw)
    compacted = b'"compact_boundary"' in raw
    if not moved and not compacted:
        return
    try:
        line = json.loads(raw)
    except ValueError:
        return
    stamp = line.get('timestamp')
    if not stamp:
        return
    if line.get('subtype') == 'compact_boundary':
        sink.worker(session, stamp, 'compact')
    elif moved and line.get('type') == 'user':
        sink.worker(session, stamp, 'moved')


def quiet_cells(entry):
    """Return the cells of a worker that is not expected to commit: researcher, no-build, both, or none."""
    return (*((RESEARCHER_CELL,) if entry.get('type') == RESEARCHER_TYPE else ()),
            *((NO_BUILD_CELL,) if entry.get('nobuild') else ()))


def result_text(block):
    content = block.get('content')
    if isinstance(content, list):
        content = ' '.join(item.get('text', '') for item in content if isinstance(item, dict))
    return content if isinstance(content, str) else ''


def worker_outcomes(raw, sink, entry):
    """Record a worker's landed commit or closed Bead from the result of the command that ran it.

    A commit lands when its result is not an error and does not say there was nothing to commit.
    A Bead closes when the result of `bd close` is not an error and prints `Closed`.
    A researcher or no-build worker also records `noted` when `bd update` with a notes flag succeeds.
    """
    if not entry.get('pending') or b'"tool_result"' not in raw:
        return
    try:
        line = json.loads(raw)
    except ValueError:
        return
    content = (line.get('message') or {}).get('content')
    stamp = line.get('timestamp')
    for block in content if isinstance(content, list) and stamp else []:
        kinds = entry['pending'].pop(block.get('tool_use_id'), None) if isinstance(block, dict) else None
        if not kinds or block.get('is_error'):
            continue
        text = result_text(block)
        if 'landed' in kinds and not NO_COMMIT.search(text):
            sink.outcome(stamp, entry, 'landed')
        if 'closed' in kinds and CLOSED.search(text):
            sink.outcome(stamp, entry, 'closed')
        if 'noted' in kinds:
            sink.outcome(stamp, entry, 'noted')


def worker_meta(path, entry):
    """Read a worker's bucket tag and Bead ids from the .meta.json that sits beside its transcript."""
    entry['agent'] = path.stem
    meta = read_json(path.with_suffix('.meta.json'), None)
    if not isinstance(meta, dict):
        return
    description = str(meta.get('description') or '')
    entry['type'] = str(meta.get('agentType') or '')
    entry['effort'] = str(meta.get('effort') or '')
    tag = BUCKET_TAG.match(description)
    entry['bucket'] = tag.group(1).lower() if tag else 'untagged'
    entry['nobuild'] = bool(NO_BUILD.match(description))
    entry['ids'] = sorted({found for found in BEAD_ID.findall(description.lower())
                           if '.' in found or any(char.isdigit() for char in found)})


def bucket_days(state):
    """Return the per-day, per-bucket worker counts, with `escalated` derived from the stored workers.

    A worker is escalated when a later worker of the same session has a higher bucket and a Bead id in common.
    """
    days = {day: {name: dict(cell) for name, cell in cells.items()} for day, cells in (state.get('buckets') or {}).items()}
    agents = [worker for worker in (state.get('agents') or {}).values() if not worker.get('quiet')]
    for worker in agents:
        rank = BUCKETS.index(worker['bucket']) if worker['bucket'] in BUCKETS else None
        if rank is not None and any(
                other['session'] == worker['session'] and other['at'] > worker['at'] and other['bucket'] in BUCKETS
                and BUCKETS.index(other['bucket']) > rank and set(other['ids']) & set(worker['ids']) for other in agents):
            cell = days.setdefault(worker['day'], {}).setdefault(worker['bucket'], {})
            cell['escalated'] = cell.get('escalated', 0) + 1
    return days


def parse_codex(lines, session, entry, sink):
    """Count one Codex rollout. Its token events carry running totals, so each event adds the difference."""
    record = sink.sessions.setdefault(session, {'harness': 'codex'})
    for raw in lines:
        if entry.get('skip'):
            return
        if b'"session_meta"' in raw:
            try:
                cwd = (json.loads(raw).get('payload') or {}).get('cwd') or ''
            except ValueError:
                cwd = ''
            entry['skip'] = not (cwd == str(MAIN) or cwd.startswith(str(MAIN) + '/'))
            continue
        detect_mode(raw, record, entry)
        wanted = b'"token_count"' in raw or b'"turn_context"' in raw or b'"function_call"' in raw
        if not wanted or b'"function_call_output"' in raw:
            continue
        try:
            line = json.loads(raw)
        except ValueError:
            continue
        payload, stamp = line.get('payload') or {}, line.get('timestamp')
        if line.get('type') == 'turn_context':
            entry['model'], entry['effort'] = payload.get('model'), payload.get('effort')
        elif payload.get('type') == 'function_call' and stamp:
            sink.command(session, stamp, str(payload.get('arguments') or ''), False)
            sink.seen(session, 'codex', stamp)
        elif payload.get('type') == 'token_count' and stamp:
            total = (payload.get('info') or {}).get('total_token_usage') or {}
            before = entry.get('total') or {}
            step = {key: total.get(key, 0) - before.get(key, 0) for key in ('input_tokens', 'cached_input_tokens',
                                                                         'output_tokens')}
            if any(value < 0 for value in step.values()):  # the running total restarted
                step = {key: total.get(key, 0) for key in step}
            entry['total'] = {key: total.get(key, 0) for key in step}
            tokens = {'in': step['input_tokens'] - step['cached_input_tokens'], 'cw': 0,
                      'cr': step['cached_input_tokens'], 'out': step['output_tokens']}
            if any(tokens.values()):
                sink.tokens(session, stamp, tokens, entry.get('model'), entry.get('effort'), False)
                sink.seen(session, 'codex', stamp)


def parse_pi(lines, session, entry, sink):
    record = sink.sessions.setdefault(session, {'harness': 'pi'})
    for raw in lines:
        detect_mode(raw, record, entry)
        if b'"usage"' not in raw:
            continue
        try:
            line = json.loads(raw)
        except ValueError:
            continue
        message, stamp = line.get('message') or {}, line.get('timestamp')
        usage = message.get('usage')
        if not usage or not stamp:
            continue
        tokens = {'in': usage.get('input', 0), 'cw': usage.get('cacheWrite', 0),
                  'cr': usage.get('cacheRead', 0), 'out': usage.get('output', 0)}
        sink.tokens(session, stamp, tokens, message.get('model'), None, False)
        sink.seen(session, 'pi', stamp)


def new_lines(path, entry):
    """Yield the complete lines a file gained since the stored offset, and advance the offset."""
    with open(path, 'rb') as handle:
        handle.seek(entry.get('offset', 0))
        for raw in handle:
            if not raw.endswith(b'\n'):
                break
            entry['offset'] = entry.get('offset', 0) + len(raw)
            yield raw


def update_transcripts(state, home=None, now=None):
    """Read new transcript bytes into the state. Return the number of files that grew."""
    sink = Sink(state)
    files = state.setdefault('files', {})
    cutoff = (now or time.time()) - HORIZON_DAYS * 86400
    grown = 0
    for harness, session, subagent, path in transcript_files(home):
        try:
            size, changed = path.stat().st_size, path.stat().st_mtime
        except OSError:
            continue
        entry = files.get(str(path))
        if entry is None:
            if changed < cutoff:
                continue
            entry = files[str(path)] = {}
        if size <= entry.get('offset', 0) or entry.get('skip'):
            continue
        grown += 1
        if subagent and harness == 'claude' and 'bucket' not in entry:
            worker_meta(path, entry)
        lines = new_lines(path, entry)
        if harness == 'claude':
            parse_claude(lines, session, subagent, entry, sink)
        elif harness == 'codex':
            parse_codex(lines, session, entry, sink)
        else:
            parse_pi(lines, session, entry, sink)
    return grown


# --- host measurements ---------------------------------------------------------------------------

def wait_share(cell):
    """Return (share, reason). The share is admission wait over measured trial time plus wait.

    Without any recorded paired-trial time the ratio has no denominator that means anything, so the
    reason says why the value is unmeasured and the share is None. Callers print the reason, never 0%.
    """
    if cell is None:
        return None, 'no trial timing log for the day'
    trial, admit = cell.get('trial_s', 0), cell.get('admit_s', 0)
    if trial <= 0:
        return None, 'no paired-trial time recorded' + (f' ({admit / 60:.0f} min of capacity wait has no base)' if admit else '')
    return admit / (trial + admit), ''


def share_text(cell):
    """Return the wait share as a percentage, or 'unmeasured: <reason>'."""
    share, reason = wait_share(cell)
    return f'unmeasured: {reason}' if share is None else f'{share:.0%}'


def timing_days(directory=None):
    """Sum paired-trial seconds and admission waits per local day from the trial timing log."""
    days = collections.defaultdict(lambda: {'trial_s': 0.0, 'admit_s': 0.0, 'timeouts': 0})
    if directory is None:
        directory = MAIN / 'build' / 'trial-timing'
        try:  # runs from linked worktrees once wrote their own logs; fold them in once
            import trial_timing
            trial_timing.migrate_strays(directory, MAIN / '.claude' / 'worktrees')
        except Exception as error:  # migration is advisory; the log that exists still counts
            print(f'flow_report: trial timing migration skipped: {error}', file=sys.stderr)
    for path in sorted(Path(directory).glob('*.jsonl')):
        for raw in path.read_text(encoding='utf-8', errors='replace').splitlines():
            try:
                row = json.loads(raw)
                cell = days[local_day(float(row['at']))]
                seconds, phase = float(row.get('seconds') or 0), row.get('phase')
            except (ValueError, KeyError, TypeError):
                continue
            if phase in ('script', 'call'):
                cell['trial_s'] += seconds
            elif phase in ('admit', 'admit-timeout'):
                cell['admit_s'] += seconds
                cell['timeouts'] += phase == 'admit-timeout'
    return {day: {key: round(value, 1) for key, value in cell.items()} for day, cell in days.items()}


def build_days(directory=None):
    """Sum compilations, their wait for a build slot, and their run time per local day from the build log."""
    if directory is None:
        try:
            import build_storage
            directory = build_storage.build_lease_directory(MAIN)
        except Exception:  # the build log is optional; a host without it reports no builds
            return {}
    days = collections.defaultdict(lambda: dict.fromkeys(BUILD_COUNTS, 0))
    for raw in read_lines(Path(directory) / 'build-times.jsonl'):
        try:
            row = json.loads(raw)
            cell = days[local_day(float(row['at']))]
            cell['build_wait_s'] += float(row.get('waited_s') or 0)
            cell['build_s'] += float(row.get('ran_s') or 0)
        except (ValueError, KeyError, TypeError):
            continue
        cell['builds'] += 1
        cell['one_job'] += str(row.get('jobs')) == '1'
        try:  # rows from before the cache fields have none and are ignored
            rate, crates = row.get('cache_hit_rate'), int(row.get('cache_hits') or 0) + int(row.get('cache_misses') or 0)
            if row.get('fresh_target') is True and rate is not None and float(rate) < COLD_HIT_RATE and crates >= COLD_MIN_CRATES:
                cell['cold_builds'] += 1
                cell['cold_miss_s'] += float(row.get('cache_miss_compile_s') or 0)
        except (ValueError, TypeError):
            pass
    return {day: {key: round(value) for key, value in cell.items()} for day, cell in days.items()}


def no_build_compilations(state, today, directory=None, actors=None):
    """Return {actor: [compilations, seconds queued and run]} for today's `no-build` workers, from the build log.

    Every compilation passes through cargo.py, whatever started it: a hub sync gate, a check script, or the worker.
    `actors` maps an agent id to its actor record; the worker_actor hook writes it to worker-actors.json.
    """
    if actors is None:
        actors = read_json(flow_dir() / 'worker-actors.json', {})
    if directory is None:
        try:
            import build_storage
            directory = build_storage.build_lease_directory(MAIN)
        except Exception:  # the build log is optional
            return {}
    names = set()
    for agent, worker in (state.get('agents') or {}).items():
        if worker.get('nobuild') and worker.get('day') == today:
            record = actors.get(agent) or actors.get(agent.removeprefix('agent-')) or {}
            if record.get('actor'):
                names.add(record['actor'])
    found = {}
    for raw in read_lines(Path(directory) / 'build-times.jsonl') if names else []:
        try:
            row = json.loads(raw)
            if row.get('actor') in names and local_day(float(row['at'])) == today:
                cell = found.setdefault(row['actor'], [0, 0.0])
                cell[0] += 1
                cell[1] += float(row.get('waited_s') or 0) + float(row.get('ran_s') or 0)
        except (ValueError, KeyError, TypeError):
            continue
    return found


# Workers named for one Bead in a day before the Bead is flagged. bead-cycle allows two without a verified fix.
REPEAT_DISPATCHES = 3


def worker_flags(state, now, timing):
    """Flag worker turns spent on waits, workers with a large prompt, and compilations that queue."""
    flags = []
    today = local_day(now)
    cells = list((state.get('days', {}).get(today) or {}).values())
    count = {key: sum(cell.get(key, 0) for cell in cells) for key in (*WORKER_COUNTS, 'sub')}
    share = count['wait_cost'] / count['sub'] if count['sub'] else 0
    if share > WAIT_SHARE and count['wait_n'] >= WAIT_TURNS:
        flags.append(flag('worker-waits', f"workers spent {share:.0%} of their cost on {count['wait_n']} wait turns today; "
                          f"the harness moved {count['moved']} commands to the background. See Waiting in "
                          'bead-cycle references/environment.md', round(share, 2), WAIT_SHARE))
    dispatches = {}
    for worker in (state.get('agents') or {}).values():
        if worker.get('day') == today:
            for bead in worker.get('ids') or []:
                dispatches[bead] = dispatches.get(bead, 0) + 1
    repeated = sorted((bead for bead, total in dispatches.items() if total >= REPEAT_DISPATCHES),
                      key=lambda bead: (-dispatches[bead], bead))
    if repeated:
        detail = ', '.join(f'{bead} ({dispatches[bead]})' for bead in repeated[:4])
        flags.append(flag('repeat-dispatch', f'{len(repeated)} Beads had {REPEAT_DISPATCHES} or more workers today: {detail}; '
                          'stop after two dispatches without a verified fix (bead-cycle, Subagents)',
                          dispatches[repeated[0]], REPEAT_DISPATCHES - 1))
    compiled = no_build_compilations(state, today)
    if compiled:
        detail = ', '.join(f'{actor} ({count}, {seconds / 60:.0f} min)' for actor, (count, seconds) in sorted(compiled.items()))
        flags.append(flag('no-build-compiled', f'{len(compiled)} no-build workers compiled today: {detail}; '
                          'they count against the build slots (bead-cycle references/environment.md, Pacing and limits)',
                          len(compiled), 0))
    builds = timing.get(today) or {}
    waited, ran = builds.get('build_wait_s', 0), builds.get('build_s', 0)
    share = waited / (waited + ran) if waited + ran else 0
    if share > BUILD_WAIT_SHARE and waited >= BUILD_WAIT_MINUTES * 60:
        flags.append(flag('build-queue', f"{builds.get('builds', 0)} compilations queued {waited / 60:.0f} min and ran "
                          f"{ran / 60:.0f} min today; {builds.get('one_job', 0)} ran with one job",
                          round(share, 2), BUILD_WAIT_SHARE))
    if builds.get('cold_builds'):
        flags.append(flag('cold-build-cache', f"{builds['cold_builds']} compilations ran in a fresh target with under "
                          f"{COLD_HIT_RATE:.0%} cache hits today and spent {builds.get('cold_miss_s', 0) / 60:.0f} min "
                          'compiling cache misses; check that the shared build cache is reachable',
                          builds['cold_builds'], 0))
    return flags


def probe_beads(now):
    """Time one cheap read of the tracker. Return the sample, or None when bd cannot run at all."""
    load = round(os.getloadavg()[0], 2)
    started = time.monotonic()
    try:
        done = subprocess.run(PROBE_COMMAND, capture_output=True, timeout=PROBE_TIMEOUT, cwd=MAIN)
    except subprocess.TimeoutExpired:
        return {'at': round(now), 'seconds': None, 'ok': False, 'load1': load}
    except OSError:
        return None
    return {'at': round(now), 'seconds': round(time.monotonic() - started, 2), 'ok': done.returncode == 0, 'load1': load}


def record_probe(state, now):
    """Add one probe to the bounded series. A failed probe never raises."""
    try:
        sample = probe_beads(now)
    except Exception:  # the probe is advisory; --update goes on without it
        sample = None
    series = [item for item in state.get('probes', []) if now - item['at'] < PROBE_KEEP]
    state['probes'] = (series + ([sample] if sample else []))[-PROBE_MAX:]


def probe_stats(probes, now):
    """Return the last sample, the median seconds of the last day's answered probes, and the recent timeouts."""
    day = [item for item in probes or [] if now - item['at'] < 86400]
    seconds = sorted(item['seconds'] for item in day if item['seconds'] is not None and item.get('ok', True))
    median = (seconds[len(seconds) // 2] + seconds[(len(seconds) - 1) // 2]) / 2 if seconds else None
    # A failed read, such as a refused connection, counts with the timeouts: both mean bd did not answer.
    recent = sum(1 for item in day if (item['seconds'] is None or not item.get('ok', True))
                 and now - item['at'] < PROBE_TIMEOUT_HOURS * 3600)
    return {'last': (probes or [None])[-1], 'median': median, 'count': len(day), 'timeouts': recent}


def probe_flags(probes, now):
    """Flag a day median above PROBE_MEDIAN_SECONDS, or a probe that timed out or failed within PROBE_TIMEOUT_HOURS."""
    stats = probe_stats(probes, now)
    flags = []
    if stats['median'] is not None and stats['median'] > PROBE_MEDIAN_SECONDS:
        flags.append(flag('bd-latency', f"a bd read took a median {stats['median']:.1f} s over {stats['count']} probes "
                          'in 24 h; check the Dolt server on the Mac mini', round(stats['median'], 1), PROBE_MEDIAN_SECONDS))
    if stats['timeouts']:
        flags.append(flag('bd-timeout', f"{stats['timeouts']} bd probes failed or timed out after {PROBE_TIMEOUT} s in "
                          f'{PROBE_TIMEOUT_HOURS} h; check the Dolt server on the Mac mini', stats['timeouts'], 0))
    return flags


def stale_flags(hosts, sessions, now):
    """Flag a host whose flow file is old while it holds a live session lease: its launcher loop does not refresh."""
    live = {host for _mode, host in sessions or []}
    flags = []
    for name, data in hosts.items():
        age = (now - data.get('updated', 0)) / 60
        if name != HOST and name in live and age > STALE_MINUTES:
            flags.append(flag(f'stale-flow:{name}', f"{name.split('.')[0]} runs a session but its flow data is {age:.0f} min "
                              'old; restart that session with scripts/goal', round(age), STALE_MINUTES))
    return flags


def flag(key, text, value, threshold):
    return {'key': key, 'text': text, 'value': value, 'threshold': threshold, 'host': HOST}


def session_flags(state, now):
    """Flag sessions that poll, spin, or wait on a question, from the per-hour session counts."""
    flags = []
    hours = [(datetime.fromtimestamp(now) - timedelta(hours=back)).strftime('%Y-%m-%dT%H')
             for back in range(1, SPIN_HOURS + 1)]
    for session, record in state.get('sessions', {}).items():
        cells = state.get('hours', {}).get(session, {})
        name = f"{record.get('mode', 'other')} session {session[:8]}"
        polls = max((cells.get(hour, [0, 0, 0])[1] for hour in hours[:3]), default=0)
        if polls > POLLS_PER_HOUR:
            flags.append(flag(f'polling:{session[:8]}', f'{name} ran {polls} gate-script calls in one hour',
                              polls, POLLS_PER_HOUR))
        window = [cells[hour] for hour in hours if hour in cells]
        spent = sum(cell[0] for cell in window)
        if len(window) == SPIN_HOURS and spent > SPIN_COST and not any(cell[2] for cell in window):
            flags.append(flag(f'spinning:{session[:8]}',
                              f'{name} used {spent / 1e6:.0f}M weighted tokens in {SPIN_HOURS} h '
                              'with no Bead closed and no commit', round(spent), SPIN_COST))
        asked = record.get('question')
        if asked:
            waited = (now - datetime.fromisoformat(asked.replace('Z', '+00:00')).timestamp()) / 60
            if QUESTION_MINUTES < waited < 24 * 60:
                flags.append(flag(f'question:{session[:8]}', f'{name} has waited {waited:.0f} min for an answer',
                                  round(waited), QUESTION_MINUTES))
    return flags


def host_flags(state, now, timing):
    """Return the inefficiencies measured on this host."""
    flags = session_flags(state, now) + worker_flags(state, now, timing) + probe_flags(state.get('probes'), now)
    try:
        import goal_gate
        flags += stale_flags(host_files(), goal_gate.session_leases(), now)
    except Exception:  # the lease store is advisory here; the other flags still stand
        pass
    today = timing.get(local_day(now)) or {}
    share, _ = wait_share(today)
    if (share is not None and share > ADMIT_SHARE and today.get('admit_s', 0) >= ADMIT_MINUTES * 60) or today.get('timeouts'):
        flags.append(flag('slot-wait', f"clients waited {today.get('admit_s', 0) / 60:.0f} min for capacity today "
                          f"({share_text(today)} of trial time), {today.get('timeouts', 0)} timeouts",
                          None if share is None else round(share, 2), ADMIT_SHARE))
    try:
        import host_capacity
        capacity = host_capacity.measure()
        for actor, entry in (capacity.get('reservations') or {}).items():
            idle = (now - entry.get('at', now)) / 60
            if idle > RESERVATION_MINUTES and not (capacity.get('actors') or {}).get(actor):
                flags.append(flag(f'reservation:{actor}', f'{actor} has held a slot reservation for {idle:.0f} min '
                                  'with no client', round(idle), RESERVATION_MINUTES))
    except Exception:  # capacity is advisory here; the other flags still stand
        pass
    for name, label in (('limit-stops.jsonl', 'usage-limit stop'), ('launcher.jsonl', 'launcher override')):
        events = [json.loads(raw) for raw in read_lines(flow_dir() / name)]
        recent = [event for event in events if now - event.get('at', 0) < 86400 and event.get('host') == HOST
                  and (name != 'launcher.jsonl' or event.get('event') == 'override')]
        if recent:
            detail = '; '.join(sorted({str(event.get('reason') or event.get('actor') or '') for event in recent}))[:120]
            flags.append(flag(name.split('.')[0], f'{len(recent)} {label}s in 24 h: {detail}', len(recent), 0))
    goldens = git(['status', '--porcelain', 'docs/trial-goldens'], MAIN).splitlines()
    if goldens:
        flags.append(flag('goldens', f'{len(goldens)} trial goldens are not committed; other hosts cannot use them',
                          len(goldens), 0))
    try:
        import friction
        kinds = friction.recent_count(now)
        if kinds:
            detail = ', '.join(f'{kind} {count}' for kind, count in kinds.most_common())
            flags.append(flag('friction', f'{sum(kinds.values())} friction notes in 24 h ({detail}); '
                              'review them with python3 scripts/friction.py list', sum(kinds.values()), 0))
    except Exception:  # the friction log is advisory here; the other flags still stand
        pass
    merged = set(git(['branch', '--merged', 'HEAD', '--format=%(refname)'], MAIN).split())
    trees = [line.split(' ', 1)[1] for line in git(['worktree', 'list', '--porcelain'], MAIN).splitlines()
             if line.startswith('branch ')]
    stale = sum(1 for branch in trees[1:] if branch in merged)
    if stale > MERGED_WORKTREES:
        flags.append(flag('worktrees', f'{stale} worktrees hold only merged work; '
                          'run python3 scripts/claim_reap.py worktrees', stale, MERGED_WORKTREES))
    return flags


def read_lines(path):
    try:
        return [raw for raw in Path(path).read_text().splitlines() if raw.strip()]
    except OSError:
        return []


def git(arguments, cwd=None):
    return subprocess.run(['git', *arguments], capture_output=True, text=True, cwd=cwd or MAIN).stdout


def session_hours(state):
    """Count the hours in which each mode's sessions were active, per day."""
    days = collections.defaultdict(collections.Counter)
    for session, cells in state.get('hours', {}).items():
        mode = (state.get('sessions', {}).get(session) or {}).get('mode') or 'other'
        for hour in cells:
            days[hour[:10]][mode] += 1
    return {day: dict(counts) for day, counts in days.items()}


def update(notify=False, now=None):
    """Refresh this host's flow file from its transcripts, timing log, and working state."""
    now = now or time.time()
    directory = flow_dir()
    state = read_json(directory / f'{HOST}.state.json', {})
    oldest = (datetime.fromtimestamp(now) - timedelta(days=HORIZON_DAYS)).strftime('%Y-%m-%d')
    kept = {}
    if state.get('schema') != SCHEMA:
        # Transcripts older than the horizon are not read again, so their days keep the costs of the old schema.
        kept = {day: cell for day, cell in state.get('days', {}).items() if day <= oldest}
        state = {'schema': SCHEMA, **{key: state[key] for key in ('notified', 'load', 'probes') if key in state}}
    update_transcripts(state, now=now)
    state.setdefault('days', {}).update(kept)
    for session in list(state.get('hours', {})):
        state['hours'][session] = {hour: cell for hour, cell in state['hours'][session].items() if hour >= oldest}
    timing = timing_days()
    for day, cell in build_days().items():
        timing.setdefault(day, {}).update(cell)
    sample = state.setdefault('load', {}).setdefault(local_day(now), [0.0, 0])
    sample[0], sample[1] = round(sample[0] + os.getloadavg()[0] / (os.cpu_count() or 1), 3), sample[1] + 1
    state['load'] = {day: cell for day, cell in state['load'].items() if day >= oldest}
    state['buckets'] = {day: cell for day, cell in state.get('buckets', {}).items() if day >= oldest}
    state['agents'] = {name: item for name, item in state.get('agents', {}).items() if item['day'] >= oldest}
    record_probe(state, now)
    flags = host_flags(state, now, timing)
    notified = state.setdefault('notified', {})
    today = local_day(now)
    fresh = [item for item in flags if notified.get(item['key']) != today]
    for item in fresh:
        notified[item['key']] = today
    write_json(directory / f'{HOST}.state.json', state)
    write_json(directory / f'{HOST}.json', {
        'host': HOST, 'schema': SCHEMA, 'updated': round(now), 'days': state.get('days', {}), 'session_hours': session_hours(state),
        'timing': timing, 'buckets': bucket_days(state), 'probes': state.get('probes', []), 'load': {day: round(total / count, 2) for day, (total, count) in state['load'].items()},
        'flags': flags})
    if notify and sys.platform == 'darwin':
        for item in fresh[:3]:
            text = item['text'].replace('\\', ' ').replace('"', "'")
            subprocess.run(['osascript', '-e', f'display notification "{text}" with title "Kuluu flow flag"'],
                           capture_output=True, timeout=10)
    return flags


# --- repository and tracker measurements ---------------------------------------------------------

def scorecard_days(since):
    """Return per-day row transitions, from the scorecard at each day's last first-parent commit.

    Each day's counts are cached by commit pair, because loading a revision reads every shard from Git.
    """
    log = git(['log', '--first-parent', '--reverse', '--format=%cs %H', '--',
               scorecard_store.SHARD_DIR, scorecard_store.LEGACY_FILE]).splitlines()
    last = {}
    for line in log:
        day, commit = line.split()
        last[day] = commit
    cache_path = flow_dir() / 'scorecard-days.json'
    cache = read_json(cache_path, {})
    days, previous, rows_before, dirty = {}, None, None, False
    for day in sorted(last):
        commit = last[day]
        if day >= since and previous:
            key = f'{previous}..{commit}'
            if 'unsettled' not in cache.get(key, {}):
                if rows_before is None or rows_before[0] != previous:
                    rows_before = (previous, row_states(previous))
                rows_now = (commit, row_states(commit))
                cache[key] = transitions(rows_before[1], rows_now[1])
                rows_before, dirty = rows_now, True
            days[day] = cache[key]
        previous = commit
    if dirty:
        write_json(cache_path, cache)
    return days


def row_states(revision):
    return {f"{row.get('family')}\t{row.get('scenario')}": {key: row.get(key) for key in ('status', 'reason_class', 'bead')}
            for row in scorecard_store.load_at(revision, MAIN)['rows']}


def unsettled(row):
    """Whether the row still needs work."""
    return row['status'] != 'excluded' and not parity_scorecard.settled(row)


def transitions(before, after):
    """Count the row movements between two scorecard snapshots.

    `born_settled_beads` counts the new, already settled rows per owning Bead; `settled_counts` reads it.
    """
    counts = collections.Counter(rows=len(after), unsettled=sum(map(unsettled, after.values())))
    born = collections.Counter()
    for key, row in after.items():
        status, old = row['status'], before.get(key)
        if old is None:
            counts['born_matched' if status == 'matched' else 'born_open' if status in OPEN else 'born_other'] += 1
            if unsettled(row):
                counts['born_unsettled'] += 1
            elif status != 'excluded':
                born[row.get('bead') or ''] += 1
            continue
        if old['status'] in OPEN and status == 'matched':
            counts['fixed'] += 1
        elif old['status'] == 'matched' and status in OPEN:
            counts['regressed'] += 1
        if unsettled(old) and parity_scorecard.settled(row):
            counts['settled_open'] += 1
        elif parity_scorecard.settled(old) and unsettled(row):
            counts['reopened'] += 1
    counts['removed'] = sum(1 for key in before if key not in after)
    return {**counts, 'born_settled_beads': dict(born)}


def settled_counts(cell, bugs):
    """Return a day's settled rows by source. `born_fixed` is None when the tracker did not name the bug Beads."""
    born = cell.get('born_settled_beads') or {}
    fixed = None if bugs is None else sum(count for bead, count in born.items() if bead in bugs)
    return {'settled': cell.get('settled_open', 0) + (fixed or 0), 'settled_open': cell.get('settled_open', 0),
            'born_fixed': fixed, 'born_checked': sum(born.values()) - (fixed or 0),
            'born_unsettled': cell.get('born_unsettled', 0), 'reopened': cell.get('reopened', 0)}


def bead_sql(query):
    """Return the records of one tracker query, or None when the tracker is unreachable."""
    environment = {**os.environ, 'BEADS_DIR': os.environ.get('BEADS_DIR') or str(MAIN / '.beads')}
    try:
        result = subprocess.run(['bd', 'sql', '--json', query], capture_output=True, text=True, timeout=60,
                                env=environment)
        return json.loads(result.stdout) if result.returncode == 0 else None
    except (OSError, ValueError, subprocess.SubprocessError):
        return None


def bug_beads():
    """Return the ids of the bug Beads, or None when the tracker is unreachable."""
    records = bead_sql("select id from issues where issue_type = 'bug'")
    return None if records is None else {record['id'] for record in records}


def bead_days(since):
    """Return Beads created and closed per local day and actor kind, or None when the tracker is unreachable."""
    query = ("select date_format(created_at,'%Y-%m-%dT%H:00:00Z') h, substring_index(actor,'-',1) k, event_type e, "
             f"count(*) n from events where event_type in ('created','closed') and created_at >= '{since}' - interval 1 day "
             'group by h, k, e')
    records = bead_sql(query)
    if records is None:
        return None
    days = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
    for record in records:
        kind = record['k'] if record['k'] in ('survey', 'implement') else 'other'
        days[local_day(record['h'])][kind][record['e']] += int(record['n'])
    return {day: {kind: dict(counts) for kind, counts in kinds.items()} for day, kinds in days.items() if day >= since}


def commit_days(since):
    """Return first-parent commits per day and how many touch Rust source."""
    days = collections.defaultdict(lambda: {'commits': 0, 'rust': 0})
    day, rust = None, False
    log = git(['log', '--first-parent', f'--since={since} 00:00', '--format=%x01%cs', '--name-only'])
    for line in [*log.splitlines(), '\x01']:
        if line.startswith('\x01'):
            if day:
                days[day]['commits'] += 1
                days[day]['rust'] += rust
            day, rust = line[1:], False
        elif line.endswith('.rs'):
            rust = True
    return dict(days)


def host_files():
    """Return one host flow file for this host and one for each peer.

    A directory holds the files of one machine. A machine whose hostname changed leaves a file for each
    name, and each file counts the same transcripts, so only the newest file of a directory is read.
    """
    found = {}
    for directory in [flow_dir(), *peer_dirs()]:
        newest = None
        for path in sorted(Path(directory).glob('*.json')) if Path(directory).is_dir() else []:
            data = read_json(path, None)
            if isinstance(data, dict) and data.get('host') and 'days' in data:
                if newest is None or data.get('updated', 0) > newest.get('updated', 0):
                    newest = data
        if newest:
            found.setdefault(newest['host'], newest)
    return found


def current_flags(hosts, now):
    """Return the flags of each host file written today. An older file's flags describe a finished day."""
    return [item for host in hosts.values() if local_day(host.get('updated', 0)) == local_day(now)
            for item in host.get('flags') or []]


def collect(since, now=None):
    """Join the host files with the repository and tracker counts into one report."""
    now = now or time.time()
    hosts = host_files()
    rows, beads, commits = scorecard_days(since), bead_days(since), commit_days(since)
    bugs, left = bug_beads(), None
    names = set(rows) | set(commits) | {day for host in hosts.values() for day in host['days'] if day >= since}
    days = []
    for day in sorted(names):
        tokens = {mode: collections.Counter() for mode in MODES}
        models, hours, timing = collections.Counter(), collections.Counter(), collections.Counter()
        timed = collections.Counter()  # session hours of the hosts that record worker seconds
        for host in hosts.values():
            for mode, cell in (host['days'].get(day) or {}).items():
                if host.get('schema') != SCHEMA:  # an older host file holds model-blind costs only
                    blind = sum(cell.get(kind, 0) * LEGACY_WEIGHTS[kind] for kind in KINDS)
                    cell = {**cell, 'cost': blind, 'unpriced': blind}
                tokens.setdefault(mode, collections.Counter()).update(
                    {key: cell.get(key, 0) for key in (*KINDS, 'sub', 'cost', 'unpriced', 'worker_s', *WORKER_COUNTS)})
                models.update(cell.get('models') or {})
            hours.update((host.get('session_hours') or {}).get(day) or {})
            if host.get('schema') == SCHEMA:
                timed.update((host.get('session_hours') or {}).get(day) or {})
            timing.update((host.get('timing') or {}).get(day) or {})
        cost = {mode: cell['cost'] for mode, cell in tokens.items()}
        total = sum(cost.values())
        unpriced = sum(cell['unpriced'] for cell in tokens.values())
        fixed = (rows.get(day) or {}).get('fixed', 0)
        settled = settled_counts(rows.get(day) or {}, bugs)
        left = (rows.get(day) or {}).get('unsettled', left)
        closed = None if beads is None else sum(cell.get('closed', 0) for cell in beads.get(day, {}).values())
        workers = {key: round(sum(cell.get(key, 0) for cell in tokens.values())) for key in (*WORKER_COUNTS, 'sub')}
        buckets = {}
        for host in hosts.values():
            for name, cell in ((host.get('buckets') or {}).get(day) or {}).items():
                buckets.setdefault(name, collections.Counter()).update(cell)
        load = {name.split('.')[0]: (host.get('load') or {})[day] for name, host in hosts.items()
                if day in (host.get('load') or {})}
        days.append({
            'day': day, **{key: (rows.get(day) or {}).get(key, 0)
                           for key in ('fixed', 'regressed', 'born_matched', 'born_open', 'rows')},
            **settled, 'unsettled': left, 'closed': closed,
            'tokens_per_settled': round(total / settled['settled']) if settled['settled'] and total else None,
            'tokens_per_closed': round(total / closed) if closed and total else None,
            'beads': None if beads is None else beads.get(day, {}),
            'tokens': {mode: dict(cell) for mode, cell in tokens.items()},
            'weighted': {mode: round(value) for mode, value in cost.items()}, 'weighted_total': round(total),
            'list_usd': round(dollars(total), 2), 'unpriced_share': round(unpriced / total, 3) if total else None,
            'worker_share': round(sum(cell.get('sub', 0) for cell in tokens.values()) / total, 3) if total else None,
            'workers_at_once': {mode: round(cell['worker_s'] / 3600 / timed[mode], 2)
                                for mode, cell in tokens.items() if timed.get(mode)},
            'models': {label: round(value) for label, value in models.most_common()},
            'tokens_per_fixed': round(total / fixed) if fixed and total else None,
            'session_hours': dict(hours), 'trial_s': timing.get('trial_s', 0), 'admit_s': timing.get('admit_s', 0),
            'timeouts': timing.get('timeouts', 0), **(commits.get(day) or {'commits': 0, 'rust': 0}),
            'worker_counts': {key: workers[key] for key in WORKER_COUNTS},
            'wait_share': round(workers['wait_cost'] / workers['sub'], 3) if workers['sub'] else None,
            'builds': {key: timing.get(key, 0) for key in BUILD_COUNTS}, 'load': load,
            'buckets': {name: {**{key: round(cell.get(key, 0)) for key in BUCKET_COUNTS},
                               'none': round(cell.get('workers', 0) - cell.get('either', 0))}
                        for name, cell in sorted(buckets.items(), key=lambda item: bucket_order(item[0]))}})
    flags = current_flags(hosts, now)
    report = {'generated': round(now), 'host': HOST,
              'hosts': {name: {'age_min': round((now - host.get('updated', 0)) / 60),
                               'current': host.get('schema') == SCHEMA} for name, host in hosts.items()},
              'days': days, 'flags': flags, 'unit_usd': UNIT_USD,
              'bd_probe': {name.split('.')[0]: probe_stats(host.get('probes'), now) for name, host in hosts.items()
                           if host.get('probes')}}
    midnight = datetime.fromtimestamp(now).replace(hour=0, minute=0, second=0, microsecond=0).timestamp()
    report['servers'] = server_stats(midnight, now)
    report['trial'] = trial_status(report, now)
    report['decisions'] = decision_log(report['trial'])
    return report


def decision_log(trial):
    """Return the decisions and questions from scripts/decisions.py, with the trial's workflow changes, newest first."""
    import decisions
    entries = [{**entry, 'source': 'decisions.jsonl'} for entry in decisions.load()]
    for change in (trial_file() or {}).get('changes') or []:
        entries.append({'date': change.get('date'), 'kind': 'workflow change', 'text': change.get('change', ''),
                        'source': 'trial.json'})
    return sorted(entries, key=lambda entry: (entry.get('date') or '', entry.get('n') or 0), reverse=True)


# --- servers -------------------------------------------------------------------------------------

SERVER_TIMES = 'server-times.jsonl'
CLIENT_LAUNCHES = 'client-launches.jsonl'
SHARED_AUTH_PORT, LOCK_AUTH_PORT, LOCAL_AUTH_PORT, LOCAL_SLOTS = 58431, 59431, 57431, 8


def server_class(auth_port):
    """Name the server behind a loopback auth port: `shared`, `lock`, `local`, or `other`."""
    try:
        port = int(auth_port)
    except (TypeError, ValueError):
        return 'other'
    if port == SHARED_AUTH_PORT:
        return 'shared'
    if port == LOCK_AUTH_PORT:
        return 'lock'
    slot, rest = divmod(port - LOCAL_AUTH_PORT, 10)
    return 'local' if rest == 0 and 0 <= slot < LOCAL_SLOTS else 'other'


def log_launch(side, auth_port, **fields):
    """Record one client launch and its server class. The launchers call this; it never raises."""
    append_event(CLIENT_LAUNCHES, side=side, server=server_class(auth_port), actor=os.environ.get('BEADS_ACTOR'), **fields)


def flow_events(name):
    """Return the records of one flow log from this host and each peer host."""
    events = []
    for directory in [flow_dir(), *peer_dirs()]:
        for raw in read_lines(Path(directory) / name):
            try:
                events.append(json.loads(raw))
            except ValueError:
                continue
    return events


def server_stats(first, last, servers=None, launches=None):
    """Summarize local server stacks and client launches between two Unix times.

    A hold runs from a `start` record to the next `stop` of the same project on the same host.
    A hold with no `stop` counts up to `last`.
    """
    servers = flow_events(SERVER_TIMES) if servers is None else servers
    launches = flow_events(CLIENT_LAUNCHES) if launches is None else launches
    hosts, reasons, zones, opened = {}, collections.Counter(), collections.Counter(), {}

    def cell(host):
        return hosts.setdefault(str(host).split('.')[0], {'stack_h': 0.0, 'idle_h': 0.0, 'start_min': 0.0, 'holds': 0,
                                                          'edges': []})

    def close(key, end):
        begin = opened.pop(key, None)
        if begin is not None and end > first and begin < last:
            entry = cell(key[0])
            entry['stack_h'] += (min(end, last) - max(begin, first)) / 3600
            entry['edges'] += [(max(begin, first), 1), (min(end, last), -1)]

    for event in sorted(servers, key=lambda item: item.get('at', 0)):
        key, at = (event.get('host'), event.get('project')), event.get('at', 0)
        if event.get('event') == 'start':
            close(key, at)
            opened[key] = at
            if first <= at < last:
                entry = cell(key[0])
                entry['holds'] += 1
                entry['start_min'] += (event.get('start_s') or 0) / 60
                reasons[event.get('why') or 'unstated'] += 1
                if event.get('zones'):
                    zones[event['zones']] += 1
        elif event.get('event') == 'stop':
            close(key, at)
            if first <= at < last:
                cell(key[0])['idle_h'] += (event.get('idle_s') or 0) / 3600
    for key in list(opened):
        close(key, last)
    for entry in hosts.values():
        level = peak = 0
        for _, step in sorted(entry.pop('edges')):
            level += step
            peak = max(peak, level)
        entry.update(peak=peak, mean=round(entry['stack_h'] * 3600 / (last - first), 2) if last > first else 0,
                     stack_h=round(entry['stack_h'], 2), idle_h=round(entry['idle_h'], 2),
                     start_min=round(entry['start_min'], 1))
    actors = {}
    for event in launches:
        if first <= event.get('at', 0) < last and event.get('actor'):
            actors.setdefault(event['actor'], set()).add(event.get('server') or 'other')
    mix = collections.Counter('local' if 'local' in used else 'lock' if 'lock' in used else
                              'shared' if 'shared' in used else 'other' for used in actors.values())
    return {'hosts': hosts, 'reasons': dict(reasons.most_common()), 'zones': dict(zones.most_common()),
            'actors': dict(mix)}


def servers_text(stats):
    """Return the FLOW servers line for one day."""
    hosts = '; '.join(
        f"{name} {cell['stack_h']:.1f} stack-h in {cell['holds']} holds (mean {cell['mean']:.1f}, peak {cell['peak']}), "
        f"idle {cell['idle_h']:.1f} h, starts {cell['start_min']:.0f} min" for name, cell in sorted(stats['hosts'].items()))
    reasons = ', '.join(f'{name} {count}' for name, count in stats['reasons'].items())
    zones = ', '.join(f'{name} {count}' for name, count in stats.get('zones', {}).items())
    total = sum(stats['actors'].values())
    mix = ', '.join(f"{name} {stats['actors'][name] / total:.0%}" for name in ('shared', 'local', 'lock', 'other')
                    if stats['actors'].get(name)) if total else 'no launches recorded'
    return (f"FLOW servers today: {hosts or 'no local stacks'}" + (f'; why: {reasons}' if reasons else '')
            + (f'; zones: {zones}' if zones else '')
            + f'; actors that launched a client ({total}): {mix}')


# --- trial ---------------------------------------------------------------------------------------

def trial_file():
    return read_json(os.environ.get('KULUU_TRIAL_FILE') or ROOT / '.agents' / 'goals' / 'trial.json', None)


def window_stats(days, first, last):
    """Return the per-day means over the days from `first` up to, not including, `last`."""
    chosen = [day for day in days if first <= day['day'] < last]
    if not chosen:
        return None
    fixed = sum(day['fixed'] for day in chosen)
    tokens = sum(day['weighted_total'] for day in chosen)
    daily = [day['weighted_total'] / day['fixed'] for day in chosen if day['fixed'] and day['weighted_total']]
    born = sum(day.get('born_matched', 0) + day.get('born_open', 0) for day in chosen)
    settled = sum(day.get('settled', 0) for day in chosen)
    closed = sum(day.get('closed') or 0 for day in chosen)
    return {'days': len(chosen), 'fixed_rows_per_day': round(fixed / len(chosen), 1),
            'regressed_rows_per_day': round(sum(day['regressed'] for day in chosen) / len(chosen), 1),
            'tokens_per_fixed_row': round(tokens / fixed) if fixed and tokens else None,
            'tokens_per_fixed_row_min': round(min(daily)) if daily else None,
            'tokens_per_fixed_row_max': round(max(daily)) if daily else None,
            'new_rows_per_day': round(born / len(chosen), 1),
            'settled_rows_per_day': round(settled / len(chosen), 1), 'closed_beads_per_day': round(closed / len(chosen), 1),
            'tokens_per_settled_row': round(tokens / settled) if settled and tokens else None,
            'unsettled_rows': chosen[-1].get('unsettled'),
            'list_usd_per_fixed_row': round(dollars(tokens / fixed), 2) if fixed and tokens else None,
            'weighted_tokens_per_day': round(tokens / len(chosen))}


def rule_state(rule):
    """The rule's printed state: pass, inconclusive, FAIL, or no value."""
    if rule['pass'] is None:
        return 'no value'
    return rule.get('state') or ('pass' if rule['pass'] else 'FAIL')


def change_segments(days, trial, today):
    """Per-day means between consecutive recorded changes, so each change shows the rates before and after it.

    The first segment starts at the trial start. The last one runs to today, past the end date.
    """
    marks = sorted((entry['date'], entry.get('change', '')) for entry in trial.get('changes') or [])
    starts = [(trial['start'], 'trial start')] + [mark for mark in marks if mark[0] > trial['start']]
    segments = []
    for index, (first, change) in enumerate(starts):
        last = starts[index + 1][0] if index + 1 < len(starts) else today
        segments.append({'from': first, 'change': change, 'stats': window_stats(days, first, last)})
    return segments


def trial_status(report, now=None):
    """Apply the trial's keep rule to its complete days. The decision is final only after the end date."""
    trial = trial_file()
    if not trial:
        return None
    today = local_day(now or time.time())
    end = trial['end']
    stats = window_stats(report['days'], trial['start'], min(end, today))
    base = trial.get('baseline') or {}
    rules = []
    if stats:
        for key, better, label in (('fixed_rows_per_day', 'high', 'fixed rows per day'),
                                   ('regressed_rows_per_day', 'low', 'regressed rows per day'),
                                   ('tokens_per_fixed_row', 'low', 'weighted tokens per fixed row')):
            limit, value = base.get(key), stats.get(key)
            passed = None if limit is None or value is None else (value >= limit if better == 'high' else value <= limit)
            rule = {'rule': label, 'value': value, 'baseline': limit,
                    'needs': 'at least' if better == 'high' else 'at most', 'pass': passed}
            # The baseline mixed survey and implement work, so a token cost inside its daily range proves nothing.
            ceiling = base.get('tokens_per_fixed_row_max') if key == 'tokens_per_fixed_row' else None
            if passed is False and ceiling is not None and value <= ceiling:
                rule.update({'pass': True, 'state': 'inconclusive', 'range_max': ceiling})
            rules.append(rule)
    ended = today >= end
    started = today >= trial['start']
    if not started:
        decision = 'not started'
    elif not rules or any(rule['pass'] is None for rule in rules):
        decision = 'no data' if not ended else 'undecided: a rule has no value'
    else:
        decision = 'keep' if all(rule['pass'] for rule in rules) else 'revert'
        if decision == 'keep' and any(rule.get('state') == 'inconclusive' for rule in rules):
            decision = 'keep (token cost inconclusive)'
    elapsed = (date.fromisoformat(min(today, end)) - date.fromisoformat(trial['start'])).days
    return {'name': trial.get('name'), 'start': trial['start'], 'end': end, 'ended': ended, 'started': started,
            'day': max(0, min(elapsed + (not ended), (date.fromisoformat(end) - date.fromisoformat(trial['start'])).days)),
            'length': (date.fromisoformat(end) - date.fromisoformat(trial['start'])).days,
            'stats': stats, 'rules': rules, 'decision': decision, 'final': ended, 'recorded': trial.get('verdict'),
            'baseline_window': base.get('window'), 'baseline': base, 'segments': change_segments(report['days'], trial, today)}


def gates_pass():
    """Run the census and handoff gates; the verdict needs both to pass at the cutoff."""
    results = []
    environment = {**os.environ, 'BEADS_DIR': os.environ.get('BEADS_DIR') or str(MAIN / '.beads')}
    for command in (['scripts/parity_scorecard.py', '--check-census', '--summary'], ['scripts/handoff_audit.py']):
        result = subprocess.run([sys.executable, *command], capture_output=True, text=True, cwd=ROOT, env=environment)
        results.append((' '.join(command), result.returncode == 0))
    return results


# --- views ---------------------------------------------------------------------------------------

def bucket_order(name):
    return BUCKETS.index(name) if name in BUCKETS else len(BUCKETS)


def millions(value):
    return '-' if not value else f'{value / 1e6:.1f}M' if value < 1e9 else f'{value / 1e9:.2f}G'


def trial_text(trial):
    if not trial:
        return 'no trial file'
    if not trial['started']:
        return f"{trial['name']} starts {trial['start']}"
    rules = '; '.join(f"{rule['rule']} {rule['value']} ({rule['needs']} {rule['baseline']}: {rule_state(rule)})"
                      for rule in trial['rules'])
    stage = 'ended' if trial['ended'] else f"day {trial['day']} of {trial['length']}"
    word = 'verdict' if trial['final'] else 'running verdict'
    return f"{trial['name']}, {stage}, ends {trial['end']}; {word} {trial['decision']}" + (f': {rules}' if rules else '')


def rows_text(day):
    """Describe a day's row work: what is left first, then what moved."""
    left = '?' if day.get('unsettled') is None else day['unsettled']
    born = ('unknown, tracker not reachable' if day.get('born_fixed') is None else f"{day['born_fixed']} added with their fix")
    return (f"{left} unsettled left; settled {day.get('settled', 0)} ({day.get('settled_open', 0)} open before, {born}), "
            f"reopened {day.get('reopened', 0)}, added unsettled {day.get('born_unsettled', 0)}; "
            f"{day.get('born_checked', 0)} more rows added already settled")


def summary_lines(report):
    """Return the FLOW lines that a session copies into its batch report."""
    today = local_day(report['generated'])
    day = next((item for item in report['days'] if item['day'] == today), None) or {
        'fixed': 0, 'regressed': 0, 'born_matched': 0, 'born_open': 0, 'beads': {}, 'weighted': {},
        'weighted_total': 0, 'worker_share': None, 'trial_s': 0, 'admit_s': 0, 'timeouts': 0,
        'worker_counts': {}, 'wait_share': None, 'builds': {}, 'load': {}, 'buckets': {}}
    ages = ', '.join(f"{name.split('.')[0]} data {info['age_min']} min old"
                     + ('' if info['current'] else ' and model-blind (run flow_report.py --update there)')
                     for name, info in report['hosts'].items())
    lines = [f"FLOW {today}: {ages or 'no host data; run flow_report.py --update'}",
             f'FLOW rows today: {rows_text(day)}']
    if day['beads'] is None:
        lines.append('FLOW beads today: tracker not reachable')
    else:
        lines.append('FLOW beads today: ' + '; '.join(
            f"{kind} closed {(day['beads'].get(kind) or {}).get('closed', 0)}, "
            f"created {(day['beads'].get(kind) or {}).get('created', 0)}" for kind in MODES))
    total = day['weighted_total']
    shares = ', '.join(f"{mode} {day['weighted'].get(mode, 0) / total:.0%}" for mode in MODES) if total else 'none'
    unpriced = day.get('unpriced_share') or 0
    lines.append(f"FLOW tokens today: {millions(total)} weighted, ${dollars(total):,.0f} at list price ({shares}; workers "
                 f"{'-' if day['worker_share'] is None else format(day['worker_share'], '.0%')}); "
                 f"{millions(day.get('tokens_per_settled'))} per settled row, {millions(day.get('tokens_per_closed'))} per closed Bead"
                 + (f'; {unpriced:.0%} from models without a list price' if unpriced >= 0.005 else ''))
    at_once = ', '.join(f'{mode} {value:.1f}' for mode, value in (day.get('workers_at_once') or {}).items())
    lines.append(f"FLOW workers today: mean at once per session, {at_once or 'no session hours'}")
    lines.append(f"FLOW slots today: paired trials {day['trial_s'] / 3600:.1f} h, capacity wait "
                 f"{share_text(day)}, timeouts {day['timeouts']} (single verb calls counted from {CALL_TIMING_SINCE}; "
                 'earlier days counted script mode only)')
    count, builds = day['worker_counts'], day['builds']
    if count.get('turns'):
        lines.append(f"FLOW worker waits today: {count['wait_n']} of {count['turns']} turns "
                     f"({'-' if day['wait_share'] is None else format(day['wait_share'], '.0%')} of worker cost), "
                     f"{count['moved']} commands moved to the background, {count['big']} of {count['workers']} workers over "
                     f"{BIG_CONTEXT // 1000}K context, {count['compact']} compactions")
    if any(cell['workers'] for name, cell in (day.get('buckets') or {}).items() if name not in QUIET_CELLS):
        lines.append('FLOW buckets today: ' + '; '.join(
            f"{name} {cell['workers']} workers {millions(cell['cost'])} weighted, "
            f"{cell['landed'] / cell['workers']:.0%} landed, {cell['closed'] / cell['workers']:.0%} closed, "
            f"{cell['none'] / cell['workers']:.0%} neither, {cell['escalated']} escalated"
            for name, cell in day['buckets'].items() if cell['workers'] and name not in QUIET_CELLS))
    if any((day.get('buckets') or {}).get(name, {}).get('workers') for name in QUIET_CELLS):
        lines.append('FLOW not expected to commit today (outside the rates above): ' + '; '.join(
            f"{name} {cell['workers']} workers {millions(cell['cost'])} weighted, {cell['noted']} noted a Bead, "
            f"{cell['landed']} landed, {cell['closed']} closed"
            for name, cell in day['buckets'].items() if cell['workers'] and name in QUIET_CELLS))
    if report.get('bd_probe'):
        lines.append('FLOW bd latency: ' + '; '.join(
            f"{name} last {'timeout' if stats['last']['seconds'] is None else format(stats['last']['seconds'], '.1f') + ' s'}, "
            f"day median {'-' if stats['median'] is None else format(stats['median'], '.1f') + ' s'} of {stats['count']}, "
            f"{stats['timeouts']} timeouts in {PROBE_TIMEOUT_HOURS} h" for name, stats in report['bd_probe'].items()))
    if builds.get('builds'):
        load = ', '.join(f'{name} {value:.1f}' for name, value in day['load'].items())
        lines.append(f"FLOW builds today: {builds['builds']} compilations queued {builds['build_wait_s'] / 60:.0f} min and ran "
                     f"{builds['build_s'] / 60:.0f} min, {builds['one_job']} with one job"
                     + (f'; mean load per core, {load}' if load else ''))
    if report.get('servers'):
        lines.append(servers_text(report['servers']))
    lines.append('FLOW trial: ' + trial_text(report['trial']))
    flags = report['flags']
    lines.append(f"FLOW flags: {len(flags)}" + (': ' + '; '.join(item['text'] for item in flags[:4]) if flags else ''))
    return lines


def status_line(report):
    trial = report['trial']
    parts = []
    if trial and trial['started'] and not trial['ended']:
        stats = trial['stats'] or {}
        parts.append(f"trial d{trial['day']}/{trial['length']} {trial['decision']}")
        parts.append(f"fixed {stats.get('fixed_rows_per_day', '-')}/d")
        parts.append(f"{millions(stats.get('tokens_per_fixed_row'))} tok/row")
    else:
        recent = report['days'][-1] if report['days'] else {}
        parts.append(f"{'?' if recent.get('unsettled') is None else recent['unsettled']} rows left")
        parts.append(f"settled {recent.get('settled', 0)} today")
        parts.append(f"closed {'?' if recent.get('closed') is None else recent['closed']} Beads")
        parts.append(f"{millions(recent.get('weighted_total'))} tok")
    parts.append(f"flags {len(report['flags'])}")
    return 'flow ' + ' · '.join(parts)


def day_table(report):
    lines = ['day          left settled  open/new reopened added  closed impl/survey  weighted tokens  per settled  per closed  workers  '
             'trial h  wait  commits rust  l/s/d/f workers']
    for day in report['days']:
        beads = day['beads'] or {}
        closed = '/'.join(str((beads.get(kind) or {}).get('closed', 0)) for kind in ('implement', 'survey'))
        share, _ = wait_share(day)
        left = '-' if day['unsettled'] is None else day['unsettled']
        source = f"{day['settled_open']}/{'?' if day['born_fixed'] is None else day['born_fixed']}"
        lines.append(f"{day['day']}  {left:>5} {day['settled']:7}  {source:>8} {day['reopened']:8} {day['born_unsettled']:5}  "
                     f"{closed:>18}  {millions(day['weighted_total']):>15}  {millions(day['tokens_per_settled']):>11}  {millions(day['tokens_per_closed']):>10}  "
                     f"{'-' if day['worker_share'] is None else format(day['worker_share'], '.0%'):>7}  "
                     f"{day['trial_s'] / 3600:7.1f}  {'   -' if share is None else format(share, '4.0%')}  "
                     f"{day['commits']:7} {day['rust'] / day['commits'] if day['commits'] else 0:4.0%}  "
                     + '/'.join(str((day['buckets'].get(name) or {}).get('workers', 0)) for name in BUCKETS))
    total = collections.Counter()
    for day in report['days']:
        total.update({key: day[key] for key in ('settled', 'reopened', 'born_unsettled', 'born_checked')})
    lines.append(f"total       settled {total['settled']}, reopened {total['reopened']}, added unsettled {total['born_unsettled']}, "
                 f"added already settled without a bug Bead {total['born_checked']}")
    return lines


def verdict_lines(report, check_gates=True):
    trial = report['trial']
    if not trial:
        return ['No trial file: .agents/goals/trial.json'], 2
    lines = ['TRIAL ' + trial_text(trial)]
    for rule in trial['rules']:
        band = f"; inside the baseline daily range up to {rule['range_max']}" if rule.get('range_max') else ''
        lines.append(f"  {rule_state(rule):12} {rule['rule']}: {rule['value']} ({rule['needs']} {rule['baseline']}{band})")
    stats, base = trial.get('stats') or {}, trial.get('baseline') or {}
    if stats.get('new_rows_per_day') is not None:
        lines.append(f"  new rows recorded per day: {stats['new_rows_per_day']} (baseline {base.get('new_rows_per_day', '?')}). "
                     'Survey records rows; a baseline with more survey work bought census rows with its tokens.')
    if len(trial.get('segments') or []) > 1:
        lines.append('  Rates between recorded changes (complete days):')
        for segment in trial['segments']:
            stats = segment['stats'] or {}
            lines.append(f"    from {segment['from']} ({segment['change']}): " + (
                f"{stats['settled_rows_per_day']} settled/day, {stats['unsettled_rows']} left, "
                f"{stats['closed_beads_per_day']} Beads closed/day, {stats['tokens_per_settled_row']} tokens/settled row "
                f"over {stats['days']} day(s)" if stats else 'no complete day yet'))
    decision = trial['decision']
    if trial['final'] and check_gates:
        for command, passed in gates_pass():
            lines.append(f"  {'pass' if passed else 'FAIL':12} gate: python3 {command}")
            if not passed and decision.startswith('keep'):
                decision = 'revert'
    if trial['recorded']:
        lines.append(f"Recorded verdict: {json.dumps(trial['recorded'])}")
    elif trial['final']:
        lines.append(f'VERDICT {decision}. Record it in .agents/goals/trial.json as "verdict", then commit. '
                     'scripts/goal refuses new sessions until then.')
    else:
        lines.append(f"Running verdict {decision}; it is final on {trial['end']}.")
    return lines, 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('--update', action='store_true', help='read new transcript bytes and rewrite this host file')
    parser.add_argument('--notify', action='store_true', help='with --update: notify once per new flag')
    parser.add_argument('--since', help='first day to report (default: 7 days ago, or the trial baseline start)')
    parser.add_argument('--baseline', help='A..B: print the baseline numbers for a trial file')
    view = parser.add_mutually_exclusive_group()
    for name in ('summary', 'line', 'flags', 'verdict', 'json', 'quiet'):
        view.add_argument(f'--{name}', action='store_true')
    args = parser.parse_args(argv)
    for failure in sync_peers():
        print(f'peer flow data not copied: {failure}', file=sys.stderr)
    if args.update:
        update(notify=args.notify)
        if args.quiet:
            return 0
    trial = trial_file() or {}
    floor = ((trial.get('baseline') or {}).get('window') or '').split('..')[0]
    default = min(filter(None, [floor, (date.today() - timedelta(days=7)).isoformat()]))
    since = (args.baseline or '').split('..')[0] or args.since or default
    report = collect(since)
    if args.baseline:
        first, _, last = args.baseline.partition('..')
        stats = window_stats(report['days'], first, (date.fromisoformat(last) + timedelta(days=1)).isoformat())
        print(json.dumps({'window': args.baseline, 'hosts': sorted(report['hosts']), **(stats or {})}, indent=1))
    elif args.json:
        print(json.dumps(report, separators=(',', ':')))
    elif args.line:
        print(status_line(report))
    elif args.flags:
        print(f"FLAGS {len(report['flags'])}")
        for item in report['flags']:
            print(f"  {item['host'].split('.')[0]:12} {item['text']} (threshold {item['threshold']})")
    elif args.verdict:
        lines, status = verdict_lines(report)
        print('\n'.join(lines))
        return status
    elif args.since:
        print('\n'.join(day_table(report)))
    else:
        print('\n'.join(summary_lines(report)))
    return 0


if __name__ == '__main__':
    sys.exit(main())
