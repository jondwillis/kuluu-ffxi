#!/usr/bin/env python3
"""Advisory leases on shared local resources for concurrent agent sessions.

Agents in different harnesses share trial accounts, the reference control port,
the trial server clock, and build directories. A lease records who holds a
resource and until when. Leases are advisory: they prevent collisions between
cooperating agents, not misuse.

State lives in the Git common directory, so every worktree of this repository
sees the same leases. Expired leases are ignored and pruned on the next write.
"""

import argparse
import contextlib
import fcntl
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "docs/trial-characters.json"
DURATION = re.compile(r"(\d+)([smhd])\Z")
UNITS = {"s": 1, "m": 60, "h": 3600, "d": 86400}
EXIT_HELD = 3


def lease_dir():
    override = os.environ.get("KULUU_LEASE_DIR")
    if override:
        return Path(override)
    common = subprocess.run(
        ["git", "-C", str(ROOT), "rev-parse", "--path-format=absolute", "--git-common-dir"],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    return Path(common) / "kuluu-leases"


def seconds(text):
    match = DURATION.match(text)
    if not match:
        raise argparse.ArgumentTypeError(f"duration must look like 90s, 30m, 2h or 1d: {text!r}")
    return int(match.group(1)) * UNITS[match.group(2)]


@contextlib.contextmanager
def locked_state(directory):
    directory.mkdir(parents=True, exist_ok=True)
    with open(directory / "leases.lock", "a+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        path = directory / "leases.json"
        try:
            state = json.loads(path.read_text()) if path.exists() else {}
        except json.JSONDecodeError:
            state = {}
        now = time.time()
        state = {name: lease for name, lease in state.items() if lease["expires"] > now}
        yield state
        temporary = path.with_suffix(".tmp")
        temporary.write_text(json.dumps(state, indent=2, sort_keys=True) + "\n")
        temporary.replace(path)


def free_for(state, resource, owner):
    lease = state.get(resource)
    return lease is None or lease["owner"] == owner


def grant(state, resources, owner, ttl, note):
    now = time.time()
    for resource in resources:
        state[resource] = {
            "owner": owner, "note": note, "acquired": now, "expires": now + ttl,
            "host": socket.gethostname(), "pid": os.getppid(),
        }


def registry_accounts():
    data = json.loads(REGISTRY.read_text())
    root = ROOT / data["credentials_root"]
    accounts = []
    for entry in data["accounts"]:
        entry = dict(entry)
        entry["resource"] = f"account:{entry['account']}"
        entry["credentials"] = str(root / entry["credentials"])
        accounts.append(entry)
    return accounts


def pool_candidates(pool):
    """Return candidate groups of accounts. Each group is granted atomically."""
    accounts = registry_accounts()
    if pool == "pair":
        by_name = {a["account"]: a for a in accounts}
        pairs = [[a, by_name[a["pair"]]] for a in accounts
                 if a["side"] == "reference" and a.get("pair") in by_name]
        spare = [a for a in accounts if a["side"] == "any"]
        pairs += [[x, y] for i, x in enumerate(spare) for y in spare[i + 1:]]
        return pairs
    preferred = [[a] for a in accounts if a["side"] == pool]
    return preferred + [[a] for a in accounts if a["side"] == "any"]


def holder_text(state, resources):
    lines = []
    for resource in resources:
        lease = state.get(resource)
        if lease:
            left = int(lease["expires"] - time.time())
            lines.append(f"{resource}: held by {lease['owner']} for {left}s more ({lease['note']})")
    return "\n".join(lines)


def acquire(args):
    with locked_state(lease_dir()) as state:
        if args.pool:
            for group in pool_candidates(args.pool):
                names = [a["resource"] for a in group]
                if all(free_for(state, name, args.owner) for name in names):
                    grant(state, names, args.owner, args.ttl, args.note)
                    print(json.dumps(group, indent=2))
                    return 0
            print(f"No free {args.pool} accounts in {REGISTRY.name}. Add one; local LSB accounts are cheap.",
                  file=sys.stderr)
            print(holder_text(state, [a["resource"] for g in pool_candidates(args.pool) for a in g]),
                  file=sys.stderr)
            return EXIT_HELD
        for resource in args.resources:
            if free_for(state, resource, args.owner):
                grant(state, [resource], args.owner, args.ttl, args.note)
                print(resource)
                return 0
        print(holder_text(state, args.resources), file=sys.stderr)
        return EXIT_HELD


def release(args):
    with locked_state(lease_dir()) as state:
        names = [n for n, lease in state.items() if lease["owner"] == args.owner] if args.all else args.resources
        for name in names:
            lease = state.get(name)
            if lease is None:
                continue
            if lease["owner"] != args.owner and not args.force:
                print(f"{name}: held by {lease['owner']}; use --force only for a confirmed stale lease",
                      file=sys.stderr)
                return EXIT_HELD
            del state[name]
            print(f"released {name}")
    return 0


def renew(args):
    with locked_state(lease_dir()) as state:
        for name in args.resources:
            lease = state.get(name)
            if lease is None or lease["owner"] != args.owner:
                print(f"{name}: not held by {args.owner}", file=sys.stderr)
                return EXIT_HELD
            lease["expires"] = time.time() + args.ttl
            print(f"renewed {name}")
    return 0


def list_leases(args):
    with locked_state(lease_dir()) as state:
        if args.json:
            print(json.dumps(state, indent=2, sort_keys=True))
        else:
            print(holder_text(state, sorted(state)) or "no active leases")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)

    def owned(p):
        p.add_argument("--owner", default=os.environ.get("BEADS_ACTOR"),
                       help="Lease owner (default: $BEADS_ACTOR).")

    p = sub.add_parser("acquire", help="Lease the first free resource, or a registry account pool.")
    p.add_argument("resources", nargs="*", help="Candidate resources, tried in order, e.g. reference-port:54300.")
    p.add_argument("--pool", choices=["reference", "kuluu", "any", "pair"],
                   help="Lease trial accounts from docs/trial-characters.json; 'pair' leases one per client.")
    p.add_argument("--ttl", type=seconds, default=seconds("2h"))
    p.add_argument("--note", default="", help="Why the resource is held, e.g. a Bead id.")
    owned(p)
    p.set_defaults(handler=acquire)

    p = sub.add_parser("release", help="Release your leases.")
    p.add_argument("resources", nargs="*")
    p.add_argument("--all", action="store_true", help="Release every lease you own.")
    p.add_argument("--force", action="store_true", help="Release another owner's confirmed stale lease.")
    owned(p)
    p.set_defaults(handler=release)

    p = sub.add_parser("renew", help="Extend your leases.")
    p.add_argument("resources", nargs="+")
    p.add_argument("--ttl", type=seconds, default=seconds("2h"))
    owned(p)
    p.set_defaults(handler=renew)

    p = sub.add_parser("list", help="Show active leases.")
    p.add_argument("--json", action="store_true")
    p.set_defaults(handler=list_leases)

    args = parser.parse_args(argv)
    if args.command == "acquire" and not (args.resources or args.pool):
        parser.error("acquire needs resources or --pool")
    if args.command in {"acquire", "release", "renew"} and not args.owner:
        parser.error("set --owner or BEADS_ACTOR")
    return args.handler(args)


if __name__ == "__main__":
    sys.exit(main())
