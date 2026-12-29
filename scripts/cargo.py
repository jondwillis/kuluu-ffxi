#!/usr/bin/env python3
"""Run Cargo with a build slot, an optional compiler cache, provenance checks, and cache maintenance."""

import contextlib
import os
import subprocess
import sys

from build_cache import (apply_daemon_size, build_statistics, environment as cache_environment, events_mark, low_hit_notice,
                         measurement, target_is_fresh)
import build_storage
import checkout_root
from build_slots import light_slot_count, needs_slot, other_slots_idle, slot_count, target_directory
from build_slots import session as slot_session
from storage_hygiene import ROOT, managed_session
from cargo_provenance import ProvenanceError, source_session


TEST_SCOPES = ("--lib", "--test", "--tests", "--doc", "--bins", "--bin", "--example", "--examples", "--bench",
               "--benches", "--all-targets", "--workspace", "--all")
# Cargo options that take a separate value, so the value is not mistaken for a test filter.
VALUED = {"-p", "--package", "--features", "-F", "--target", "--target-dir", "--profile", "-j", "--jobs", "--exclude",
          "--manifest-path", "--color", "--message-format", "--config", "-Z"}


def lib_hint(options):
    """The hint for a filtered `test -p` run that names no target kind, or None.

    Such a run also builds every integration test binary of the crate before it runs the filter.
    """
    if not ({"test", "t"} & set(options)) or not ({"-p", "--package"} & set(options)):
        return None
    if any(option.split("=", 1)[0] in TEST_SCOPES for option in options):
        return None
    start = min(options.index(name) for name in ("test", "t") if name in options) + 1
    position, filters = start, []
    while position < len(options):
        option = options[position]
        if option in VALUED:
            position += 2
            continue
        if not option.startswith("-"):
            filters.append(option)
        position += 1
    if not filters:
        return None
    return (f"cargo.py: `test {filters[0]}` with no target kind builds every integration test binary of the crate. "
            "Add --lib for unit tests or --test <file> for one integration test.")


def output_pin(options, environment):
    """Hold the target's built outputs for a command that runs them after Cargo drops its profile locks."""
    if not {"test", "t", "bench"} & set(options):
        return contextlib.nullcontext()
    return build_storage.pin_outputs(target_directory(options, environment), ROOT)


def absolute_game_path(environment):
    """Make a relative FFXI_DAT_PATH absolute. Tests run from their crate directory, where a relative path finds nothing."""
    path = environment.get("FFXI_DAT_PATH")
    if path and not os.path.isabs(path):
        environment["FFXI_DAT_PATH"] = os.path.abspath(path)
        print(f"cargo.py: FFXI_DAT_PATH made absolute: {environment['FFXI_DAT_PATH']}", file=sys.stderr)


def baseline_test_game(environment, options, root=ROOT):
    """Point a test run without FFXI_DAT_PATH at the reference baseline game.

    Real-DAT tests assert that game's content. Without the variable they open the host's default
    install, which can be another game (HorizonXI on one host), and fail there.
    """
    if environment.get("FFXI_DAT_PATH") or not any(name in options for name in ("test", "t")):
        return
    game = checkout_root.baseline_resources(root).get("game install")
    path = checkout_root.resolve(game, root) if game else None
    if path and path.is_dir():
        environment["FFXI_DAT_PATH"] = str(path.resolve())
        print(f"cargo.py: FFXI_DAT_PATH set to the reference baseline game {environment['FFXI_DAT_PATH']}",
              file=sys.stderr)


def main():
    if not sys.argv[1:]:
        raise SystemExit("Usage: python3 scripts/cargo.py <cargo arguments>")
    arguments = sys.argv[1:]
    options = arguments[:arguments.index("--")] if "--" in arguments else arguments
    enabled = not any(arg in ("--help", "-h", "--version", "-V") for arg in options)
    guarded = enabled and any(arg in {"build", "b", "check", "c", "test", "t", "run", "r",
                                      "clippy", "bench", "doc", "rustc", "rustdoc"} for arg in options)
    extras = {}
    hint = lib_hint(options) if enabled else None
    if hint:
        print(hint, file=sys.stderr)
    try:
        with managed_session(sys.argv[1:], enabled=enabled), \
                slot_session(options if enabled else [], extras=extras) as environment, \
                output_pin(options if enabled else [], environment):
            environment = cache_environment(environment)
            absolute_game_path(environment)
            if enabled:
                baseline_test_game(environment, options)
            measured = enabled and needs_slot(options)
            fresh = measured and target_is_fresh(target_directory(options, environment))
            if measured and slot_count(environment):
                apply_daemon_size(environment, other_slots_idle(
                    build_storage.build_lease_directory(build_storage.ROOT), slot_count(environment),
                    light_slot_count(environment)))
            mark = events_mark(environment) if measured else 0
            try:
                if guarded:
                    with source_session(sys.argv[1:], ROOT) as guard:
                        if isinstance(guard, dict):
                            extras["guard"] = guard
                        return subprocess.call(["cargo", *sys.argv[1:]], cwd=ROOT, env=environment)
                return subprocess.call(["cargo", *sys.argv[1:]], cwd=ROOT, env=environment)
            finally:
                if measured:
                    extras.update(measurement(build_statistics(environment, ROOT, mark), fresh))
                    notice = low_hit_notice(extras)
                    if notice:
                        print(notice, file=sys.stderr)
    except (OSError, ValueError, subprocess.SubprocessError, ProvenanceError) as error:
        print(f"cargo provenance: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
