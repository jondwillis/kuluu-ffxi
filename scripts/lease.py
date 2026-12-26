#!/usr/bin/env python3
"""Advisory leases on shared local resources for concurrent agent sessions.

Agents in different harnesses share trial accounts, the reference control port,
the trial server clock, and build directories. A lease records who holds a
resource and until when. Leases are advisory: they prevent collisions between
cooperating agents, not misuse.

A `build:` lease covers a folder, not a spelling: `build:idx-X`, `build:target/idx-X` and the absolute
path of that folder in the main checkout are one lease. A worktree's own `target` is another folder.

Build directories, ports, and the `local-server` stack belong to one machine. Their leases live in the Git
common directory, so every worktree on this machine sees them. Every other lease,
such as trial accounts, the server clock, weather, re-trial Beads, and sessions,
names a resource that all machines share. Those leases live in one document on the
shared Dolt server named in `.beads/metadata.json`, database `kuluu_coord`.
A write replaces that document only if no other machine changed it since the read;
otherwise the command runs again. Expired leases are ignored and pruned on the next write.
A `session:` lease also ends when its launcher process on the recording machine has exited.

The `server:lock` resource guards the exclusive lock server. One owner holds it at a time and
others wait in a first-in, first-out queue. `acquire server:lock --wait --wait-timeout 30m` joins
the queue, prints its position and an estimated wait, and returns once it is first and the lease is
free. The estimate is the holder's remaining TTL plus the TTL of each entry ahead, so it is an
upper bound. A queue entry is stored beside the leases as `queue:server:lock:<owner>` with the
fields owner, host, pid, enqueued_at, note and ttl. Its `expires` field is a heartbeat that the
waiting process refreshes, and an entry whose waiting process has exited is pruned, so a crashed
waiter leaves the queue. The waiter writes that heartbeat only after a third of its interval has
passed, to keep shared writes few. When the wait is interrupted or terminated, the waiter also
releases the lease if this wait was granted it. The current holder that runs `acquire` again
extends its lease even when others are queued. Without `--wait`, an acquire on a held or queued lock exits 3 and prints
the holder and the queue length. `queue` prints the queue, or one owner's position.
A state document with no queue entries is an empty queue.
Each lease records a `beat` time on acquire, renew, and `beat`. `reap` uses it to find dead owners and
release what they left; `lease_reap.py` describes the procedure.
`xi-survey-server` is an alias of `server:lock`. `server-clock` is retired because server time
changes no longer run on the shared xi-trial server, and acquiring it exits 2.
"""

import argparse
import base64
import contextlib
import fcntl
import functools
import io
import json
import os
from pathlib import Path
import random
import re
import shutil
import signal
import socket
import subprocess
import sys
import time

from actor_guard import inherited_owner_problem
from checkout_root import link_beads, main_checkout, resolve
import lsof_deadline

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "docs/trial-characters.json"
DURATION = re.compile(r"(\d+)([smhd])\Z")
UNITS = {"s": 1, "m": 60, "h": 3600, "d": 86400}
EXIT_HELD = 3
EXIT_USAGE = 2
LOCK = "server:lock"
QUEUE_PREFIX = f"queue:{LOCK}:"
ALIASES = {"xi-survey-server": LOCK}
RETIRED = {"server-clock": f"server-clock is retired. Server time changes run on the exclusive lock server; lease {LOCK}."}
PORT_RESOURCE = re.compile(r"(?:^|-)port:(\d+)\Z")
REFERENCE_APP = "Final Fantasy XI.app"
# Auxiliary build directories that sessions share and keep warm, below `target/`.
BUILD_POOL = ("idx-pool-1", "idx-pool-2", "idx-pool-3")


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


def is_local(resource):
    """True for resources that exist once per machine: build directories, ports, and the local server."""
    return resource.startswith(("build:", "local-server")) or PORT_RESOURCE.search(resource) is not None


class Conflict(Exception):
    """Another machine changed the shared leases between this command's read and write."""


class Unavailable(Exception):
    """The shared lease store cannot be reached."""


class FileStore:
    """Shared leases in a local file: tests, and checkouts that use embedded Beads."""

    def __init__(self, directory):
        self.path = directory / "shared-leases.json"

    def load(self):
        try:
            data = json.loads(self.path.read_text())
            return data["version"], data["leases"]
        except (OSError, ValueError, KeyError):
            return 0, {}

    def save(self, version, leases):
        # The caller holds the local registry lock, which serializes writers on this machine.
        if self.load()[0] != version:
            raise Conflict
        temporary = self.path.with_suffix(".tmp")
        temporary.write_text(json.dumps({"version": version + 1, "leases": leases}, indent=2, sort_keys=True) + "\n")
        temporary.replace(self.path)


class DoltStore:
    """Shared leases as one JSON document on the Beads Dolt server, replaced by compare-and-swap."""

    DATABASE, NAME = "kuluu_coord", "leases"

    def __init__(self, metadata):
        self.host = metadata["dolt_server_host"]
        port_file = ROOT / ".beads/dolt-server.port"
        self.port = int(port_file.read_text().strip()) if port_file.exists() else 3307
        self.user = metadata.get("dolt_server_user", "root")

    def password(self):
        if os.environ.get("BEADS_DOLT_PASSWORD"):
            return os.environ["BEADS_DOLT_PASSWORD"]
        section, found = f"[{self.host}:{self.port}]", False
        path = Path.home() / ".config/beads/credentials"
        for line in path.read_text().splitlines() if path.exists() else []:
            line = line.strip()
            if line.startswith("["):
                found = line == section
            elif found and line.startswith("password="):
                return line.removeprefix("password=")
        raise Unavailable(f"no password for {section} in {path}")

    def query(self, sql):
        dolt = shutil.which("dolt") or str(Path.home() / ".local/bin/dolt")
        command = [dolt, "--host", self.host, "--port", str(self.port), "--user", self.user, "--no-tls",
                   "--use-db", self.DATABASE, "sql", "-r", "json", "-q", sql]
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=20,
                                    env={**os.environ, "DOLT_CLI_PASSWORD": self.password()})
        except (OSError, subprocess.TimeoutExpired) as error:
            raise Unavailable(f"dolt client failed: {error}") from error
        if result.returncode:
            message = result.stderr.strip() or result.stdout.strip()
            # Dolt rejects the later of two concurrent writes to one row.
            if "conflict" in message.lower():
                raise Conflict
            raise Unavailable(message)
        return [json.loads(line).get("rows", []) for line in result.stdout.splitlines() if line.startswith("{")]

    def load(self):
        rows = self.query(f"SELECT version, doc FROM docs WHERE name = '{self.NAME}'")[0]
        if not rows:
            return 0, {}
        return int(rows[0]["version"]), json.loads(rows[0]["doc"])

    def save(self, version, leases):
        doc = base64.b64encode(json.dumps(leases, sort_keys=True).encode()).decode()
        results = self.query(
            f"INSERT IGNORE INTO docs VALUES ('{self.NAME}', 0, '{{}}'); "
            f"UPDATE docs SET doc = FROM_BASE64('{doc}'), version = version + 1 "
            f"WHERE name = '{self.NAME}' AND version = {int(version)}; SELECT ROW_COUNT() AS n")
        if int(results[-1][0]["n"]) != 1:
            raise Conflict


def shared_store(directory):
    if not os.environ.get("KULUU_LEASE_DIR"):
        try:
            metadata = json.loads((ROOT / ".beads/metadata.json").read_text())
        except (OSError, ValueError):
            metadata = {}
        if metadata.get("dolt_mode") == "server" and metadata.get("dolt_server_host"):
            return DoltStore(metadata)
    return FileStore(directory)


@contextlib.contextmanager
def locked_state(directory, *, write=True):
    """Yield every unexpired lease, local and shared, under the local registry lock.

    A reader passes `write=False` and changes nothing. A writer's shared changes are saved by
    compare-and-swap and raise `Conflict` when another machine wrote first; `main` then reruns
    the command. When the shared store is unreachable, local leases still work, and changing a
    shared lease fails with `Unavailable` instead of granting it unseen by other machines.
    """
    directory.mkdir(parents=True, exist_ok=True)
    with open(directory / "leases.lock", "a+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        path = directory / "leases.json"
        try:
            local = json.loads(path.read_text()) if path.exists() else {}
        except json.JSONDecodeError:
            local = {}
        store = shared_store(directory)
        try:
            version, shared = store.load()
            reachable = True
        except Unavailable as error:
            version, shared, reachable = 0, {}, False
            print(f"warning: shared leases unavailable: {error}", file=sys.stderr)
        now = time.time()
        live = {name: lease for name, lease in local.items() if lease["expires"] > now}
        # The local file also mirrors shared leases for older copies of this script in other worktrees.
        # A shared lease without the mirror flag was recorded locally, by an older copy or before the
        # shared store existed; it moves to the shared store on the next write.
        mirrored = {name: lease for name, lease in live.items() if lease.get("mirror")}
        legacy = {name: lease for name, lease in live.items() if not is_local(name) and not lease.get("mirror")}
        local = {name: lease for name, lease in live.items() if is_local(name)}
        shared = {name: lease for name, lease in shared.items()
                  if isinstance(lease, dict) and lease.get("expires", 0) > now and not is_local(name)}
        # Copies, so in-place changes such as renew differ from the snapshot and get saved.
        state = {name: dict(lease) for name, lease in {**local, **legacy, **shared}.items()}
        host = socket.gethostname()
        for name in [name for name, lease in state.items() if launcher_gone(name, lease, host)]:
            del state[name]  # pruned with the next write, like an expired lease
        yield state
        if not write:
            return
        new_shared = {name: lease for name, lease in state.items() if not is_local(name)}
        keep_locally = {name: lease for name, lease in state.items() if is_local(name)}
        if not reachable:
            if new_shared != {**legacy, **shared}:
                raise Unavailable("cannot change shared leases while the shared store is unreachable")
            keep_locally.update(mirrored)
            keep_locally.update(legacy)
        else:
            if new_shared != shared:
                store.save(version, new_shared)
            keep_locally.update({name: {**lease, "mirror": True} for name, lease in new_shared.items()})
        temporary = path.with_suffix(".tmp")
        temporary.write_text(json.dumps(keep_locally, indent=2, sort_keys=True) + "\n")
        temporary.replace(path)


def process_start(pid):
    """Return the start time of a running process in epoch seconds, or None if it is not running."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return None
    except PermissionError:
        pass
    text = subprocess.run(["ps", "-o", "lstart=", "-p", str(pid)], capture_output=True, text=True).stdout
    try:
        return time.mktime(time.strptime(" ".join(text.split()), "%a %b %d %H:%M:%S %Y"))
    except ValueError:
        return 0.0  # running, start unknown


def launcher_gone(name, lease, host=None):
    """True for a `session:` lease or queue entry whose launcher on this machine has exited.

    `scripts/goal` records its own shell as the launcher and renews the lease while that shell runs.
    A process that started after the lease was granted reuses the PID, so it does not count.
    Only the recording machine can check, so leases from other machines are never judged gone.
    """
    if not name.startswith(("session:", "queue:")) or lease.get("host") != (host or socket.gethostname()):
        return False
    started = process_start(int(lease.get("pid", 0)))
    return started is None or started > lease.get("acquired", 0) + 5


@functools.lru_cache(maxsize=None)
def build_identity(name, checkout):
    """The folder a `build:<name>` lease covers: `idx-pool-1` and `target/idx-pool-1` are below `checkout`."""
    path = Path(name)
    if not path.is_absolute():
        if len(path.parts) == 1 and name != "target":
            path = Path("target") / path
        path = main_checkout(checkout) / path
    return os.path.realpath(path)


def aliases_of(state, resource):
    """The names in `state` that lease what `resource` names, `resource` itself first.

    Two names match only for one build folder. A worktree's own `target` is a different folder.
    """
    found = [resource] if resource in state else []
    if resource.startswith("build:"):
        wanted = build_identity(resource[6:], ROOT)
        found += [name for name in state
                  if name != resource and name.startswith("build:") and build_identity(name[6:], ROOT) == wanted]
    return found


def free_for(state, resource, owner):
    """True when nobody holds `resource`, or `owner` already holds it under one of its names.

    Two owners that hold two names of one folder, from before the names matched, both keep theirs.
    """
    names = aliases_of(state, resource)
    return not names or any(state[name]["owner"] == owner for name in names)


def grant(state, resources, owner, ttl, note):
    now = time.time()
    for resource in resources:
        # A holder keeps the name it first took, so one folder stays one lease.
        held = [name for name in aliases_of(state, resource) if state[name]["owner"] == owner]
        for other in aliases_of(state, resource):
            if other != resource and state[other]["owner"] != owner:
                print(f"warning: {other} is the same folder and {state[other]['owner']} holds it", file=sys.stderr)
        resource = held[0] if held else resource
        state[resource] = {
            "owner": owner, "note": note, "acquired": now, "expires": now + ttl, "beat": now, "ttl": ttl,
            # KULUU_LEASE_PID names a longer-lived launcher, such as the shell in scripts/goal.
            "host": socket.gethostname(), "pid": int(os.environ.get("KULUU_LEASE_PID") or os.getppid()),
        }


def registry_accounts():
    data = json.loads(REGISTRY.read_text())
    root = resolve(data["credentials_root"], ROOT)
    accounts = []
    for entry in data["accounts"]:
        entry = dict(entry)
        entry["resource"] = f"account:{entry['account']}"
        entry["credentials"] = str(root / entry["credentials"])
        accounts.append(entry)
    return accounts


def pool_candidates(pool):
    """Return candidate groups of accounts. Each group is granted atomically."""
    accounts = [a for a in registry_accounts() if not a.get("reserved")]
    if pool == "pair":
        by_name = {a["account"]: a for a in accounts}
        pairs = [[a, by_name[a["pair"]]] for a in accounts
                 if a["side"] == "reference" and a.get("pair") in by_name]
        spare = [a for a in accounts if a["side"] == "any"]
        pairs += [[x, y] for i, x in enumerate(spare) for y in spare[i + 1:]]
        return pairs
    preferred = [[a] for a in accounts if a["side"] == pool]
    return preferred + [[a] for a in accounts if a["side"] == "any"]


def named_account(name):
    """Return the registry account `name`, reserved or not, as a one-account group; None if unknown."""
    return [a for a in registry_accounts() if a["account"] == name][:1] or None


def missing_credentials(group):
    """The credential files of a group that this host lacks, found without reading any."""
    return [a["credentials"] for a in group if not Path(a["credentials"]).is_file()]


def holder_text(state, resources):
    lines = []
    for resource in dict.fromkeys(name for r in resources for name in aliases_of(state, r)):
        lease = state.get(resource)
        if lease:
            left = int(lease["expires"] - time.time())
            where = f" on {lease['host']}" if lease.get("host") else ""
            lines.append(f"{resource}: held by {lease['owner']}{where} for {left}s more ({lease['note']})")
    return "\n".join(lines)


def port_of(resource):
    match = PORT_RESOURCE.search(resource)
    return int(match.group(1)) if match else None


def port_free(port):
    """True when a fresh listener could bind the loopback port now.

    SO_REUSEADDR stays off so a closing socket still counts as busy. The
    reference control server fails with "address already in use" in that window.
    """
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        try:
            probe.bind(("127.0.0.1", port))
        except OSError:
            return False
    return True


def listeners(port, wait=None):
    """Return (pid, executable) for each process listening on the TCP port.

    When `lsof` gives no answer, the launch record of the port names the client. Without a usable record the
    listener is unknown, and this raises lsof_deadline.NoAnswer."""
    try:
        pids = lsof_deadline.lsof("-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t", wait=wait).stdout.split()
    except lsof_deadline.NoAnswer:
        import stop_client
        pid = stop_client.recorded_client(port)
        if pid is None:
            raise
        return [(pid, stop_client.executable(pid))]
    found = []
    for pid in dict.fromkeys(pids):
        try:
            exe = lsof_deadline.lsof("-nP", "-a", "-p", pid, "-d", "txt", "-Fn", wait=wait).stdout
            path = next((line[1:] for line in exe.splitlines() if line.startswith("n")), "")
        except lsof_deadline.NoAnswer:
            import stop_client
            path = stop_client.executable(int(pid))
        found.append((int(pid), path))
    return found


def busy_port_holder(port):
    """Name what keeps the port busy, for a refusal message."""
    try:
        # The caller holds the lease store lock, so the wait is short.
        return describe(listeners(port, wait=10.0)) or 'a closing socket'
    except lsof_deadline.NoAnswer:
        return 'an unknown process (lsof gave no answer)'


def describe(procs):
    return ", ".join(f"PID {pid} ({Path(path).name or 'unknown'})" for pid, path in procs)


def is_reference_executable(path):
    resolved = Path(path).resolve()
    # A worktree launches the main checkout's reference app, so both roots count.
    inside = any(resolved.is_relative_to(base) for base in {ROOT, main_checkout(ROOT)})
    return inside and REFERENCE_APP in resolved.parts


def acquire_build(args):
    """Lease the first free pooled build directory and print its `CARGO_TARGET_DIR`."""
    with locked_state(lease_dir()) as state:
        names = [f"build:{name}" for name in BUILD_POOL]
        # A holder gets its own directory back, so one session keeps one warm directory.
        for name in sorted(names, key=lambda name: all(state[n]["owner"] != args.owner for n in aliases_of(state, name))):
            if free_for(state, name, args.owner):
                grant(state, [name], args.owner, args.ttl, args.note)
                print(f"target/{name.removeprefix('build:')}")
                return 0
        print("Every pooled build directory is held. Wait for one, or lease an auxiliary "
              "`build:idx-<actor>` directory when the work cannot wait.", file=sys.stderr)
        print(holder_text(state, names), file=sys.stderr)
        return EXIT_HELD


def canonical(resource):
    return ALIASES.get(resource, resource)


def queue_key(owner):
    return QUEUE_PREFIX + owner


def queue_of(state):
    """Return the lock queue entries, first in line first."""
    entries = [lease for name, lease in state.items() if name.startswith(QUEUE_PREFIX)]
    return sorted(entries, key=lambda lease: (lease["enqueued_at"], lease["owner"]))


def eta_seconds(state, queue, owner):
    """Upper bound on the wait for `owner`: holder's remaining TTL plus the TTL of each entry ahead."""
    holder = state.get(LOCK)
    wait = max(0, holder["expires"] - time.time()) if holder and holder["owner"] != owner else 0
    for entry in queue:
        if entry["owner"] == owner:
            break
        wait += entry["ttl"]
    return int(wait)


def queue_text(state, owner=None):
    queue = queue_of(state)
    if owner is not None:
        spot = next((i for i, entry in enumerate(queue) if entry["owner"] == owner), None)
        if spot is None:
            return f"{owner} is not queued for {LOCK}"
        return f"{LOCK}: {owner} is position {spot + 1} of {len(queue)}, ETA up to {eta_seconds(state, queue, owner)}s"
    return "\n".join(
        f"{LOCK} queue {i + 1}: {entry['owner']} on {entry['host']}, wants {entry['ttl']}s, "
        f"waiting {int(time.time() - entry['enqueued_at'])}s ({entry['note']})"
        for i, entry in enumerate(queue))


def enqueue(state, owner, ttl, note, heartbeat):
    now = time.time()
    previous = state.get(queue_key(owner))
    if previous and (previous["ttl"], previous["note"]) == (ttl, note) \
            and now - (previous["expires"] - heartbeat) <= heartbeat / 3:
        return  # heartbeat still fresh; skip the write
    state[queue_key(owner)] = {
        "owner": owner, "note": note, "ttl": ttl, "host": socket.gethostname(), "pid": os.getpid(),
        "enqueued_at": previous["enqueued_at"] if previous else now,
        "acquired": previous["acquired"] if previous else now, "expires": now + heartbeat,
    }


def lock_step(args):
    """One locked attempt to take `server:lock`. Sets `args.status` to granted, waiting or held."""
    with locked_state(lease_dir()) as state:
        holder = state.get(LOCK)
        if holder and holder["owner"] == args.owner:
            state.pop(queue_key(args.owner), None)
            grant(state, [LOCK], args.owner, args.ttl, args.note)
            args.status = "granted"
            print(LOCK)
            return 0
        if args.wait:
            enqueue(state, args.owner, args.ttl, args.note, args.heartbeat)
        queue = queue_of(state)
        first = not queue or queue[0]["owner"] == args.owner
        if free_for(state, LOCK, args.owner) and first:
            state.pop(queue_key(args.owner), None)
            grant(state, [LOCK], args.owner, args.ttl, args.note)
            args.status = "granted"
            print(LOCK)
            return 0
        args.status = "waiting" if args.wait else "held"
        args.position = next((i + 1 for i, entry in enumerate(queue) if entry["owner"] == args.owner), None)
        args.queued = len(queue)
        args.eta = eta_seconds(state, queue, args.owner)
        if not args.wait:
            held = holder_text(state, [LOCK]) or f"{LOCK}: free, but others are queued"
            print(f"{held}\n{LOCK} queue length: {len(queue)}", file=sys.stderr)
        return EXIT_HELD


def leave_queue(args):
    """Remove the owner's queue entry, and its lease when `args.release` is set and the owner holds it."""
    with locked_state(lease_dir()) as state:
        state.pop(queue_key(args.owner), None)
        holder = state.get(LOCK)
        if getattr(args, "release", False) and holder and holder["owner"] == args.owner:
            del state[LOCK]
    return 0


def terminate(*_):
    raise KeyboardInterrupt


def wait_for_lock(args):
    """Queue for `server:lock` and block until it is granted, `--wait-timeout` passes or the wait is interrupted."""
    deadline = time.monotonic() + args.wait_timeout
    args.heartbeat = max(30, int(args.poll * 5))
    leaving = argparse.Namespace(handler=leave_queue, owner=args.owner)
    shown = None
    # SIGHUP covers a closed ssh session, such as a forwarded lock acquire.
    previous = {sig: signal.signal(sig, terminate) for sig in (signal.SIGTERM, signal.SIGHUP)}
    try:
        while True:
            args.status = args.position = None
            code = run(args)
            if code != EXIT_HELD or args.status == "granted":
                return code
            # A held result without a status, such as exhausted conflict reruns, is a retry.
            if args.status == "waiting" and (args.position, args.queued) != shown:
                shown = (args.position, args.queued)
                print(f"{LOCK}: position {args.position} of {args.queued}, ETA up to {args.eta}s", flush=True)
            if time.monotonic() >= deadline:
                run(leaving)
                print(f"{LOCK}: not granted within {args.wait_timeout}s; left the queue", file=sys.stderr)
                return EXIT_HELD
            time.sleep(min(args.poll, max(0.0, deadline - time.monotonic())))
    except KeyboardInterrupt:
        leaving.release = args.status == "granted"
        run(leaving)
        print(f"{LOCK}: wait interrupted; left the queue", file=sys.stderr)
        return EXIT_HELD
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


def queue_command(args):
    with locked_state(lease_dir(), write=False) as state:
        print(queue_text(state, args.owner) if args.owner else queue_text(state) or f"{LOCK} queue is empty")
        return 0 if args.owner is None or any(e["owner"] == args.owner for e in queue_of(state)) else 1


def acquire(args):
    if args.pool == "build":
        return acquire_build(args)
    if args.resources == [LOCK]:
        return lock_step(args)
    with locked_state(lease_dir()) as state:
        if args.account:
            group = named_account(args.account)
            if group is None:
                print(f"No account {args.account} in {REGISTRY.name}.", file=sys.stderr)
                return EXIT_USAGE
            missing = missing_credentials(group)
            if missing:
                print(f"Credential file of {args.account} is missing on this host ({socket.gethostname()}): "
                      f"{', '.join(missing)}", file=sys.stderr)
                return EXIT_HELD
            names = [a["resource"] for a in group]
            if not all(free_for(state, name, args.owner) for name in names):
                print(holder_text(state, names), file=sys.stderr)
                return EXIT_HELD
            grant(state, names, args.owner, args.ttl, args.note)
            print(json.dumps(group, indent=2))
            return 0
        if args.pool:
            candidates = pool_candidates(args.pool)
            usable = [g for g in candidates if not missing_credentials(g)]
            skipped = len(candidates) - len(usable)
            for group in usable:
                names = [a["resource"] for a in group]
                if all(free_for(state, name, args.owner) for name in names):
                    grant(state, names, args.owner, args.ttl, args.note)
                    print(json.dumps(group, indent=2))
                    return 0
            print(f"No free {args.pool} accounts in {REGISTRY.name}. Add some: run "
                  "`python3 scripts/provision_trial_pair.py --pairs 2`. It is pre-authorized "
                  "(`--dry-run` shows the plan).", file=sys.stderr)
            if skipped:
                missing = dict.fromkeys(path for g in candidates for path in missing_credentials(g))
                print(f"Skipped {skipped} {args.pool} candidates: credential files missing on this host "
                      f"({socket.gethostname()}): {', '.join(missing)}", file=sys.stderr)
            print(holder_text(state, [a["resource"] for g in usable for a in g]), file=sys.stderr)
            return EXIT_HELD
        busy = []
        for resource in args.resources:
            if not free_for(state, resource, args.owner):
                continue
            port = port_of(resource)
            renewing = state.get(resource, {}).get("owner") == args.owner
            if port is not None and not renewing and not port_free(port):
                busy.append(f"{resource}: port still in use by {busy_port_holder(port)}")
                continue
            grant(state, [resource], args.owner, args.ttl, args.note)
            print(resource)
            return 0
        print("\n".join(filter(None, [holder_text(state, args.resources)] + busy)), file=sys.stderr)
        if busy:
            print("Wait for the port to settle, or free it with `lease.py clear` if its process is stale.",
                  file=sys.stderr)
        return EXIT_HELD


def is_shared_use(resource):
    """True for leases that other processes of the same owner rely on: the local server stack and the session.

    `release --all` keeps them. A worker that frees its own resources must not stop the stack another worker
    runs on, or end the session lease its launcher keeps renewed.
    """
    return resource.startswith(("local-server", "session:"))


def release(args):
    with locked_state(lease_dir()) as state:
        names = args.resources
        if args.all:
            owned = [n for n, lease in state.items() if lease["owner"] == args.owner]
            names = owned if args.include_shared else [n for n in owned if not is_shared_use(n)]
            for name in sorted(set(owned) - set(names)):
                print(f"kept {name}: another process may still use it; release it by name or add --include-shared",
                      file=sys.stderr)
        for name in map(canonical, names):
            if name == LOCK and state.pop(queue_key(args.owner), None):
                print(f"dequeued {args.owner} from {LOCK}")
            held = aliases_of(state, name)
            if not held:
                continue
            releasing = [n for n in held if args.force or state[n]["owner"] == args.owner]
            if not releasing:
                print(f"{held[0]}: held by {state[held[0]]['owner']}; use --force only for a confirmed stale lease",
                      file=sys.stderr)
                return EXIT_HELD
            for n in releasing:
                del state[n]
                print(f"released {n}")
    return 0


def clear(args):
    """Terminate a stale reference process that holds a leased control port, or clear a lock queue entry."""
    if canonical(args.resource) == LOCK:
        with locked_state(lease_dir()) as state:
            if state.pop(queue_key(args.owner), None) is None:
                print(f"{args.owner} is not queued for {LOCK}")
            else:
                print(f"cleared {args.owner} from the {LOCK} queue")
        return 0
    port = port_of(args.resource)
    if port is None or not args.resource.startswith("reference-port:"):
        print("clear supports reference-port:<port> resources only", file=sys.stderr)
        return 2
    with locked_state(lease_dir()) as state:
        lease = state.get(args.resource)
        if lease and lease["owner"] != args.owner and not args.force:
            print(f"{args.resource}: held by {lease['owner']}; its process may be live. "
                  "Use --force only when that session is gone.", file=sys.stderr)
            return EXIT_HELD
    try:
        procs = listeners(port)
    except lsof_deadline.NoAnswer:
        print(f"refusing: lsof gave no answer for port {port} and no launch record names its client; "
              "nothing was signalled", file=sys.stderr)
        return EXIT_HELD
    if not procs:
        print(f"port {port} has no listener" + ("" if port_free(port) else "; a closing socket will settle"))
        return 0
    foreign = [(pid, path) for pid, path in procs if not is_reference_executable(path)]
    if foreign:
        print(f"refusing: port {port} is held by a non-reference process: {describe(foreign)}", file=sys.stderr)
        return EXIT_HELD
    if not args.yes:
        print(f"would terminate {describe(procs)} on port {port}; re-run with --yes")
        return 0
    for pid, _ in procs:
        os.kill(pid, signal.SIGKILL if args.kill else signal.SIGTERM)
    deadline = time.time() + args.wait
    while time.time() < deadline and not port_free(port):
        time.sleep(0.5)
    if not port_free(port):
        print(f"port {port} still busy after {args.wait}s; re-run with --kill", file=sys.stderr)
        return EXIT_HELD
    print(f"cleared port {port}. A forced exit can leave the account logged in on the server "
          "until timeout; record the clear in Beads.")
    return 0


def renew(args):
    with locked_state(lease_dir()) as state:
        for name in map(canonical, args.resources):
            held = [n for n in aliases_of(state, name) if state[n]["owner"] == args.owner]
            if not held:
                print(f"{name}: not held by {args.owner}", file=sys.stderr)
                return EXIT_HELD
            for n in held:
                lease = state[n]
                lease["beat"] = time.time()
                lease["expires"] = lease["beat"] + args.ttl
                lease["ttl"] = args.ttl
                print(f"renewed {n}")
    return 0


def renew_owned(owner, default_ttl=1800):
    """Extend every live lease `owner` holds by its own TTL and return the names.

    An expired lease is pruned before this runs, so it is never revived, and a lease that another
    owner took stays theirs. Queue entries have their own heartbeat and are skipped.
    """
    with locked_state(lease_dir()) as state:
        now = time.time()
        names = [name for name, lease in state.items()
                 if lease.get("owner") == owner and not name.startswith(QUEUE_PREFIX)]
        for name in names:
            lease = state[name]
            lease["beat"] = now
            lease["expires"] = now + lease.get("ttl", default_ttl)
        return names


def beat(args):
    """Record that the owner is alive, without changing any expiry. `reap` reads this heartbeat."""
    with locked_state(lease_dir()) as state:
        mine = [lease for lease in state.values() if lease["owner"] == args.owner]
        for lease in mine:
            lease["beat"] = time.time()
        print(f"beat {len(mine)} leases of {args.owner}")
    return 0


def list_leases(args):
    with locked_state(lease_dir(), write=False) as state:
        if args.json:
            print(json.dumps(state, indent=2, sort_keys=True))
        else:
            names = sorted(name for name in state if not name.startswith(QUEUE_PREFIX))
            print("\n".join(filter(None, [holder_text(state, names), queue_text(state)])) or "no active leases")
    return 0


def main(argv=None):
    link_beads(ROOT)
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)

    def owned(p):
        p.add_argument("--owner", default=os.environ.get("BEADS_ACTOR"),
                       help="Lease owner (default: $BEADS_ACTOR).")

    p = sub.add_parser("acquire", help="Lease the first free resource, or a registry account pool.")
    p.add_argument("resources", nargs="*", help="Candidate resources, tried in order, e.g. reference-port:54300.")
    p.add_argument("--pool", choices=["reference", "kuluu", "any", "pair", "build"],
                   help="Lease trial accounts from docs/trial-characters.json; 'pair' leases one per client. "
                        "'build' leases a shared warm build directory and prints its CARGO_TARGET_DIR.")
    p.add_argument("--account", help="Lease one named registry account, including a reserved fixture account "
                                     "that no pool hands out (such as the bazaar seller).")
    p.add_argument("--ttl", type=seconds, default=seconds("2h"))
    p.add_argument("--note", default="", help="Why the resource is held, e.g. a Bead id.")
    p.add_argument("--wait", action="store_true", help=f"Queue for {LOCK} and block until it is granted.")
    p.add_argument("--wait-timeout", type=seconds, default=seconds("30m"),
                   help="With --wait, give up and leave the queue after this long (default 30m).")
    p.add_argument("--poll", type=float, default=5.0, help=argparse.SUPPRESS)
    owned(p)
    p.set_defaults(handler=acquire)

    p = sub.add_parser("release", help="Release your leases.")
    p.add_argument("resources", nargs="*")
    p.add_argument("--all", action="store_true",
                   help="Release every lease you own, except the local server and session leases.")
    p.add_argument("--include-shared", action="store_true",
                   help="With --all, also release the local server and session leases.")
    p.add_argument("--force", action="store_true", help="Release another owner's confirmed stale lease.")
    owned(p)
    p.set_defaults(handler=release)

    p = sub.add_parser("clear", help="Terminate a stale reference process holding a control port.")
    p.add_argument("resource", help="reference-port:<port>")
    p.add_argument("--yes", action="store_true", help="Terminate; without it, only show what would happen.")
    p.add_argument("--kill", action="store_true", help="Send SIGKILL instead of SIGTERM.")
    p.add_argument("--wait", type=float, default=15, help="Seconds to wait for the port to free.")
    p.add_argument("--force", action="store_true", help="Clear even though another owner holds the lease.")
    owned(p)
    p.set_defaults(handler=clear)

    p = sub.add_parser("renew", help="Extend your leases.")
    p.add_argument("resources", nargs="+")
    p.add_argument("--ttl", type=seconds, default=seconds("2h"))
    owned(p)
    p.set_defaults(handler=renew)

    p = sub.add_parser("beat", help="Refresh the heartbeat of your leases without extending them.")
    owned(p)
    p.set_defaults(handler=beat)

    p = sub.add_parser("reap", help="Release the leases of dead owners and stop their servers; see lease_reap.py.")
    import lease_reap
    lease_reap.add_arguments(p)
    p.set_defaults(handler=lambda a: lease_reap.command(a, sys.modules[__name__]))

    p = sub.add_parser("queue", help=f"Show the {LOCK} queue, or one owner's position and ETA.")
    p.add_argument("resource", nargs="?", default=LOCK, choices=[LOCK, *ALIASES])
    p.add_argument("--owner", default=None)
    p.set_defaults(handler=queue_command)

    p = sub.add_parser("list", help="Show active leases.")
    p.add_argument("--json", action="store_true")
    p.set_defaults(handler=list_leases)

    args = parser.parse_args(argv)
    if args.command == "acquire":
        if not (args.resources or args.pool or args.account):
            parser.error("acquire needs resources, --pool or --account")
        if args.account and (args.resources or args.pool or args.wait):
            parser.error("--account stands alone")
        for resource in args.resources:
            if resource in RETIRED:
                print(RETIRED[resource], file=sys.stderr)
                return EXIT_USAGE
        args.resources = [canonical(resource) for resource in args.resources]
        if args.wait and args.resources != [LOCK]:
            parser.error(f"--wait applies to {LOCK} only")
        if LOCK in args.resources and (len(args.resources) > 1 or args.pool):
            parser.error(f"lease {LOCK} alone")
    if args.command == "reap":
        return args.handler(args)  # runs servers and waits, so it manages its own retries
    if args.command in {"acquire", "release", "renew", "clear", "beat"} and not args.owner:
        parser.error("set --owner or BEADS_ACTOR")
    if args.command == "acquire":
        problem = inherited_owner_problem(args.owner)
        if problem:
            print(f"lease: {problem}", file=sys.stderr)
            return EXIT_USAGE
    if args.command == "acquire" and args.wait:
        return wait_for_lock(args)
    return run(args)


def run(args, attempts=6):
    """Run the command, and rerun it when another machine changed the shared leases first.

    Output is held until an attempt succeeds, so a rerun does not print twice.
    """
    for attempt in range(attempts):
        out, err = io.StringIO(), io.StringIO()
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = args.handler(args)
        except Conflict:
            time.sleep(random.uniform(0.1, 0.4) * (attempt + 1))
            continue
        except Unavailable as error:
            sys.stderr.write(err.getvalue())
            print(f"shared lease store unavailable: {error}", file=sys.stderr)
            return 4
        sys.stdout.write(out.getvalue())
        sys.stderr.write(err.getvalue())
        return code
    print("shared leases kept changing; try again", file=sys.stderr)
    return EXIT_HELD


if __name__ == "__main__":
    sys.exit(main())
