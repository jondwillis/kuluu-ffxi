#!/usr/bin/env python3
"""Record and report where paired-trial time goes.

Each record is one JSON line in build/trial-timing/<UTC date>.jsonl:
  {"at": unix time, "phase": "admit|step|script|...", "seconds": float, "actor": ..., "host": ..., ...}

Writers call record(). Writing never raises, so timing cannot break a trial.
KULUU_TRIAL_TIMING=off disables writes. KULUU_TRIAL_TIMING_DIR moves the log.

Report:
  python3 scripts/trial_timing.py report [--since YYYY-MM-DD] [--by phase|verb|actor|host]
It prints count, total, mean and p90 seconds per group, largest total first.
"""

import argparse
import functools
import json
import os
import socket
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


@functools.lru_cache(maxsize=None)
def main_checkout():
    """Return the main worktree. A linked worktree must not keep its own timing log, because no report reads it.

    The answer is cached for the process, so each record() does not start git.
    """
    try:
        result = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                                capture_output=True, text=True, cwd=ROOT, timeout=10)
        common = Path(result.stdout.strip() or ROOT / ".git")
    except Exception:
        return ROOT
    return common.parent if common.name == ".git" else ROOT


def log_dir(environment=os.environ):
    return Path(environment.get("KULUU_TRIAL_TIMING_DIR") or main_checkout() / "build" / "trial-timing")


def migrate_strays(directory, worktrees_root):
    """Move rows from build/trial-timing under linked worktrees into directory. Return the row count.

    Older runs wrote into the worktree that ran them. A stray is renamed to *.migrating, appended, then
    renamed to *.migrated. A crash leaves a *.migrating file, which the next call migrates again. Only
    non-blank rows count.
    """
    moved = 0
    root = Path(worktrees_root)
    strays = sorted(root.glob("*/build/trial-timing/*.jsonl")) + sorted(root.glob("*/build/trial-timing/*.jsonl.migrating"))
    for stray in strays:
        try:
            if stray.suffix == ".jsonl":
                claimed = stray.with_name(stray.name + ".migrating")
                stray.rename(claimed)
            else:
                claimed = stray
            rows = [row for row in claimed.read_text(encoding="utf-8", errors="replace").splitlines() if row.strip()]
            directory = Path(directory)
            directory.mkdir(parents=True, exist_ok=True)
            day = claimed.name.split(".")[0]
            tag = claimed.parents[2].name
            with open(directory / f"{day}.migrated-{tag}.jsonl", "a", encoding="utf-8") as fh:
                fh.writelines(row + "\n" for row in rows)
            claimed.rename(claimed.with_name(day + ".jsonl.migrated"))
            moved += len(rows)
        except OSError:
            continue
    return moved


def record(phase, seconds, environment=os.environ, **fields):
    if environment.get("KULUU_TRIAL_TIMING", "").lower() in ("off", "0", "no"):
        return
    try:
        directory = log_dir(environment)
        directory.mkdir(parents=True, exist_ok=True)
        now = time.time()
        line = {"at": round(now, 3), "phase": phase, "seconds": round(float(seconds), 3),
                "actor": environment.get("BEADS_ACTOR", ""), "host": socket.gethostname(), **fields}
        day = datetime.fromtimestamp(now, timezone.utc).strftime("%Y-%m-%d")
        with open(directory / f"{day}.jsonl", "a", encoding="utf-8") as fh:
            fh.write(json.dumps(line) + "\n")
    except Exception:  # timing is advisory
        pass


def load(directory, since=None):
    rows = []
    for path in sorted(Path(directory).glob("*.jsonl")):
        if since and path.stem < since:
            continue
        for raw in path.read_text(encoding="utf-8").splitlines():
            try:
                rows.append(json.loads(raw))
            except ValueError:
                continue
    return rows


def summarise(rows, by="phase"):
    groups = {}
    for row in rows:
        key = row.get("phase", "?") if by == "phase" else row.get(by) or "-"
        if by == "verb":
            key = f"{row.get('phase')}:{row.get('verb', '-')}"
        groups.setdefault(key, []).append(float(row.get("seconds", 0)))
    out = []
    for key, values in groups.items():
        values.sort()
        p90 = values[min(len(values) - 1, int(round(0.9 * (len(values) - 1))))]
        out.append({"group": key, "count": len(values), "total": round(sum(values), 1),
                    "mean": round(sum(values) / len(values), 2), "p90": round(p90, 2)})
    return sorted(out, key=lambda r: -r["total"])


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("report")
    r.add_argument("--since")
    r.add_argument("--by", choices=("phase", "verb", "actor", "host"), default="phase")
    r.add_argument("--json", action="store_true")
    args = p.parse_args(argv)
    table = summarise(load(log_dir(), args.since), args.by)
    if args.json:
        print(json.dumps(table, indent=1))
        return 0
    grand = sum(r["total"] for r in table) or 1.0
    print(f"{'group':32} {'count':>6} {'total s':>10} {'share':>6} {'mean':>8} {'p90':>8}")
    for row in table:
        print(f"{row['group'][:32]:32} {row['count']:>6} {row['total']:>10} {100 * row['total'] / grand:>5.1f}% "
              f"{row['mean']:>8} {row['p90']:>8}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
