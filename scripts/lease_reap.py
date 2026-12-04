"""Reap the leases, local servers, and clients of dead lease owners: `lease.py reap`.

A worker that dies, for example on an API usage limit, keeps its leases until their TTL ends.
Its local server and its clients keep running too. This module finds such owners, stops what
they left, and releases their leases.

An owner counts as dead when every lease of it is dead. A lease is dead when its TTL has passed.
A lease with a TTL of 30 min or less is also dead when its `beat` is older than the grace
period. A lease records `beat` when it is acquired, renewed, or refreshed with `lease.py beat`.
A queue entry is alive while its waiter heartbeat (`expires`) is in the future. `--grace 0s`
calls the owner dead now; use it only when the caller knows that the owner stopped.

Order of work for each dead owner on this host:
1. List the owner's clients. The admission records of host_capacity.py link a client PID to the
   owner. A PID counts only when the record is current and the process still looks like that
   client. `--terminate-clients` sends those PIDs SIGTERM, which is the same as closing the window.
   Without it the clients are listed with the `/shutdown` route and left running.
2. Stop the owner's local servers and the lock server with `synthetic_provider.py ... lock release`.
   That command resets or removes the stack, then frees the lease.
3. Release the remaining leases. An `account:` or `reference-port:` lease stays while a client of
   the owner runs, because a logged-in client on a leased account breaks the next login.

Leases recorded on another host are only listed. Run the command on that host.
Exit 0 when nothing is held back, 3 when a client, server, or foreign-host lease remains.
"""

import argparse
import os
import re
import signal
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
CLIENT_BOUND = ("account:", "reference-port:")
SHUTDOWN_ROUTE = ("send `/shutdown` in the game chat: `chat_send` on the reference control port, "
                  "or the Kuluu command line")
DURATION = re.compile(r"(\d+)([smhd])\Z")
HEARTBEAT_TTL_MAX = 30 * 60
QUEUE_PREFIX = "queue:"  # lease.py names queue entries queue:<lock>:<owner>
UNITS = {"s": 1, "m": 60, "h": 3600, "d": 86400}


def seconds(text):
    match = DURATION.match(text)
    if not match:
        raise argparse.ArgumentTypeError(f"duration must look like 0s, 90s, 30m or 2h: {text!r}")
    return int(match.group(1)) * UNITS[match.group(2)]


def add_arguments(parser):
    parser.add_argument("--owner", help="Reap this exact owner.")
    parser.add_argument("--owner-prefix", help="Reap every owner whose name starts with this, e.g. survey-a0a0-w.")
    parser.add_argument("--grace", type=seconds, default=20 * 60,
                        help="An owner is dead when its newest heartbeat is older than this (default 20m).")
    parser.add_argument("--dry-run", action="store_true", help="Print the plan and change nothing.")
    parser.add_argument("--terminate-clients", action="store_true",
                        help="Send SIGTERM to clients proven to belong to a dead owner. Never SIGKILL.")
    parser.add_argument("--wait", type=float, default=20, help="Seconds to wait for terminated clients to exit.")


def beat_of(name, lease, now):
    """Newest sign of life in a lease, or None when the lease has no heartbeat to judge.

    A queue entry keeps its waiter heartbeat in `expires`: a future `expires` means the waiter
    is alive now. A lease from an older copy of lease.py has no `beat`, so no heartbeat applies.
    """
    if name.startswith(QUEUE_PREFIX):
        return min(lease.get("expires") or 0, now)
    return lease.get("beat")


def lease_dead(name, lease, grace, now):
    """True when the lease shows no life. `--grace 0s` calls every matching lease dead.

    Otherwise a lease is dead when its TTL has passed. A lease that opted into heartbeats with a
    short TTL, as the docs ask of workers, is also dead when its newest heartbeat is older than
    `grace`. A long-TTL lease may belong to a worker that never renews, so only expiry ends it.
    """
    if grace == 0 or (lease.get("expires") or 0) < now:
        return True
    beat = beat_of(name, lease, now)
    return (beat is not None and not name.startswith(QUEUE_PREFIX)
            and (lease.get("ttl") or lease["expires"] - beat) <= HEARTBEAT_TTL_MAX and now - beat > grace)


def idle_of(state, names, now):
    beats = [b for b in (beat_of(n, state[n], now) for n in names) if b is not None]
    return now - max(beats) if beats else 0


def dead_owners(state, owner, prefix, grace, now):
    """Return {owner: [lease names]} for matching owners whose leases all show no life."""
    owned = {}
    for name, lease in state.items():
        who = lease.get("owner", "")
        if (owner is not None and who == owner) or (prefix and who.startswith(prefix)):
            owned.setdefault(who, []).append(name)
    return {who: sorted(names) for who, names in owned.items()
            if all(lease_dead(n, state[n], grace, now) for n in names)}


def server_command(name, owner, python=sys.executable):
    """The synthetic_provider command that stops the stack behind a server lease, or None."""
    script = str(HERE / "synthetic_provider.py")
    if name == "server:lock":
        return [python, script, "lock", "release", "--owner", owner]
    if name == "local-server" or name.startswith("local-server:"):
        slot = name.partition(":")[2] or "0"
        return [python, script, "local", slot, "lock", "release", "--owner", owner]
    return None


def owner_clients(owner, directory, running):
    """PIDs of live clients that the admission records tie to `owner`: {pid: kind}."""
    import host_capacity
    found = {}
    for pid, record in host_capacity.registered_clients(directory).items():
        if record.get("actor") == owner and running.get(pid) == record.get("kind"):
            found[pid] = record["kind"]
    return found


def plan(L, args, now=None, running=None, host=None):
    """Read the lease state and return one plan per dead owner. Change nothing."""
    import host_capacity
    now = time.time() if now is None else now
    host = host or L.socket.gethostname()
    running = host_capacity.running_clients() if running is None else running
    directory = host_capacity.registry_directory()
    with L.locked_state(L.lease_dir(), write=False) as state:
        dead = dead_owners(state, args.owner, args.owner_prefix, args.grace, now)
        plans = []
        for owner, names in dead.items():
            foreign = [n for n in names if not L.is_local(n) and state[n].get("host", host) != host]
            here = [n for n in names if n not in foreign]
            plans.append({
                "owner": owner,
                "idle": idle_of(state, names, now),
                "foreign": foreign,
                "servers": [n for n in here if server_command(n, owner)],
                "others": [n for n in here if not server_command(n, owner)],
                "clients": owner_clients(owner, directory, running),
            })
    return plans


def terminate(clients, wait, alive, kill):
    """SIGTERM each client and wait for exit. Return the clients still alive."""
    for pid in clients:
        try:
            kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    deadline = time.time() + wait
    while time.time() < deadline and any(alive(pid) for pid in clients):
        time.sleep(0.5)
    return {pid: kind for pid, kind in clients.items() if alive(pid)}


def release_names(L, owner, names):
    """Drop the `names` that `owner` still holds. Return the dropped names."""
    for attempt in range(6):
        try:
            with L.locked_state(L.lease_dir()) as state:
                gone = [n for n in names if n in state and state[n]["owner"] == owner]
                for name in gone:
                    del state[name]
            return gone
        except L.Conflict:
            time.sleep(0.2 * (attempt + 1))
    raise L.Conflict


def show_plan(item, clients, args):
    for pid, kind in sorted(clients.items()):
        action = "terminate" if args.terminate_clients else f"leave running; {SHUTDOWN_ROUTE}"
        print(f"  {'would ' if args.dry_run else ''}{kind} client pid {pid}: {action}")


def command(args, L, *, run=subprocess.run, alive=None, kill=os.kill, running=None, now=None):
    if not (args.owner or args.owner_prefix):
        print("reap needs --owner or --owner-prefix, so it never reaps a live coordinator", file=sys.stderr)
        return L.EXIT_USAGE
    import host_capacity
    alive = alive or host_capacity.alive
    plans = plan(L, args, now=now, running=running)
    if not plans:
        print("no dead owners")
        return 0
    held_back = False
    for item in plans:
        owner, clients = item["owner"], dict(item["clients"])
        count = len(item["servers"]) + len(item["others"]) + len(item["foreign"])
        print(f"{owner}: no heartbeat for {item['idle'] / 60:.0f} min; {count} leases")
        for name in item["foreign"]:
            held_back = True
            print(f"  {name}: recorded on another host; run `lease.py reap --owner {owner}` there")
        show_plan(item, clients, args)
        if args.dry_run:
            for name in item["servers"]:
                print(f"  would stop server behind {name}: {' '.join(server_command(name, owner)[1:])}")
            for name in item["others"]:
                held = name.startswith(CLIENT_BOUND) and clients
                print(f"  would {'hold' if held else 'release'} {name}" + (" (client still running)" if held else ""))
            continue
        if clients and args.terminate_clients:
            clients = terminate(clients, args.wait, alive, kill)
            for pid, kind in sorted(clients.items()):
                print(f"  {kind} client pid {pid} did not exit within {args.wait:.0f} s; stop it, then reap again")
        held_back |= bool(clients)
        for name in item["servers"]:
            result = run(server_command(name, owner), capture_output=True, text=True, timeout=900)
            if result.returncode:
                held_back = True
                print(f"  {name}: server stop failed (exit {result.returncode}); lease kept. "
                      f"{(result.stderr or result.stdout).strip()[-300:]}")
            else:
                print(f"  stopped server behind {name}")
        keep = [n for n in item["others"] if clients and n.startswith(CLIENT_BOUND)]
        for name in keep:
            print(f"  held {name}: a client of {owner} still runs")
        for name in release_names(L, owner, [n for n in item["others"] if n not in keep]):
            print(f"  released {name}")
    return 3 if held_back else 0
