#!/usr/bin/env python3
"""Decide whether scripts/goal may start an unattended session now.

usage: goal_gate.py <survey|implement> [--actor NAME] [--harness NAME] [--force REASON] [--dry]

The rules come from .agents/goals/trial.json, so one tracked file states the session topology:
  cutoff   After the trial's `end` date, no session starts until the file records a `verdict`.
           `python3 scripts/flow_report.py --verdict` prints the decision to record.
  caps     `implement_per_host` and `survey_total` limit live sessions. Session leases count them.
  due      With `survey_requires_due`, a survey session starts only while
           `python3 scripts/next_batch.py --mode survey --due` reports a trigger.
A verdict may carry its own `rules`; they replace the trial's rules from then on.

Exit 0 allows the start. Exit 3 refuses it and prints each reason.
`--force REASON` allows a refused start and logs the reason; flow_report.py shows it as a flag.
`--dry` checks without writing to the log. Without a trial file every start is allowed.
"""

import argparse
import json
from pathlib import Path
import socket
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import flow_report  # noqa: E402

REFUSED = 3


def session_leases():
    """Return the live `session:*` leases as (mode, host) pairs, or None when the lease store cannot be read."""
    try:
        result = subprocess.run([sys.executable, str(ROOT / 'scripts/lease.py'), 'list', '--json'],
                                capture_output=True, text=True, timeout=30)
        leases = json.loads(result.stdout) if result.returncode == 0 else None
    except (OSError, ValueError, subprocess.SubprocessError):
        return None
    if not isinstance(leases, dict):
        return None
    sessions = []
    for name, lease in leases.items():
        if name.startswith('session:') and isinstance(lease, dict):
            words = str(lease.get('note') or '').split()
            mode = next((word for word in words if word in ('survey', 'implement')), name[8:].split('-')[0])
            sessions.append((mode, lease.get('host') or ''))
    return sessions


def survey_due():
    """Return (due, trigger text) from the batch picker."""
    result = subprocess.run([sys.executable, str(ROOT / 'scripts/next_batch.py'), '--mode', 'survey', '--due'],
                            capture_output=True, text=True, cwd=ROOT)
    return result.returncode != 0, (result.stdout or result.stderr).strip()


def refusals(mode, trial, today, sessions, host, due=survey_due, verdict=None):
    """Return the reasons that forbid a start; an empty list allows it."""
    if not trial:
        return []
    recorded = trial.get('verdict') or {}
    rules = recorded.get('rules') or trial.get('rules') or {}
    reasons = []
    if today >= trial.get('end', '9999') and not recorded:
        text = verdict() if verdict else ''
        reasons.append(f"The {trial.get('name', 'topology')} trial ended on {trial['end']} and has no recorded verdict. "
                       'Record "verdict" in .agents/goals/trial.json and commit it.' + (f'\n{text}' if text else ''))
    if sessions is not None:
        here = sum(1 for kind, where in sessions if kind == mode and where == host)
        everywhere = sum(1 for kind, _ in sessions if kind == mode)
        cap = rules.get(f'{mode}_per_host')
        if cap is not None and here >= cap:
            reasons.append(f'{here} {mode} sessions run on {host}; the cap is {cap} per host.')
        cap = rules.get(f'{mode}_total')
        if cap is not None and everywhere >= cap:
            reasons.append(f'{everywhere} {mode} sessions run on all hosts; the cap is {cap} in total.')
    if mode == 'survey' and rules.get('survey_requires_due'):
        needed, text = due()
        if not needed:
            reasons.append('No gate needs a survey run.\n' + text)
    return reasons


def verdict_text():
    lines, _ = flow_report.verdict_lines(flow_report.collect(flow_report.local_day(time.time() - 14 * 86400)))
    return '\n'.join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('mode', choices=['survey', 'implement'])
    parser.add_argument('--actor', default='')
    parser.add_argument('--harness', default='')
    parser.add_argument('--force', default='', help='start anyway and log this reason')
    parser.add_argument('--dry', action='store_true', help='check without writing to the flow log')
    args = parser.parse_args(argv)
    reasons = refusals(args.mode, flow_report.trial_file(), flow_report.local_day(time.time()),
                       session_leases(), socket.gethostname(), verdict=verdict_text)
    log = (lambda **fields: None) if args.dry else (
        lambda **fields: flow_report.append_event('launcher.jsonl', actor=args.actor, mode=args.mode,
                                                  harness=args.harness, **fields))
    for reason in reasons:
        print(f'goal gate: {reason}', file=sys.stderr)
    if reasons and not args.force:
        print(f'goal gate: {args.mode} session refused. Use -f REASON to start anyway; the override is logged.',
              file=sys.stderr)
        log(event='refuse', reason=' | '.join(reason.split('\n')[0] for reason in reasons))
        return REFUSED
    if reasons:
        print(f'goal gate: override accepted: {args.force}', file=sys.stderr)
        log(event='override', reason=args.force)
    else:
        log(event='start')
    return 0


if __name__ == '__main__':
    sys.exit(main())
