#!/usr/bin/env python3
"""Rate-limit a periodic job across sessions with a stamp file.

`stamp_due.py STAMP MINUTES` exits 0 and touches STAMP when STAMP is missing or older than MINUTES.
It exits 1, and leaves STAMP alone, when STAMP changed within MINUTES. The goal loop uses it for the
10-minute flow refresh and the hourly worktree prune.
"""

import sys
import time
from pathlib import Path


def due(stamp, minutes, now=None):
    """Return True and touch `stamp` if it is missing or at least `minutes` old."""
    stamp = Path(stamp)
    now = time.time() if now is None else now
    try:
        if now - stamp.stat().st_mtime < minutes * 60:
            return False
    except OSError:
        pass
    stamp.parent.mkdir(parents=True, exist_ok=True)
    stamp.touch()
    return True


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if len(argv) != 2:
        print(__doc__.split("\n\n")[0], file=sys.stderr)
        return 2
    return 0 if due(argv[0], float(argv[1])) else 1


if __name__ == "__main__":
    sys.exit(main())
