#!/usr/bin/env python3
"""Admit Kuluu and reference client launches by this host's idle cores and free memory.

The gate has no fixed client count. A launch waits while too few cores are idle,
or while the launch would leave too little memory.
Idle cores come from the kernel's cumulative CPU tick counters, not from the load average.
On macOS the load average can read twice the CPU count while most cores are idle.
Each measurement appends a counter snapshot to a host-local history in the registry directory.
The gate trusts the lowest idle share of the last two short samples and of the last minute.
Snapshots that other checks took recently stand in for fresh samples, so most checks do not wait.
Launches admitted recently count as busy cores until the samples can show them.
Without the counters, the gate falls back to the 1-minute load and the load limit.
An actor (BEADS_ACTOR) that runs one client may start one client of the other kind without idle room,
to finish its pair. It may not start a second client of the same kind that way.
A coordinator can reserve a paired slot for a named worker actor before it dispatches the worker.
A reservation counts as busy cores and memory for every other actor and for the dispatch slot count.
The reserving actor's own launches of the reserved kinds are admitted at once, with the "reserved" rule.
A launch turns its reserved kind into a real client, so nothing counts twice.
A reservation stays while the actor's clients exit between scenario groups.
It ends by `release`, or by its TTL (default 90 min). `reserve` again renews it.
The gate does not keep the host quiet for a timing measurement; other sessions still run.
`run-client.py` and `run-reference.py` call `admit()` before they start a client.
`build_slots.py` runs compilations at a lower priority (nice) and calls `wait_for_build()` before one takes a slot.
Clients preempt niced work, so the gate counts the CPU that niced processes use as idle room.
A compilation waits only while another actor holds a quiet hold for a timing measurement.
A quiet hold is short (default 20 min, at most 60) and ends at `quiet --end` or its TTL.
Each admission appends a line to `admissions.jsonl` in the registry directory, with the rule that admitted it.

  python3 scripts/host_capacity.py            # status: clients, idle cores, memory, free paired slots
  python3 scripts/host_capacity.py --json     # the same status as JSON
  python3 scripts/host_capacity.py check kuluu  # exit 0 if a Kuluu client fits now, 75 if not
  python3 scripts/host_capacity.py reserve --actor survey-x-w12 --pair --ttl 90m  # exit 75 when no slot is free now
  python3 scripts/host_capacity.py release --actor survey-x-w12   # also ends the actor's quiet hold
  python3 scripts/host_capacity.py quiet --actor survey-x-w12 --ttl 20m  # new builds wait during a timing capture
  python3 scripts/host_capacity.py quiet --actor survey-x-w12 --end
  python3 scripts/host_capacity.py reservations [--json]
  python3 scripts/host_capacity.py reap        # release reservations whose actor ran no client for 15 min; scripts/goal runs it
  python3 scripts/host_capacity.py watch --slots 1 --timeout 3600  # exit 0 once a paired slot is free, 75 at timeout
  python3 scripts/host_capacity.py watch --actor A --pair  # wait, then reserve the pair for A in the same step
  python3 scripts/host_capacity.py watch --stream  # also print a line each time the free slot count changes
  python3 scripts/host_capacity.py hook       # Claude Code PreToolUse hook on Agent (context only)

Environment overrides, per host:
  KULUU_IDLE_RESERVE       idle cores to keep after a launch (default 0)
  KULUU_LOAD_LIMIT         expected load per logical CPU, used only without CPU counters (default 1.0)
  KULUU_MEMORY_RESERVE_MB  memory to keep available after a launch (default 1536)
  KULUU_CAPACITY_WAIT      seconds a launch waits for room before it fails (default 900);
                           a build waits out a quiet hold, whatever this value
  KULUU_CAPACITY=off       skip the gate (record why in the Bead)
"""

import argparse
import contextlib
import ctypes
import ctypes.util
import fcntl
import io
import json
import math
import os
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EX_TEMPFAIL = 75

# `cpu` is the load one client adds, in cores; `memory_mb` is its resident memory.
# Measured on the MacBook (M1 Max), 2026-12-15, debug builds, Lower Jeuno, 6 to 9 cores idle:
# Kuluu used 0.41 cores at the default 15 FPS and 0.55 with --timing (30 FPS). Its launch peaked at
# 2.0 cores for 1 s and 0.72 to 0.84 over 10 s, and it held 2.2 to 2.3 GB.
# The reference used 0.25 cores at 15 FPS and 0.47 with --timing, peaked at 0.5 to 0.7, and held 300 MB.
# One budget covers both rates: a --timing pair ran at 1.02 cores.
# Earlier, at 30 FPS: the Mac mini (M1) at load 19 to 41 ran Kuluu at 0.97 to 1.59 cores (2026-12-02).
# A headless Kuluu partner draws nothing. On the Mac mini, 2026-12-22, debug build, alone on the shared server:
# 34 MB footprint, 71 MB peak resident memory, and 0.003 cores. The budget leaves room for a crowded zone.
COST = {
    "kuluu": {"cpu": 0.8, "memory_mb": 2300},
    "reference": {"cpu": 0.3, "memory_mb": 300},
    "headless": {"cpu": 0.05, "memory_mb": 200},
}
# A client admitted `age` seconds ago still counts as pending by the share exp(-age / RAMP_S).
# The minute-long idle window, and the 1-minute load in the fallback, show a new client over about this time.
RAMP_S = 60.0
# Idle samples: SAMPLES consecutive intervals of at least SAMPLE_S, ending now and inside the last SHORT_WINDOW_S,
# and one interval over LONG_WINDOW_S that is at least MIN_LONG_S long. HISTORY_S bounds the snapshot file.
SAMPLE_S = 2.0
SAMPLES = 2
SHORT_WINDOW_S = 15.0
LONG_WINDOW_S = 60.0
MIN_LONG_S = 20.0
HISTORY_S = 180.0
CPU_HISTORY = "cpu-ticks.history"  # not *.json: registered_clients reads those as launch records
# A kept copy may carry any suffix (kuluu-bin, kuluu_post, kuluu-w77-x); the runners always launch it with `play`.
KULUU_ARGS = re.compile(r"(^|/)kuluu[\w.-]*(\s|$).*\splay(\s|$)")
HEADLESS_ARGS = re.compile(r"\s--headless(\s|$)")
REFERENCE_ARGS = re.compile(r"/Final Fantasy XI\.app/Contents/MacOS/Final Fantasy XI(\s|$)")
REGISTERED_GRACE_S = 120
ADMISSIONS = "admissions.jsonl"
RESERVATION_SUFFIX = ".reservation"  # not *.json: registered_clients reads those as launch records
QUIET_SUFFIX = ".quiet"
BUILDING_SUFFIX = ".building"
QUIET_MAX_S = 3600
ACTOR_NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
# Without a lower build priority, a compilation waits until this many cores of room are left.
BUILD_CPU = 1.0


def registry_directory():
    """Host-local directory beside the build leases (same override as lease.py)."""
    override = os.environ.get("KULUU_LEASE_DIR")
    if override:
        base = Path(override)
    else:
        try:
            common = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                                    check=True, capture_output=True, text=True).stdout.strip()
            base = Path(common) / "kuluu-leases"
        except (OSError, subprocess.CalledProcessError):
            base = ROOT / "artifacts"
    path = base / "client-launches"
    path.mkdir(parents=True, exist_ok=True)
    return path


def settings(environment=os.environ):
    cpus = os.cpu_count() or 1
    return {
        "cpus": cpus,
        "load_limit": float(environment.get("KULUU_LOAD_LIMIT", 1.0)),
        "idle_reserve": float(environment.get("KULUU_IDLE_RESERVE", 0.0)),
        "reserve_mb": int(environment.get("KULUU_MEMORY_RESERVE_MB", 1536)),
    }


def swap_used_mb():
    """Swap in use, in MB, or None when the host does not report it. Growth across a build shows memory pressure."""
    try:
        with open("/proc/meminfo") as meminfo:
            fields = dict(line.split(":", 1) for line in meminfo)
        return (int(fields["SwapTotal"].split()[0]) - int(fields["SwapFree"].split()[0])) // 1024
    except (OSError, KeyError, ValueError):
        pass
    try:
        text = subprocess.run(["sysctl", "-n", "vm.swapusage"], check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    match = re.search(r"used = ([\d.]+)M", text)
    return round(float(match.group(1))) if match else None


def available_memory_mb():
    """Memory the kernel can hand out without swapping: free, inactive, speculative and purgeable pages."""
    try:
        with open("/proc/meminfo") as meminfo:
            for line in meminfo:
                if line.startswith("MemAvailable:"):
                    return int(line.split()[1]) // 1024
    except OSError:
        pass
    try:
        text = subprocess.run(["vm_stat"], check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    page = int(re.search(r"page size of (\d+) bytes", text).group(1))
    pages = 0
    for name in ("Pages free", "Pages inactive", "Pages speculative", "Pages purgeable"):
        match = re.search(rf"^{name}:\s+(\d+)\.", text, re.MULTILINE)
        if match:
            pages += int(match.group(1))
    return pages * page // (1024 * 1024)


# libc and the host port, looked up once: each mach_host_self() call adds a port right.
_MACH = {}


def cpu_snapshot():
    """Cumulative CPU ticks of all cores as (idle, total), or None when the host cannot report them."""
    try:
        if sys.platform == "darwin":
            if "libc" not in _MACH:
                libc = ctypes.CDLL(ctypes.util.find_library("c"))
                libc.mach_host_self.restype = ctypes.c_uint
                _MACH["libc"], _MACH["host"] = libc, libc.mach_host_self()
            # HOST_CPU_LOAD_INFO: user, system, idle and nice ticks.
            info, count = (ctypes.c_uint * 4)(), ctypes.c_uint(4)
            if _MACH["libc"].host_statistics(_MACH["host"], 3, info, ctypes.byref(count)) != 0:
                return None
            return info[2], sum(info)
        with open("/proc/stat") as stat:
            ticks = [int(value) for value in stat.readline().split()[1:]]
        return ticks[3], sum(ticks)
    except (OSError, AttributeError, ValueError, IndexError):
        return None


def idle_share(older, newer):
    """The idle share of the CPU between two snapshots, or None when the counters did not advance."""
    total = newer["total"] - older["total"]
    if total <= 0 or newer["idle"] < older["idle"]:
        return None
    return (newer["idle"] - older["idle"]) / total


def read_history(directory):
    try:
        entries = json.loads((directory / CPU_HISTORY).read_text())
        return sorted((entry for entry in entries if {"at", "idle", "total"} <= entry.keys()), key=lambda e: e["at"])
    except (OSError, ValueError, AttributeError, TypeError):
        return []


def write_history(directory, history):
    """Replace the history file in one rename. Concurrent writers may drop a snapshot, which costs a sample."""
    temporary = directory / f"{CPU_HISTORY}.{os.getpid()}"
    try:
        temporary.write_text(json.dumps(history))
        temporary.replace(directory / CPU_HISTORY)
    except OSError:
        temporary.unlink(missing_ok=True)


def idle_cores(cpus, directory, *, snapshot=cpu_snapshot, clock=time.time, sleep=time.sleep):
    """The fewest idle cores over recent short samples and the last minute, as (cores, detail), or (None, {}).

    Measured on the MacBook (M1 Max, 10 CPUs), 2026-12-03: load 22.7 while 64-71% of the CPU was idle.
    One sample can catch a brief lull, so the gate trusts the lowest share.
    """
    def take():
        reading = snapshot()
        if reading is None:
            return None
        history.append({"at": clock(), "idle": reading[0], "total": reading[1]})
        return history[-1]

    now = clock()
    history = [entry for entry in read_history(directory) if 0 <= now - entry["at"] <= HISTORY_S]
    latest = take()
    if latest is None:
        return None, {}
    short = []
    newer = latest
    for older in reversed(history[:-1]):
        if latest["at"] - older["at"] > SHORT_WINDOW_S or len(short) == SAMPLES:
            break
        if newer["at"] - older["at"] >= SAMPLE_S:
            share = idle_share(older, newer)
            if share is None:
                break
            short.append(share)
            newer = older
    while len(short) < SAMPLES:
        sleep(SAMPLE_S)
        previous = history[-1]
        if take() is None:
            break
        share = idle_share(previous, history[-1])
        if share is None:
            break
        short.append(share)
    detail = {}
    if short:
        detail["short"] = round(min(short) * cpus, 1)
    end = history[-1]
    window = [entry for entry in history if MIN_LONG_S <= end["at"] - entry["at"] <= LONG_WINDOW_S]
    if window:
        share = idle_share(window[0], end)
        if share is not None:
            detail["minute"] = round(share * cpus, 1)
    write_history(directory, history)
    if not detail:
        return None, {}
    return min(detail.values()), detail


def running_clients():
    """Map pid → kind for every Kuluu and reference client on this host, in any session."""
    try:
        text = subprocess.run(["ps", "-axo", "pid=,args="], check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return {}
    clients = {}
    for line in text.splitlines():
        pid, _, args = line.strip().partition(" ")
        if REFERENCE_ARGS.search(args):
            clients[int(pid)] = "reference"
        elif KULUU_ARGS.search(args):
            clients[int(pid)] = "headless" if HEADLESS_ARGS.search(args) else "kuluu"
    return clients


def yielding_cores():
    """Cores that niced processes other than clients use now, from `ps`.

    macOS does not count niced time in its nice tick counter, so the idle counters show it as busy.
    Clients at normal priority preempt these processes, so the client gate counts their cores as idle room.
    """
    try:
        text = subprocess.run(["ps", "-axo", "nice=,pcpu=,args="], check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return 0.0
    total = 0.0
    for line in text.splitlines():
        parts = line.split(None, 2)
        try:
            nice, cpu = int(parts[0]), float(parts[1])
        except (IndexError, ValueError):
            continue
        args = parts[2] if len(parts) > 2 else ""
        if nice > 0 and not (KULUU_ARGS.search(args) or REFERENCE_ARGS.search(args)):
            total += cpu / 100
    return round(total, 2)


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def stored(record):
    """The on-disk form of an admission record.

    Every worktree shares the registry, and a copy of this script without the headless kind fails on it.
    The file therefore keeps `kuluu` as the kind and marks the partner with a flag.
    """
    return {**record, "kind": "kuluu", "headless": True} if record["kind"] == "headless" else record


def registered_clients(directory):
    """Read admitted launches: pid → record. Records of exited processes are removed."""
    records = {}
    for path in directory.glob("*.json"):
        try:
            entry = json.loads(path.read_text())
            pid = int(entry["pid"])
        except (OSError, ValueError, KeyError):
            path.unlink(missing_ok=True)
            continue
        if not alive(pid):
            path.unlink(missing_ok=True)
            continue
        if entry.pop("headless", False):
            entry["kind"] = "headless"
        records[pid] = entry
    return records


def reservation_path(directory, actor):
    return directory / f"{actor}{RESERVATION_SUFFIX}"


def read_reservations(directory, now, prune=False):
    """Read live reservations: actor -> {kinds, at, expires}. Expired or unreadable ones are skipped.

    Only a caller that holds the admit lock passes `prune`, so a concurrent renewal is never deleted.
    """
    found = {}
    for path in directory.glob(f"*{RESERVATION_SUFFIX}"):
        try:
            entry = json.loads(path.read_text())
            actor, kinds, expires = str(entry["actor"]), list(entry["kinds"]), float(entry["expires"])
            if expires <= now or not kinds or any(kind not in COST for kind in kinds):
                raise ValueError("expired")
        except (OSError, ValueError, KeyError, TypeError):
            if prune:
                path.unlink(missing_ok=True)
            continue
        found[actor] = {"kinds": sorted(set(kinds)), "at": entry.get("at", now), "expires": expires}
    return found


def quiet_path(directory, actor):
    return directory / f"{actor}{QUIET_SUFFIX}"


def read_quiet(directory, now, prune=False):
    """Read live quiet holds: actor -> expiry time."""
    found = {}
    for path in directory.glob(f"*{QUIET_SUFFIX}"):
        try:
            entry = json.loads(path.read_text())
            actor, expires = str(entry["actor"]), float(entry["expires"])
            if expires <= now:
                raise ValueError("expired")
        except (OSError, ValueError, KeyError, TypeError):
            if prune:
                path.unlink(missing_ok=True)
            continue
        found[actor] = expires
    return found


def building_actors(directory):
    """Actors with a live compilation, running or queued for a slot. A record of an exited pid is removed."""
    found = set()
    for path in directory.glob(f"*{BUILDING_SUFFIX}"):
        try:
            entry = json.loads(path.read_text())
            actor, pid = str(entry["actor"]), int(entry["pid"])
        except (OSError, ValueError, KeyError, TypeError):
            continue
        if alive(pid):
            found.add(actor)
        else:
            path.unlink(missing_ok=True)
    return found


@contextlib.contextmanager
def building(actor, *, directory=None):
    """Mark `actor` as building for this process, so the idle reaper keeps its reservation.

    A worker that builds for its check has no client yet. Without a BEADS_ACTOR there is nothing to mark.
    """
    if not actor:
        yield
        return
    path = None
    try:
        directory = directory or registry_directory()
        path = directory / f"{os.getpid()}{BUILDING_SUFFIX}"
        path.write_text(json.dumps({"actor": actor, "pid": os.getpid(), "at": time.time()}))
    except OSError:
        path = None
    try:
        yield
    finally:
        if path is not None:
            path.unlink(missing_ok=True)


def unfilled(kinds, running):
    """Reserved kinds that the actor does not run yet. `running` lists the kinds of the actor's live clients."""
    return [kind for kind in kinds if kind not in running]


def reserved_for(state, exclude=""):
    """(cores, memory in MB) held by the unfilled reservations of every actor except `exclude`."""
    cpu = memory = 0.0
    for actor, entry in (state.get("reservations") or {}).items():
        if actor != exclude:
            cpu += sum(COST[kind]["cpu"] for kind in entry["unfilled"])
            memory += sum(COST[kind]["memory_mb"] for kind in entry["unfilled"])
    return cpu, memory


def holds_reservation(state, kind, actor):
    return bool(actor) and kind in ((state.get("reservations") or {}).get(actor) or {}).get("unfilled", [])


def measure(directory=None, prune=False):
    directory = directory or registry_directory()
    config = settings()
    records = registered_clients(directory)
    now = time.time()
    # A fresh record covers the moment between admission and exec. After the grace, `ps` is the
    # authority, so a supervisor pid (silent-audio reference) is not counted beside its child.
    clients = {pid: entry.get("kind", "kuluu") for pid, entry in records.items()
               if now - entry.get("at", 0) <= REGISTERED_GRACE_S}
    clients.update(running_clients())
    counts = dict.fromkeys(COST, 0)
    for kind in clients.values():
        counts[kind] += 1
    client_cpu = sum(COST[kind]["cpu"] * count for kind, count in counts.items())
    load1 = os.getloadavg()[0]
    idle, idle_detail = idle_cores(config["cpus"], directory)
    memory = available_memory_mb()
    actors = {}
    for entry in records.values():
        if entry.get("actor"):
            actors.setdefault(entry["actor"], []).append(entry.get("kind", "kuluu"))
    reservations = {}
    for actor, entry in read_reservations(directory, now, prune).items():
        reservations[actor] = {**entry, "unfilled": unfilled(entry["kinds"], actors.get(actor, []))}
    state = {**config, "clients": counts, "reservations": dict(sorted(reservations.items())), "client_cpu": round(client_cpu, 2), "load1": round(load1, 2),
             "yielding_cores": yielding_cores(), "quiet": dict(sorted(read_quiet(directory, now, prune).items())),
             "pending_load": round(pending_load(records.values(), now), 2),
             "available_mb": memory, "actors": {actor: sorted(kinds) for actor, kinds in sorted(actors.items())},
             "idle_cores": idle, "idle_detail": idle_detail}
    return state


def pending_load(records, now):
    """Load that admitted clients will add but the 1-minute average does not show yet."""
    return sum(COST[entry.get("kind", "kuluu")]["cpu"] * math.exp(-max(0.0, now - entry.get("at", 0)) / RAMP_S)
               for entry in records)


def load_room(state):
    """Cores of load left under the limit, after the load now and the pending launches. Used without counters."""
    load = max(0.0, state["load1"] - state.get("yielding_cores", 0.0))
    return state["load_limit"] * state["cpus"] - load - state.get("pending_load", 0.0)


def idle_room(state):
    """Idle cores, plus the cores that niced work would yield, left above the reserve after the pending launches."""
    idle = min(state["cpus"], state["idle_cores"] + state.get("yielding_cores", 0.0))
    return idle - state.get("pending_load", 0.0) - state.get("idle_reserve", 0.0)


def cpu_room(state, actor=""):
    """Cores a new client may take: idle by the counters, or under the load limit when the host has no counters.

    Cores reserved for other actors are not free. The `actor`'s own reservation is.
    """
    room = load_room(state) if state.get("idle_cores") is None else idle_room(state)
    return room - reserved_for(state, actor)[0]


def cpu_rule(state):
    return "load" if state.get("idle_cores") is None else "idle"


def cpu_shortfall(state, cost, actor=""):
    """Why `cost` more cores do not fit now for `actor`, including cores reserved for other actors."""
    pending = state.get("pending_load", 0.0)
    held = reserved_for(state, actor)[0]
    if state.get("idle_cores") is None:
        return (f"no CPU counters, and load {state['load1']} plus {pending + cost:.2f} for this and recent launches "
                f"plus {held:.2f} cores reserved for other actors "
                f"exceeds {state['load_limit'] * state['cpus']:g} ({state['load_limit']:g} per CPU on {state['cpus']} CPUs)")
    return (f"only {state['idle_cores']:g} cores are idle, less than {pending + cost:.2f} for this and recent launches "
            f"plus {held:.2f} cores reserved for other actors and the {state.get('idle_reserve', 0.0):g}-core reserve")


def finishes_pair(state, kind, actor):
    """True when `actor` runs exactly one client, and it is of the other kind.

    Without this, a build that starts between the two launches of a paired worker could strand its pair.
    A second client of the same kind, or a third client, gets no exemption. Headless partners do not count.
    """
    kinds = [entry for entry in state.get("actors", {}).get(actor, []) if entry != "headless"] if actor else []
    return kind != "headless" and len(kinds) == 1 and kinds[0] != kind


def decision(state, kind, actor=""):
    """Return (refusal, rule): why a client of `kind` does not fit now, or None and the rule that admits it.

    The rule is "idle" (idle cores by the counters), "load" (under the load limit, without counters),
    "pair" (finishes a pair), or "reserved" (the actor holds a reservation for this kind).
    """
    cost = COST[kind]
    if holds_reservation(state, kind, actor):
        return None, "reserved"
    if cost["cpu"] <= cpu_room(state, actor) + 1e-9:
        rule = cpu_rule(state)
    elif finishes_pair(state, kind, actor):
        rule = "pair"
    else:
        return cpu_shortfall(state, cost["cpu"], actor), None
    memory = state["available_mb"]
    if memory is not None:
        memory -= reserved_for(state, actor)[1]
    if memory is not None and memory - cost["memory_mb"] < state["reserve_mb"]:
        return (f"available memory {memory} MB minus {cost['memory_mb']} MB is below the "
                f"{state['reserve_mb']} MB reserve"), None
    return None, rule


def refusal(state, kind, actor=""):
    """Why a client of `kind` does not fit now, or None when it fits."""
    return decision(state, kind, actor)[0]


def build_refusal(state, actor="", niced=True):
    """Why a compilation should wait, or None when it may start.

    A niced compilation waits only for another actor's quiet hold. Clients preempt it otherwise.
    A compilation at normal priority also needs a core of room. The holder's own reservation does not count against it.
    """
    holders = [holder for holder in (state.get("quiet") or {}) if holder != actor]
    if holders:
        return f"a timing measurement holds the host quiet: {', '.join(holders)}"
    if niced or BUILD_CPU <= cpu_room(state, actor) + 1e-9:
        return None
    return f"less than {BUILD_CPU:g} core of room: {cpu_shortfall(state, 0.0, actor)}"


def log_admission(directory, record, state, rule):
    """Append one admission with the rule and the readings behind it. A failed write never blocks a launch."""
    entry = {**record, "rule": rule, "load1": state["load1"], "pending_load": state.get("pending_load"),
             "idle_cores": state.get("idle_cores"), "idle_detail": state.get("idle_detail"),
             "clients": state["clients"]}
    try:
        with open(directory / ADMISSIONS, "a", encoding="utf-8") as log:
            log.write(json.dumps(entry) + "\n")
    except OSError:
        pass


def paired_slots(state):
    """Paired workers (one Kuluu and one reference client) that fit in the idle cores and in memory."""
    pair_cpu = COST["kuluu"]["cpu"] + COST["reference"]["cpu"]
    by_load = int((cpu_room(state) + 1e-9) // pair_cpu)
    if state["available_mb"] is None:
        return max(0, by_load)
    pair_memory = COST["kuluu"]["memory_mb"] + COST["reference"]["memory_mb"]
    by_memory = int((state["available_mb"] - reserved_for(state)[1] - state["reserve_mb"]) // pair_memory)
    return max(0, min(by_load, by_memory))


@contextlib.contextmanager
def locked(directory):
    with open(directory / "admit.lock", "a+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(lock, fcntl.LOCK_UN)


def _timing(phase, seconds, environment, **fields):
    try:
        import trial_timing
    except ImportError:
        return
    trial_timing.record(phase, seconds, environment, **fields)


def admit(kind, *, wait=None, poll=10.0, notice=60.0, stream=sys.stderr, environment=os.environ):
    """Wait until a `kind` client fits, then record this pid as an admitted launch.

    Call it just before exec, so the recorded pid becomes the client. Exits with status 75 when no
    room appears within the wait. KULUU_CAPACITY=off skips the gate.
    """
    if environment.get("KULUU_CAPACITY", "").lower() in ("off", "0", "no"):
        print("host capacity: gate skipped (KULUU_CAPACITY=off)", file=stream, flush=True)
        return
    wait = float(environment.get("KULUU_CAPACITY_WAIT", 900)) if wait is None else wait
    directory = registry_directory()
    started = time.monotonic()
    reported = None
    while True:
        with locked(directory):
            state = measure(directory, prune=True)
            reason, rule = decision(state, kind, environment.get("BEADS_ACTOR", ""))
            if reason is None:
                record = {"pid": os.getpid(), "kind": kind, "at": time.time(),
                          "actor": environment.get("BEADS_ACTOR", "")}
                (directory / f"{os.getpid()}.json").write_text(json.dumps(stored(record)))
                log_admission(directory, record, state, rule)
                _timing("admit", time.monotonic() - started, environment, kind=kind, rule=rule)
                print(f"host capacity: {kind} admitted by the {rule} rule after "
                      f"{time.monotonic() - started:.0f} s (load {state['load1']})", file=stream, flush=True)
                return
        waited = time.monotonic() - started
        if waited >= wait:
            print(f"host capacity: no room for a {kind} client after {waited:.0f} s: {reason}. "
                  "Shut down idle clients, wait, or lower the worker count "
                  "(python3 scripts/host_capacity.py shows the state).", file=stream, flush=True)
            _timing("admit-timeout", waited, environment, kind=kind)
            raise SystemExit(EX_TEMPFAIL)
        if reported is None or time.monotonic() - reported >= notice:
            print(f"host capacity: waiting for a {kind} slot: {reason}; waited {waited:.0f} s", file=stream, flush=True)
            reported = time.monotonic()
        time.sleep(poll)


def adopt(pid, kind, environment=os.environ):
    """Move this launcher's admission record to `pid`, the client it started as a child.

    `admit` records the launcher's own pid, which is right only when the launcher execs the client.
    Without this step a child client has no record, and `lease.py reap` cannot tie it to its actor.
    """
    directory = registry_directory()
    with locked(directory):
        (directory / f"{os.getpid()}.json").unlink(missing_ok=True)
        record = {"pid": pid, "kind": kind, "at": time.time(), "actor": environment.get("BEADS_ACTOR", "")}
        (directory / f"{pid}.json").write_text(json.dumps(stored(record)))


def wait_for_build(*, wait=None, poll=10.0, notice=60.0, stream=sys.stderr, environment=os.environ, niced=True):
    """Wait until a compilation may start (see `build_refusal`). Return (state, admitted).

    After the wait the build runs anyway, and `admitted` is False so the caller can shrink it.
    A quiet hold gets at least QUIET_MAX_S, its longest TTL, so no build starts inside a measurement.
    Returns (None, True) when KULUU_CAPACITY=off or the host cannot be measured.
    """
    if environment.get("KULUU_CAPACITY", "").lower() in ("off", "0", "no"):
        return None, True
    wait = float(environment.get("KULUU_CAPACITY_WAIT", 900)) if wait is None else wait
    started = time.monotonic()
    reported = None
    while True:
        try:
            state = measure()
        except Exception:  # A measurement failure must never block a build.
            return None, True
        reason = build_refusal(state, environment.get("BEADS_ACTOR", ""), niced)
        if reason is None:
            return state, True
        waited = time.monotonic() - started
        held_quiet = build_refusal(state, environment.get("BEADS_ACTOR", ""), niced=True) is not None
        if waited >= (max(wait, QUIET_MAX_S) if held_quiet else wait):
            print(f"host capacity: building with one job after {waited:.0f} s: {reason}", file=stream, flush=True)
            return state, False
        # A periodic line keeps no-output watchdogs from ending a queued build.
        if reported is None or time.monotonic() - reported >= notice:
            print(f"host capacity: build waiting: {reason}; waited {waited:.0f} s", file=stream, flush=True)
            reported = time.monotonic()
        time.sleep(poll)


def parse_ttl(text):
    """Seconds from `90m`, `2h`, `45s`, or a bare number of seconds."""
    match = re.fullmatch(r"\s*(\d+(?:\.\d+)?)\s*([smh]?)\s*", str(text))
    if not match:
        raise ValueError(f"bad TTL {text!r}: use 90m, 2h, or 300s")
    seconds = float(match.group(1)) * {"": 1, "s": 1, "m": 60, "h": 3600}[match.group(2)]
    if seconds <= 0:
        raise ValueError("TTL must be positive")
    return seconds


def reserve_refusal(state, actor, kinds):
    """Why `kinds` cannot be reserved for `actor` now, or None. `reserve` and `watch` both use this predicate.

    The actor's own reservation and live clients do not count against the request.
    """
    wanted = unfilled(sorted(set(kinds)), state["actors"].get(actor, []))
    cpu = sum(COST[kind]["cpu"] for kind in wanted)
    memory = sum(COST[kind]["memory_mb"] for kind in wanted)
    if cpu > cpu_room(state, actor) + 1e-9:
        return cpu_shortfall(state, cpu, actor)
    if state["available_mb"] is not None and \
            state["available_mb"] - reserved_for(state, actor)[1] - memory < state["reserve_mb"]:
        return f"available memory {state['available_mb']} MB cannot hold {memory} MB more above the reserve"
    return None


def reserve(actor, kinds, ttl_s, *, directory=None, stream=sys.stderr):
    """Reserve one slot per kind for `actor` if they fit now. Return 0, or EX_TEMPFAIL when they do not.

    The actor's own reservation and live clients do not count against the request. A repeat call renews the TTL.
    """
    if not ACTOR_NAME.match(actor or ""):
        raise ValueError("reserve needs --actor with letters, digits, dot, dash or underscore")
    directory = directory or registry_directory()
    kinds = sorted(set(kinds))
    with locked(directory):
        state = measure(directory, prune=True)
        reason = reserve_refusal(state, actor, kinds)
        if reason:
            print(f"host capacity: no room to reserve {'+'.join(kinds)} for {actor}: {reason}. "
                  "Dispatch non-client work instead.", file=stream, flush=True)
            return EX_TEMPFAIL
        now = time.time()
        entry = {"actor": actor, "kinds": kinds, "at": now, "expires": now + ttl_s}
        temporary = directory / f"{actor}{RESERVATION_SUFFIX}.{os.getpid()}"
        temporary.write_text(json.dumps(entry))
        temporary.replace(reservation_path(directory, actor))
    print(f"host capacity: reserved {'+'.join(kinds)} for {actor} for {ttl_s / 60:.0f} min", file=stream, flush=True)
    return 0


def quiet(actor, ttl_s, *, end=False, directory=None, stream=sys.stderr):
    """Start, renew, or end `actor`'s quiet hold. While it lasts, other actors' new compilations wait."""
    if not ACTOR_NAME.match(actor or ""):
        raise ValueError("quiet needs --actor with letters, digits, dot, dash or underscore")
    directory = directory or registry_directory()
    with locked(directory):
        path = quiet_path(directory, actor)
        if end:
            path.unlink(missing_ok=True)
        else:
            now = time.time()
            temporary = directory / f"{actor}{QUIET_SUFFIX}.{os.getpid()}"
            temporary.write_text(json.dumps({"actor": actor, "at": now, "expires": now + min(ttl_s, QUIET_MAX_S)}))
            temporary.replace(path)
    print(f"host capacity: {'ended the quiet hold of' if end else 'quiet hold for'} {actor}"
          + ("" if end else f" for {min(ttl_s, QUIET_MAX_S) / 60:.0f} min; running builds continue at low priority"),
          file=stream, flush=True)
    return 0


def release(actor, *, directory=None, stream=sys.stderr):
    """Drop `actor`'s reservation and quiet hold. Its running clients are not touched. Returns True when a reservation existed."""
    if not ACTOR_NAME.match(actor or ""):
        raise ValueError("release needs --actor with letters, digits, dot, dash or underscore")
    directory = directory or registry_directory()
    with locked(directory):
        path = reservation_path(directory, actor)
        existed = path.exists()
        path.unlink(missing_ok=True)
        quiet_path(directory, actor).unlink(missing_ok=True)
    print(f"host capacity: {'released the reservation of' if existed else 'no reservation for'} {actor}",
          file=stream, flush=True)
    return existed


IDLE_RESERVATION_S = 15 * 60  # the limit flow_report.py flags; the goal loop reaps at the same limit


def last_admission(directory, actor, limit=400):
    """Time of the actor's latest admitted launch in the admissions log, or 0. Reads only the log's tail."""
    try:
        lines = (directory / ADMISSIONS).read_text(encoding="utf-8", errors="replace").splitlines()[-limit:]
    except OSError:
        return 0.0
    latest = 0.0
    for line in lines:
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        if entry.get("actor") == actor and isinstance(entry.get("at"), (int, float)):
            latest = max(latest, float(entry["at"]))
    return latest


def reap_idle_reservations(*, directory=None, grace_s=IDLE_RESERVATION_S, now=None, record=None):
    """Release each reservation with no client of its actor for `grace_s`. Return the released actors.

    The idle time counts from the later of the reservation (renewed by `reserve`) and the actor's last
    admitted launch, so a worker between scenario groups keeps its slot. An actor with a running or queued
    build keeps its reservation, and its quiet window is never touched. `record(actor, minutes, kinds)`
    logs each release; the default writes the flow log.
    """
    directory = directory or registry_directory()
    now = time.time() if now is None else now
    released = []
    with locked(directory):
        state = measure(directory, prune=True)
        busy = building_actors(directory)
        for actor, entry in (state.get("reservations") or {}).items():
            if state["actors"].get(actor) or actor in busy:
                continue
            since = max(float(entry.get("at", now)), last_admission(directory, actor))
            if now - since <= grace_s:
                continue
            reservation_path(directory, actor).unlink(missing_ok=True)
            released.append(actor)
            (record or flow_record)(actor, (now - since) / 60, entry["kinds"])
    return released


def flow_record(actor, minutes, kinds):
    """Append the release to the flow log. A failure never blocks the release."""
    try:
        import flow_report
        flow_report.append_event("reservation-reaps.jsonl", actor=actor, idle_min=round(minutes), kinds=kinds,
                                 reason="no client for the reservation's actor")
    except Exception:
        pass


def reservation_text(state):
    now = time.time()
    return "; ".join(f"{actor} holds {'+'.join(entry['unfilled']) or 'nothing unfilled'} "
                     f"(reserved {'+'.join(entry['kinds'])}, {max(0, entry['expires'] - now) / 60:.0f} min left)"
                     for actor, entry in (state.get("reservations") or {}).items())


def summary(state):
    memory = "unknown" if state["available_mb"] is None else f"{state['available_mb'] / 1024:.1f} GiB"
    pending = state.get("pending_load", 0.0)
    recent = f" plus {pending:g} from recent launches" if pending >= 0.05 else ""
    idle = state.get("idle_cores")
    if idle is None:
        cpu = f"no CPU counters, load limit {state['load_limit'] * state['cpus']:g}"
    else:
        windows = ", ".join(f"{name} {cores:g}" for name, cores in (state.get("idle_detail") or {}).items())
        cpu = f"{idle:g} cores idle" + (f" ({windows})" if windows else "")
        if state.get("yielding_cores", 0.0) >= 0.05:
            cpu += f", plus {state['yielding_cores']:g} that niced builds yield"
        cpu += f", reserve {state.get('idle_reserve', 0.0):g}"
    return (f"Host capacity: {state['clients']['kuluu']} Kuluu + {state['clients']['reference']} reference clients"
            + (f" + {state['clients']['headless']} headless" if state['clients'].get('headless') else "") + "; "
            f"load {state['load1']}{recent} on {state['cpus']} CPUs ({cpu}); available memory {memory} "
            f"(reserve {state['reserve_mb'] / 1024:.1f} GiB). Room for {paired_slots(state)} more paired worker(s)."
            + (f" Reserved: {reservation_text(state)}." if state.get("reservations") else "")
            + (f" Quiet: {', '.join(state['quiet'])}; new builds wait." if state.get("quiet") else ""))


# A worker prompt that names one of these launches clients. `queue-ok` in the description accepts a queue.
CLIENT_PROMPT = re.compile(r"run-client\.py|run-reference\.py|--pool pair|paired (?:trial|worker)", re.IGNORECASE)
QUEUE_OK = "queue-ok"


def watch(slots, *, timeout, poll=30.0, stream_changes=False, out=sys.stdout,
          clock=time.monotonic, sleep=time.sleep, probe=None, claim=None, actor="", kinds=None):
    """Wait until `slots` paired slots are free. Return 0 when they are, EX_TEMPFAIL at the timeout.

    With `claim`, a callable that reserves and returns an exit code, take the slot as soon as it is free.
    The idle reading can fall between a separate watch and reserve, so a refused claim keeps waiting.

    With `stream_changes`, print one summary line each time the free slot count changes.
    Without it, print only the final line, so a background run notifies once.

    A free count alone is not enough. With `kinds`, a second reading must also pass `reserve_refusal` for
    `actor`, the predicate `reserve` applies. Without that check, watch exits 0 for a slot reserve then refuses.
    """
    probe = probe or measure
    deadline = clock() + timeout
    last = None
    while True:
        state = probe()
        free = paired_slots(state)
        if stream_changes and free != last:
            print(summary(state), flush=True, file=out)
        last = free
        if free >= slots and kinds:
            state = probe()
            free = paired_slots(state)
            if free >= slots and reserve_refusal(state, actor, kinds):
                free = 0
        if free >= slots and (claim is None or claim() == 0):
            if not stream_changes:
                print(summary(state), flush=True, file=out)
            return 0
        if clock() >= deadline:
            print(f"Timeout: {free} paired slot(s) free after {timeout:g} s, wanted {slots}. " + summary(state),
                  flush=True, file=out)
            return EX_TEMPFAIL
        sleep(max(0.0, min(poll, deadline - clock())))


def hook_decision(tool_input, state):
    """Return (deny, text) for a spawn. Deny a client-launching worker when no paired slot is free."""
    text = summary(state)
    if paired_slots(state) > 0:
        return False, text
    names = str(tool_input.get("prompt") or "") + " " + str(tool_input.get("description") or "")
    holder = next((actor for actor in (state.get("reservations") or {})
                   if re.search(rf"(?<![\w.-]){re.escape(actor)}(?![\w-]|\.\w)", names)), None)
    if holder:
        return False, text + f" The worker names {holder}, which holds a reservation, so its launches are admitted."
    launches = bool(CLIENT_PROMPT.search(str(tool_input.get("prompt") or "")))
    if launches and QUEUE_OK not in str(tool_input.get("description") or ""):
        return True, (text + " This worker launches clients and would queue for up to 15 min, then exit 75. "
                      "Dispatch non-client work now (bead-cycle skill, Subagents), or reserve a slot first "
                      "(host_capacity.py reserve --actor <actor> --pair) and name the actor in the brief. "
                      f"To queue anyway, add {QUEUE_OK} to the description. To be told when a slot frees, run "
                      "host_capacity.py watch --slots 1 in the background.")
    return False, text + (" A worker that launches clients will queue in run-client.py/run-reference.py. "
                          "Prefer non-client work, or run host_capacity.py watch --slots 1 in the background "
                          "to be told when a slot frees (bead-cycle skill, Subagents).")


def hook():
    """Claude Code PreToolUse hook on Agent: add the capacity line, and deny client workers at 0 slots."""
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return
    if event.get("tool_name") not in ("Agent", "Task"):
        return
    deny, text = hook_decision(event.get("tool_input") or {}, measure())
    if deny:
        output = {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": text}
    else:
        output = {"hookEventName": "PreToolUse", "additionalContext": text}
    print(json.dumps({"hookSpecificOutput": output}))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", nargs="?", choices=("status", "check", "hook", "reserve", "release", "reservations", "watch", "quiet", "reap"),
                        default="status")
    parser.add_argument("kind", nargs="?", choices=tuple(COST), default="kuluu")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--actor", help="reserve/release/watch: the worker actor (the worker's BEADS_ACTOR)")
    parser.add_argument("--pair", action="store_true", help="reserve: one Kuluu and one reference client")
    parser.add_argument("--kind", dest="kinds", action="append", choices=tuple(COST),
                        help="reserve: one client kind (repeatable)")
    parser.add_argument("--ttl", help="reserve: lifetime, such as 90m or 2h (default 90m); quiet: default 20m, at most 60m")
    parser.add_argument("--end", action="store_true", help="quiet: end the hold")
    parser.add_argument("--slots", type=int, default=1, help="watch: paired slots to wait for (default 1)")
    parser.add_argument("--timeout", type=float, default=3600.0, help="watch: seconds before exit 75 (default 3600)")
    parser.add_argument("--poll", type=float, default=30.0, help="watch: seconds between samples (default 30)")
    parser.add_argument("--stream", action="store_true", help="watch: print a line each time the slot count changes")
    args = parser.parse_args()
    quiet_ttl, args.ttl = args.ttl or "20m", args.ttl or "90m"
    if args.action == "watch":
        claim = None
        kinds = list(args.kinds or []) + (list(COST) if args.pair else [])
        if args.actor:
            if not kinds:
                parser.error("watch --actor needs --pair or --kind")
            claim = lambda: reserve(args.actor, kinds, parse_ttl(args.ttl), stream=io.StringIO())
        return watch(args.slots, timeout=args.timeout, poll=args.poll, stream_changes=args.stream, claim=claim,
                     actor=args.actor or os.environ.get("BEADS_ACTOR", ""), kinds=kinds or list(COST))
    if args.action == "reap":
        gone = reap_idle_reservations()
        print("released idle reservations: " + (", ".join(gone) if gone else "none"))
        return 0
    if args.action == "quiet":
        if not args.actor:
            parser.error("quiet needs --actor")
        try:
            return quiet(args.actor, parse_ttl(quiet_ttl), end=args.end)
        except ValueError as error:
            parser.error(str(error))
    if args.action in ("reserve", "release"):
        if not args.actor:
            parser.error(f"{args.action} needs --actor")
        kinds = list(args.kinds or []) + (list(COST) if args.pair else [])
        if args.action == "reserve" and not kinds:
            parser.error("reserve needs --pair or --kind")
        try:
            if args.action == "release":
                release(args.actor)
                return 0
            return reserve(args.actor, kinds, parse_ttl(args.ttl))
        except ValueError as error:
            parser.error(str(error))
    if args.action == "hook":
        try:
            hook()
        except Exception:  # A hook failure must never block a spawn.
            pass
        return 0
    state = measure()
    if args.action == "reservations":
        if args.json:
            print(json.dumps(state.get("reservations") or {}))
        else:
            print(reservation_text(state) or "no reservations")
        return 0
    if args.action == "check":
        reason = refusal(state, args.kind, os.environ.get("BEADS_ACTOR", ""))
        print(reason or f"a {args.kind} client fits")
        return EX_TEMPFAIL if reason else 0
    if args.json:
        print(json.dumps({**state, "paired_slots": paired_slots(state)}))
    else:
        print(summary(state))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
