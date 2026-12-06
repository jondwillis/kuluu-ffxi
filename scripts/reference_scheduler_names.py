#!/usr/bin/env python3
"""Log the names of running scheduler instances of an owned reference, with start and end times.

Read-only. It reuses the pinned task-list read of scripts/reference_title_clips.py. Each poll
sends one `lua` control action that calls only xi.memory reads and xi.clock. It does not need the
title screen: use it in a zone to learn which routine (for example a door's `open` or `into`)
starts after an action.

An instance that lives for less than one poll interval can be missed. Use a small --interval.
A name seen at the first poll is reported with "present_at_start": true.

Usage (launch the reference first, then press the key or action in another session):
  python3 scripts/reference_scheduler_names.py --port PORT --seconds 60 --interval 0.05 --out names.jsonl
"""
import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_title_clips as tc  # noqa: E402
from reference_packet_tap import Control  # noqa: E402


class NameTracker:
    """Turn polls into start and end events keyed by instance address."""

    def __init__(self, ignore=()):
        self.live = {}
        self.ignore = set(ignore)
        self.first = True

    def update(self, poll, t_mono):
        events = []
        seen = {t: n for t, n in poll["names"] if n not in self.ignore}
        for task, name in seen.items():
            if task not in self.live:
                self.live[task] = (name, t_mono)
                events.append({"event": "start", "task": task, "routine": name, "t_mono": t_mono,
                               "present_at_start": self.first, "clock": poll["clock"]})
        for task in [t for t in self.live if t not in seen]:
            name, t0 = self.live.pop(task)
            events.append({"event": "end", "task": task, "routine": name, "t_mono": t_mono,
                           "seconds": round(t_mono - t0, 3)})
        self.first = False
        return events


def main(argv=None):
    base = tc.baseline()
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--seconds", type=float, default=60.0)
    ap.add_argument("--interval", type=float, default=0.05)
    ap.add_argument("--ignore", default="", help="comma list of routine names to leave out")
    ap.add_argument("--out", help="append JSON lines here as well as to stdout")
    ap.add_argument("--reference-root", default=str(tc.REPO / base["reference_root"]))
    ap.add_argument("--game-build", default=base["game_version"])
    args = ap.parse_args(argv)
    out = open(args.out, "a") if args.out else None

    def emit(doc):
        line = json.dumps(doc)
        print(line, flush=True)
        if out:
            out.write(line + "\n")
            out.flush()

    try:
        commit = tc.read_stamp_commit(args.reference_root)
        pin = tc.lookup_pin(commit, args.game_build)
        code = tc.build_code(pin)
        ctl = Control(args.port)
        emit({"event": "begin", "wall": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "reference": commit,
              "game": args.game_build, "port": args.port, "t_mono": time.monotonic()})
        tracker = NameTracker(n for n in args.ignore.split(",") if n)
        end = time.monotonic() + args.seconds
        while time.monotonic() < end:
            poll, t_mono, err = tc.poll_once(ctl, pin, code)
            for doc in tracker.update(poll, round(t_mono, 3)):
                doc["t_err"] = round(err, 3)
                emit(doc)
            time.sleep(args.interval)
    except (tc.ClipError, OSError, KeyError, ValueError, RuntimeError, ConnectionError) as err:
        print(f"reference_scheduler_names: {err}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
