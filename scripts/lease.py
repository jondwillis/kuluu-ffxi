#!/usr/bin/env python3
"""Advisory leases on shared local resources for concurrent agent sessions.

Agents in different harnesses share trial accounts, the reference control port,
the trial server clock, and build directories. A lease records who holds a
resource and until when. Leases are advisory: they prevent collisions between
cooperating agents, not misuse.

Build directories and ports belong to one machine. Their leases live in the Git
common directory, so every worktree on this machine sees them. Every other lease,
such as trial accounts, the server clock, weather, re-trial families, and sessions,
names a resource that all machines share. Those leases live in one document on the
shared Dolt server named in `.beads/metadata.json`, database `kuluu_coord`.
A write replaces that document only if no other machine changed it since the read;
otherwise the command runs again. Expired leases are ignored and pruned on the next write.
A `session:` lease also ends when its launcher process on the recording machine has exited.
"""

import argparse
import base64
import contextlib
import fcntl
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

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "docs/trial-characters.json"
DURATION = re.compile(r"(\d+)([smhd])\Z")
UNITS = {"s": 1, "m": 60, "h": 3600, "d": 86400}
EXIT_HELD = 3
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
    """True for resources that exist once per machine: build directories and ports."""
    return resource.startswith("build:") or PORT_RESOURCE.search(resource) is not None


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
        state = {**local, **legacy, **shared}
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
    """True for a `session:` lease whose launcher on this machine has exited.

    `scripts/goal` records its own shell as the launcher and renews the lease while that shell runs.
    A process that started after the lease was granted reuses the PID, so it does not count.
    Only the recording machine can check, so leases from other machines are never judged gone.
    """
    if not name.startswith("session:") or lease.get("host") != (host or socket.gethostname()):
        return False
    started = process_start(int(lease.get("pid", 0)))
    return started is None or started > lease.get("acquired", 0) + 5


def free_for(state, resource, owner):
    lease = state.get(resource)
    return lease is None or lease["owner"] == owner


def grant(state, resources, owner, ttl, note):
    now = time.time()
    for resource in resources:
        state[resource] = {
            "owner": owner, "note": note, "acquired": now, "expires": now + ttl,
            # KULUU_LEASE_PID names a longer-lived launcher, such as the shell in scripts/goal.
            "host": socket.gethostname(), "pid": int(os.environ.get("KULUU_LEASE_PID") or os.getppid()),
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


def listeners(port):
    """Return (pid, executable) for each process listening on the TCP port."""
    pids = subprocess.run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"],
                          capture_output=True, text=True).stdout.split()
    found = []
    for pid in dict.fromkeys(pids):
        exe = subprocess.run(["lsof", "-nP", "-a", "-p", pid, "-d", "txt", "-Fn"],
                             capture_output=True, text=True).stdout
        path = next((line[1:] for line in exe.splitlines() if line.startswith("n")), "")
        found.append((int(pid), path))
    return found


def describe(procs):
    return ", ".join(f"PID {pid} ({Path(path).name or 'unknown'})" for pid, path in procs)


def is_reference_executable(path):
    resolved = Path(path).resolve()
    return resolved.is_relative_to(ROOT) and REFERENCE_APP in resolved.parts


def acquire_build(args):
    """Lease the first free pooled build directory and print its `CARGO_TARGET_DIR`."""
    with locked_state(lease_dir()) as state:
        names = [f"build:{name}" for name in BUILD_POOL]
        # A holder gets its own directory back, so one session keeps one warm directory.
        for name in sorted(names, key=lambda name: state.get(name, {}).get("owner") != args.owner):
            if free_for(state, name, args.owner):
                grant(state, [name], args.owner, args.ttl, args.note)
                print(f"target/{name.removeprefix('build:')}")
                return 0
        print("Every pooled build directory is held. Wait for one, or lease an auxiliary "
              "`build:idx-<actor>` directory when the work cannot wait.", file=sys.stderr)
        print(holder_text(state, names), file=sys.stderr)
        return EXIT_HELD


def acquire(args):
    if args.pool == "build":
        return acquire_build(args)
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
        busy = []
        for resource in args.resources:
            if not free_for(state, resource, args.owner):
                continue
            port = port_of(resource)
            renewing = state.get(resource, {}).get("owner") == args.owner
            if port is not None and not renewing and not port_free(port):
                busy.append(f"{resource}: port still in use by {describe(listeners(port)) or 'a closing socket'}")
                continue
            grant(state, [resource], args.owner, args.ttl, args.note)
            print(resource)
            return 0
        print("\n".join(filter(None, [holder_text(state, args.resources)] + busy)), file=sys.stderr)
        if busy:
            print("Wait for the port to settle, or free it with `lease.py clear` if its process is stale.",
                  file=sys.stderr)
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


def clear(args):
    """Terminate a stale reference process that still holds a leased control port."""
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
    procs = listeners(port)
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
        for name in args.resources:
            lease = state.get(name)
            if lease is None or lease["owner"] != args.owner:
                print(f"{name}: not held by {args.owner}", file=sys.stderr)
                return EXIT_HELD
            lease["expires"] = time.time() + args.ttl
            print(f"renewed {name}")
    return 0


def list_leases(args):
    with locked_state(lease_dir(), write=False) as state:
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
    p.add_argument("--pool", choices=["reference", "kuluu", "any", "pair", "build"],
                   help="Lease trial accounts from docs/trial-characters.json; 'pair' leases one per client. "
                        "'build' leases a shared warm build directory and prints its CARGO_TARGET_DIR.")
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

    p = sub.add_parser("list", help="Show active leases.")
    p.add_argument("--json", action="store_true")
    p.set_defaults(handler=list_leases)

    args = parser.parse_args(argv)
    if args.command == "acquire" and not (args.resources or args.pool):
        parser.error("acquire needs resources or --pool")
    if args.command in {"acquire", "release", "renew", "clear"} and not args.owner:
        parser.error("set --owner or BEADS_ACTOR")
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
