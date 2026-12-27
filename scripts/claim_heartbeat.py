#!/usr/bin/env python3
"""Renew the bd claim leases of a coordinator's workers.

A bd claim lease lasts 5 minutes. After that, `bd update --assignee` lets another
actor take the Bead, although the worker still runs. Run this in the background
while workers run:

    python3 scripts/claim_heartbeat.py --owner-prefix survey-b64a-w --for 3h

It renews each in_progress Bead whose assignee starts with the prefix. A worker
that hands back releases its claims, so they drop out on the next pass. It exits
when no claim is left, or at the time limit, so a dead worker's claims expire.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import re
import subprocess
import time

UNITS = {'s': 1, 'm': 60, 'h': 3600}


def seconds(text):
    match = re.fullmatch(r'(\d+)([smh])', text)
    if not match:
        raise argparse.ArgumentTypeError('use a number and s, m or h, such as 3h')
    return int(match[1]) * UNITS[match[2]]


def owned(beads, prefix):
    """(id, assignee) of each in_progress Bead that a worker of the prefix holds."""
    return [(b['id'], b['assignee']) for b in beads
            if b.get('status') == 'in_progress' and (b.get('assignee') or '').startswith(prefix)]


def claims(prefix):
    """The held claims, or None when bd could not answer."""
    run = subprocess.run(['bd', 'list', '--status', 'in_progress', '--limit', '0', '--json'],
                         capture_output=True, text=True, check=False)
    try:
        return owned(json.loads(run.stdout), prefix)
    except (json.JSONDecodeError, TypeError):
        return None


def beat(claim):
    bead, actor = claim
    run = subprocess.run(['bd', '--actor', actor, 'heartbeat', bead],
                         capture_output=True, text=True, check=False)
    return None if run.returncode == 0 else f'{bead} ({actor}): {run.stderr.strip()[:200]}'


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--owner-prefix', required=True, help='worker actor prefix, such as survey-b64a-w')
    parser.add_argument('--every', type=seconds, default='150s', help='pause between passes (default 150s)')
    parser.add_argument('--for', dest='limit', type=seconds, default='3h', help='stop after this long (default 3h)')
    parser.add_argument('--once', action='store_true', help='run one pass and print it')
    args = parser.parse_args(argv)
    end = time.monotonic() + args.limit
    while True:
        held = claims(args.owner_prefix)
        if held == []:
            print('no claims left')
            return 0
        if held:
            with ThreadPoolExecutor(6) as pool:
                failed = [f for f in pool.map(beat, held) if f]
            for line in failed:
                print('lost:', line, flush=True)
            if args.once:
                print(f'renewed {len(held) - len(failed)} of {len(held)}')
        if args.once:
            return 0 if held is not None else 1
        if time.monotonic() + args.every > end:
            print('time limit reached')
            return 0
        time.sleep(args.every)


if __name__ == '__main__':
    raise SystemExit(main())
