#!/usr/bin/env python3
"""Bound the number of concurrent Cargo compilations across sessions and worktrees."""

import contextlib
import json
import os
import sys
import threading
import time
from pathlib import Path

import build_storage as storage
import storage_hygiene as hygiene

DEFAULT_SLOTS = 2
# Cargo and rustc inherit this priority. Clients at normal priority preempt them, so builds need not wait for idle cores.
DEFAULT_NICE = 10
TIMES = "build-times.jsonl"
COMPILING = {"build", "b", "check", "c", "test", "t", "clippy", "bench", "doc", "rustc", "rustdoc"}
# These commands write no binaries and usually end in under a minute. They take a light slot, so
# they do not queue behind full builds.
LIGHT = {"check", "c", "clippy"}
DEFAULT_LIGHT_SLOTS = 2
# Well inside the 30-minute worker lease TTL.
LEASE_RENEW_PERIOD = 300.0
BUILD_LANE = "build-slot"
LIGHT_LANE = "check-slot"


def slot_count(environment=os.environ, platform=None):
    """The number of build slots; 0 means no limit.

    Slots hold `flock` locks and lower the process priority. Windows Python has neither, so a host
    that is not POSIX gets 0 and builds without a slot, as `KULUU_BUILD_SLOTS=0` does.
    """
    count = int(environment.get("KULUU_BUILD_SLOTS", DEFAULT_SLOTS))
    if count < 0:
        raise ValueError("KULUU_BUILD_SLOTS must be nonnegative")
    return count if (platform or os.name) == "posix" else 0


def light_slot_count(environment=os.environ):
    """The number of light slots. With 0, check and Clippy queue with the builds."""
    count = int(environment.get("KULUU_CHECK_SLOTS", DEFAULT_LIGHT_SLOTS))
    if count < 0:
        raise ValueError("KULUU_CHECK_SLOTS must be nonnegative")
    return count


def is_light(options):
    """Whether the first compiling subcommand is check or Clippy."""
    return next((argument in LIGHT for argument in options if argument in COMPILING), False)


def light_jobs(cpus=None):
    """A light build takes half the processors, and at least two. It is short, so it should not crawl."""
    return max(2, (cpus or os.cpu_count() or 1) // 2)


def nice_level(environment=os.environ):
    level = int(environment.get("KULUU_BUILD_NICE", DEFAULT_NICE))
    if not 0 <= level <= 20:
        raise ValueError("KULUU_BUILD_NICE must be from 0 through 20")
    return level


def lower_priority(level):
    """Lower this process's priority to `level` so the Cargo child inherits it. Return the level in effect."""
    try:
        current = os.getpriority(os.PRIO_PROCESS, 0)
        if current < level:
            os.setpriority(os.PRIO_PROCESS, 0, level)
        return max(current, level)
    except OSError:
        return 0


def jobs(slots, cpus=None, reserved=0.0):
    """Divide the processors between the slots so full occupancy matches the machine.

    `reserved` is the CPU share, in cores, that running Kuluu and reference clients use (host_capacity).
    Builds then leave those cores to the clients instead of starving their frame pacing.
    """
    free = (cpus or os.cpu_count() or 1) - reserved
    return max(1, int(free // slots))


def wait_for_load(environment, niced=True):
    """Wait until the build may start, then return (cores the running clients use, whether the host admitted the build).

    A host that cannot be measured reserves nothing and admits the build.
    """
    try:
        import host_capacity
        state, admitted = host_capacity.wait_for_build(environment=environment, niced=niced)
    except Exception:  # A capacity failure must never block a build.
        return 0.0, True
    return (state or {}).get("client_cpu", 0.0), admitted


def needs_slot(options):
    return any(argument in COMPILING for argument in options)


@contextlib.contextmanager
def build_slot(directory, slots, *, poll=2.0, notice=None, stream=sys.stderr, lane=BUILD_LANE):
    """Hold one of the `slots` file locks of `lane`. The kernel releases it when this process exits.

    Waiters take slots in arrival order: only the longest waiter of `lane` tries the locks.
    A queued build repeats its line every `notice` seconds (default 60, or KULUU_BUILD_SLOT_NOTICE).
    """
    if notice is None:
        notice = float(os.environ.get("KULUU_BUILD_SLOT_NOTICE") or 0) or 60.0
    directory.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    reported = None
    queue = directory / f"{lane}-queue"
    ticket = f"{time.time_ns():020d}-{os.getpid()}-{threading.get_ident()}"
    with contextlib.ExitStack() as stack:
        with hygiene.marker(queue, ticket, str(time.time())):
            while True:
                waiting = hygiene.live_markers(queue)
                ahead = [since for name, since in waiting if name < ticket]
                if not ahead and take_free_slot(stack, directory, slots, lane):
                    break
                # A periodic line keeps no-output watchdogs from ending a queued build.
                now = time.monotonic()
                if reported is None or (now - reported >= notice):
                    name = "build slots" if lane == BUILD_LANE else "check slots"
                    forecast = queue_forecast(directory, lane) if reported is None else ""
                    state = queue_position(ahead) if ahead else f"all {slots} busy"
                    print(f"{name}: {state}; waited {now - started:.0f} s{forecast}", file=stream, flush=True)
                    reported = now
                time.sleep(poll)
        yield


def take_free_slot(stack, directory, slots, lane):
    """Lock one free slot of `lane` into `stack`. Return False when every slot is busy."""
    for index in range(slots):
        try:
            stack.enter_context(hygiene.exclusive(directory / f"{lane}-{index}.lock", create=True))
            return True
        except hygiene.Busy:
            continue
    return False


def queue_position(ahead):
    """Text for a waiter behind `ahead`, the arrival times of the earlier waiters, longest waiter first."""
    try:
        longest = f", the longest waiting {max(0.0, time.time() - float(ahead[0])):.0f} s"
    except ValueError:
        longest = ""
    return f"{len(ahead)} queued ahead{longest}"


def queue_forecast(directory, lane, sample=40):
    """Text for the first queue line: the median slot wait of the last `sample` queued compilations of `lane`.

    Empty when the log holds no queued compilation. The caller can then plan other work for about that long.
    """
    try:
        lines = (directory / TIMES).read_text(encoding="utf-8").splitlines()[-400:]
    except OSError:
        return ""
    waits = []
    for line in reversed(lines):
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        if (entry.get("lane") == "light") != (lane == LIGHT_LANE) or entry.get("slot_wait_s", 0) < 5:
            continue
        waits.append(entry["slot_wait_s"])
        if len(waits) == sample:
            break
    if not waits:
        return ""
    waits.sort()
    return (f"; recent queued builds waited a median {waits[len(waits) // 2]:.0f} s and at most {waits[-1]:.0f} s."
            " Do work that needs no build while this one waits")


@contextlib.contextmanager
def other_slots_idle(directory, slots, light=0):
    """Yield whether this process holds the only busy slot of both lanes.

    Free slots stay locked until the block ends. `light` is the number of light slots.
    """
    with contextlib.ExitStack() as stack:
        busy = 0
        for lane, count in ((BUILD_LANE, slots), (LIGHT_LANE, light)):
            for index in range(count):
                try:
                    stack.enter_context(hygiene.exclusive(directory / f"{lane}-{index}.lock", create=True))
                except (hygiene.Busy, OSError, ValueError):
                    busy += 1
        yield busy <= 1


@contextlib.contextmanager
def session(options, environment=os.environ, extras=None):
    """Wait for a slot and return the environment for the wrapped Cargo process.

    The caller may fill `extras` while the build runs. Its fields join the build-times.jsonl line.
    """
    slots = slot_count(environment)
    if not slots or not needs_slot(options):
        yield dict(environment)
        return
    explicit = "CARGO_BUILD_JOBS" in environment or any(
        argument in ("-j", "--jobs") or argument.startswith(("-j", "--jobs=")) for argument in options)
    child = dict(environment)
    directory = storage.build_lease_directory(storage.ROOT)
    nice = lower_priority(nice_level(environment))
    light = light_slot_count(environment) if is_light(options) else 0
    with mark_building(environment):
        with _session(options, environment, slots, child, explicit, directory, nice, extras, light) as built:
            yield built


@contextlib.contextmanager
def mark_building(environment):
    """Record the actor's build, queued or running, so the idle reservation reaper keeps its reservation."""
    try:
        import host_capacity
        marker = host_capacity.building(environment.get("BEADS_ACTOR", ""))
    except Exception:  # A capacity failure must never block a build.
        marker = contextlib.nullcontext()
    stop = threading.Event()
    try:
        threading.Thread(target=_renew_leases, args=(environment.get("BEADS_ACTOR", ""), stop),
                         daemon=True).start()
    except Exception:  # Renewal is best effort.
        pass
    try:
        with marker:
            yield
    finally:
        stop.set()


def _renew_leases(actor, stop):
    """Renew the actor's leases every `LEASE_RENEW_PERIOD` seconds until `stop`, so a long build keeps them."""
    if not actor:
        return
    while not stop.wait(LEASE_RENEW_PERIOD):
        try:
            import lease
            lease.renew_owned(actor)
        except BaseException:  # A lease failure must never affect the build.
            pass


@contextlib.contextmanager
def _session(options, environment, slots, child, explicit, directory, nice, extras=None, light=0):
    """`light` above 0 puts the command in the light lane with that many slots."""
    queued = time.time()
    reserved, admitted = wait_for_load(environment, niced=nice > 0)
    loaded = time.time()
    # A niced build yields to clients, so it may use every core.
    reserved = 0.0 if nice > 0 else reserved
    share = light_jobs() if light else jobs(slots, reserved=reserved)
    if not explicit:
        child["CARGO_BUILD_JOBS"] = str(share if admitted else 1)
    # Test binaries start one thread per core unless told otherwise; keep them inside the job share.
    if "RUST_TEST_THREADS" not in environment:
        child["RUST_TEST_THREADS"] = child.get("CARGO_BUILD_JOBS") or str(share)
    with build_slot(directory, light or slots, lane=LIGHT_LANE if light else BUILD_LANE):
        started = time.time()
        try:
            yield child
        finally:
            record_times(directory, options, child, started - queued, time.time() - started,
                         load_wait=loaded - queued, nice=nice,
                         extras={**({"lane": "light"} if light else {}), **(extras or {})})


def target_directory(options, environment):
    """The target directory Cargo will use: `--target-dir`, then CARGO_TARGET_DIR, then the worktree's `target`."""
    for index, argument in enumerate(options):
        if argument == "--target-dir" and index + 1 < len(options):
            return str(Path(options[index + 1]).absolute())
        if argument.startswith("--target-dir="):
            return str(Path(argument.split("=", 1)[1]).absolute())
    return str(Path(environment.get("CARGO_TARGET_DIR") or storage.ROOT / "target").absolute())


def host_memory():
    """Memory readings at the end of a compilation. A failed reading leaves the fields out."""
    try:
        import host_capacity
        return {"available_mb": host_capacity.available_memory_mb(), "swap_mb": host_capacity.swap_used_mb()}
    except Exception:  # noqa: BLE001 - a reading must never fail the build
        return {}


def record_times(directory, options, environment, waited, ran, *, load_wait=0.0, nice=0, extras=None):
    """Append one line per compilation: how long it waited and how long it held a slot.

    `waited_s` is the whole wait. `load_wait_s` is its part before the host admitted the build, and `slot_wait_s`
    the part spent queued for a slot. `jobs` is "1" for a build that a quiet hold did not admit in time.
    `worktree` and `target` show whether a build reused a warm target. A failed write never fails the build.
    `lane` is "light" for a check or Clippy run that took a light slot.
    `available_mb` and `swap_mb` are the host's readings when the compilation ended.
    `extras` adds fields. The compiler cache adds `cache_hits`, `cache_misses`, `cache_hit_rate` (null with no
    cacheable crate), `cache_miss_compile_s`, and `fresh_target` (the target directory was empty at the start).
    The source guard adds `guard`: why it invalidated fingerprints (`cargo_provenance.invalidation_cause`).
    """
    entry = {
        "at": round(time.time()), "actor": environment.get("BEADS_ACTOR", ""),
        "worktree": str(storage.ROOT), "target": target_directory(options, environment),
        "command": " ".join(options)[:120],
        "waited_s": round(waited, 1), "load_wait_s": round(load_wait, 1), "slot_wait_s": round(waited - load_wait, 1),
        "ran_s": round(ran, 1), "jobs": environment.get("CARGO_BUILD_JOBS", ""), "nice": nice,
    }
    entry.update(host_memory())
    entry.update(extras or {})
    try:
        with open(directory / TIMES, "a", encoding="utf-8") as log:
            log.write(json.dumps(entry) + "\n")
    except OSError:
        pass


def report(directory, stream=sys.stdout):
    """Print total slot wait and compile time per actor from the log."""
    totals = {}
    try:
        lines = (directory / TIMES).read_text(encoding="utf-8").splitlines()
    except OSError:
        lines = []
    for line in lines:
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        total = totals.setdefault(entry.get("actor") or "(no actor)", [0, 0.0, 0.0])
        total[0] += 1
        total[1] += entry.get("waited_s", 0)
        total[2] += entry.get("ran_s", 0)
    print(f"{'actor':28} builds  waited s     ran s", file=stream)
    for actor, (count, waited, ran) in sorted(totals.items(), key=lambda item: -item[1][1]):
        print(f"{actor:28} {count:6} {waited:9.0f} {ran:9.0f}", file=stream)


if __name__ == "__main__":
    report(storage.build_lease_directory(storage.ROOT))
