#!/usr/bin/env python3
"""Bound the number of concurrent Cargo compilations across sessions and worktrees."""

import contextlib
import os
import sys
import time

import build_storage as storage
import target_hygiene as hygiene

DEFAULT_SLOTS = 2
COMPILING = {"build", "b", "check", "c", "test", "t", "clippy", "bench", "doc", "rustc", "rustdoc"}


def slot_count(environment=os.environ):
    count = int(environment.get("KULUU_BUILD_SLOTS", DEFAULT_SLOTS))
    if count < 0:
        raise ValueError("KULUU_BUILD_SLOTS must be nonnegative")
    return count


def jobs(slots, cpus=None):
    """Divide the processors between the slots so full occupancy matches the machine."""
    return max(1, (cpus or os.cpu_count() or 1) // slots)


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
    if not explicit:
        child["CARGO_BUILD_JOBS"] = str(jobs(slots))
    with build_slot(storage.build_lease_directory(storage.ROOT), slots):
        yield child
