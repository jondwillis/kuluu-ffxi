#!/usr/bin/env python3
"""List the scorecard rows that closing the named Beads would strand in the re-trial queue.

usage: close_check.py <bead>...

Run it in the main worktree after the merge and before `bd close`, so it reads the merged scorecard.
It takes the named Beads as closed. Exit 1 when a row is stranded, and 2 for a Bead that is not in the tracker.
Read-only.
"""
import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import parity_scorecard  # noqa: E402
import scorecard_store  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent


def stranded(rows, states, closing):
    """Return the rows that the re-trial queue holds because of the Beads in `closing`."""
    queue, _ = parity_scorecard.retrial_queue(rows, {**states, **dict.fromkeys(closing, 'closed')})
    return [row for row in queue if closing & {row['bead'], *(row.get('needs') or [])}]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('beads', nargs='+', metavar='bead')
    closing = set(parser.parse_args(argv).beads)
    states = parity_scorecard.bead_states()
    unknown = sorted(closing - states.keys())
    if unknown:
        print(f"not in the tracker: {', '.join(unknown)}", file=sys.stderr)
        return 2
    rows = stranded(scorecard_store.load_rows(root=ROOT), states, closing)
    if not rows:
        print('No row is stranded. Close when the acceptance holds.')
        return 0
    print(f'{len(rows)} open rows would be stranded. Score each one, move it to an open Bead, or keep the Bead open:')
    for row in rows:
        print(f"  {row['bead']:24} {row['status']:10} {row['family']}: {row['scenario']}")
    print('Score: python3 scripts/scorecard_store.py set "<scenario>" --status ... --evidence ...')
    print('Move:  python3 scripts/scorecard_store.py set "<scenario>" --bead <open bead>')
    return 1


if __name__ == '__main__':
    sys.exit(main())
