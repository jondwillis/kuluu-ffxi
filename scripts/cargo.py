#!/usr/bin/env python3
"""Run Cargo with a build slot, an optional compiler cache, provenance checks, and cache maintenance."""

import subprocess
import sys

from build_cache import environment as cache_environment
from build_slots import session as slot_session
from storage_hygiene import ROOT, managed_session
from cargo_provenance import ProvenanceError, source_session


def main():
    if not sys.argv[1:]:
        raise SystemExit("Usage: python3 scripts/cargo.py <cargo arguments>")
    arguments = sys.argv[1:]
    options = arguments[:arguments.index("--")] if "--" in arguments else arguments
    enabled = not any(arg in ("--help", "-h", "--version", "-V") for arg in options)
    guarded = enabled and any(arg in {"build", "b", "check", "c", "test", "t", "run", "r",
                                      "clippy", "bench", "doc", "rustc", "rustdoc"} for arg in options)
    try:
        with managed_session(sys.argv[1:], enabled=enabled), slot_session(options if enabled else []) as environment:
            environment = cache_environment(environment)
            if guarded:
                with source_session(sys.argv[1:], ROOT):
                    return subprocess.call(["cargo", *sys.argv[1:]], cwd=ROOT, env=environment)
            return subprocess.call(["cargo", *sys.argv[1:]], cwd=ROOT, env=environment)
    except (OSError, ValueError, subprocess.SubprocessError, ProvenanceError) as error:
        print(f"cargo provenance: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
