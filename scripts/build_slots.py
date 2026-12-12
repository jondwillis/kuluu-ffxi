#!/usr/bin/env python3
"""Bound the number of concurrent Cargo compilations across sessions and worktrees."""

import contextlib
import json
import os
import sys
import time

import build_storage as storage
import storage_hygiene as hygiene

DEFAULT_SLOTS = 2
TIMES = "build-times.jsonl"
COMPILING = {"build", "b", "check", "c", "test", "t", "clippy", "bench", "doc", "rustc", "rustdoc"}


def slot_count(environment=os.environ):
    count = int(environment.get("KULUU_BUILD_SLOTS", DEFAULT_SLOTS))
    if count < 0:
        raise ValueError("KULUU_BUILD_SLOTS must be nonnegative")
    return count


def jobs(slots, cpus=None, reserved=0.0):
    """Divide the processors between the slots so full occupancy matches the machine.

    `reserved` is the CPU share, in cores, that running Kuluu and reference clients use (host_capacity).
    Builds then leave those cores to the clients instead of starving their frame pacing.
    """
    free = (cpus or os.cpu_count() or 1) - reserved
    return max(1, int(free // slots))


def wait_for_load(environment):
    """Wait for load room, then return (cores the running clients use, whether the host admitted the build).

    A host that cannot be measured reserves nothing and admits the build.
    """
    try:
        import host_capacity
        state, admitted = host_capacity.wait_for_build(environment=environment)
    except Exception:  # A capacity failure must never block a build.
        return 0.0, True
    return (state or {}).get("client_cpu", 0.0), admitted


def needs_slot(options):
    return any(argument in COMPILING for argument in options)


@contextlib.contextmanager
def build_slot(directory, slots, *, poll=2.0, notice=60.0, stream=sys.stderr):
    """Hold one of `slots` file locks. The kernel releases it when this process exits."""
    directory.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    reported = None
    with contextlib.ExitStack() as stack:
        while True:
            for index in range(slots):
                try:
                    stack.enter_context(hygiene.exclusive(directory / f"build-slot-{index}.lock", create=True))
                    break
                except hygiene.Busy:
                    continue
            else:
                # A periodic line keeps no-output watchdogs from ending a queued build.
                now = time.monotonic()
                if reported is None or now - reported >= notice:
                    print(f"build slots: all {slots} busy; waited {now - started:.0f} s", file=stream, flush=True)
                    reported = now
                time.sleep(poll)
                continue
            break
        yield


@contextlib.contextmanager
def session(options, environment=os.environ):
    """Wait for a slot and return the environment for the wrapped Cargo process."""
    slots = slot_count(environment)
    if not slots or not needs_slot(options):
        yield dict(environment)
        return
    explicit = "CARGO_BUILD_JOBS" in environment or any(
        argument in ("-j", "--jobs") or argument.startswith(("-j", "--jobs=")) for argument in options)
    child = dict(environment)
    directory = storage.build_lease_directory(storage.ROOT)
    queued = time.time()
    reserved, admitted = wait_for_load(environment)
    if not explicit:
        child["CARGO_BUILD_JOBS"] = str(jobs(slots, reserved=reserved) if admitted else 1)
    # Test binaries start one thread per core unless told otherwise; keep them inside the job share.
    if "RUST_TEST_THREADS" not in environment:
        child["RUST_TEST_THREADS"] = child.get("CARGO_BUILD_JOBS") or str(jobs(slots, reserved=reserved))
    with build_slot(directory, slots):
        started = time.time()
        try:
            yield child
        finally:
            record_times(directory, options, child, started - queued, time.time() - started)


def record_times(directory, options, environment, waited, ran):
    """Append one line per compilation: how long it queued for a slot and how long it held one.

    The log separates slot wait from compile time, so a slow build can be traced to its cause.
    `jobs` is "1" for a build that a busy host did not admit; such a build holds its slot far longer.
    A failed write never fails the build.
    """
    entry = {
        "at": round(time.time()), "actor": environment.get("BEADS_ACTOR", ""),
        "target": environment.get("CARGO_TARGET_DIR", "target"), "command": " ".join(options)[:120],
        "waited_s": round(waited, 1), "ran_s": round(ran, 1), "jobs": environment.get("CARGO_BUILD_JOBS", ""),
    }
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
