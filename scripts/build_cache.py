#!/usr/bin/env python3
"""Select the optional kache compiler cache for wrapped Cargo commands."""

import json
import os
from pathlib import Path
import shutil
import sys

# The deduplicated working set of the profile and feature variants in use is about 42 GiB, and
# entries that a target directory still clones cannot be evicted. A 20 GiB limit made kache prune
# the variants that a new worktree needs, so that worktree compiled bevy again. The cache sits
# outside the target budget in docs/storage-hygiene.md, which keeps 60 GiB of the volume free.
MAX_SIZE = "64GiB"

# A fresh worktree that restores less than this share of its cacheable crates gets a warning line.
LOW_HIT_RATE = 0.5
# Small builds, such as one crate check, say nothing about the cache.
MIN_CRATES = 20

# Storage ownership stays with storage_hygiene.py and build leases, so every kache feature
# that deletes or redirects Cargo output is off. Executable caching runs dsymutil on each
# link, which costs minutes for the client binary.
SETTINGS = {
    "KACHE_LOCAL_ONLY": "1",
    "KACHE_CACHE_EXECUTABLES": "false",
    "KACHE_MAX_SIZE": MAX_SIZE,
    "KACHE_AUTO_CLEAN_UNUSED_UNITS_DAYS": "0",
    "KACHE_AUTO_CLEAN_ORPHANED_TARGETS": "0",
    "KACHE_AUTO_CLEAN_IDLE_TARGETS_DAYS": "0",
    "KACHE_AUTO_RECOVER_TARGETS": "false",
    "KACHE_CLEAN_INCREMENTAL": "false",
    "KACHE_SEPARATE_CHECK_TARGETS": "0",
}


def cache_directory(environment, platform=sys.platform):
    home = Path(environment.get("HOME") or Path.home())
    if platform == "darwin":
        return home / "Library/Caches/kuluu-kache"
    return Path(environment.get("XDG_CACHE_HOME") or home / ".cache") / "kuluu-kache"


def environment(base=os.environ, *, executable=None):
    """Return the Cargo environment, with kache in front of rustc when it is installed.

    An existing `RUSTC_WRAPPER` and any preset `KACHE_*` value take precedence.
    `KULUU_BUILD_CACHE=0` disables the cache.
    """
    child = dict(base)
    if child.get("KULUU_BUILD_CACHE", "1") == "0" or child.get("RUSTC_WRAPPER"):
        return child
    executable = executable or shutil.which("kache", path=child.get("PATH"))
    if not executable:
        return child
    child["RUSTC_WRAPPER"] = str(executable)
    child.setdefault("KACHE_CACHE_DIR", str(cache_directory(child)))
    for key, value in SETTINGS.items():
        child.setdefault(key, value)
    return child


def events_path(environment):
    directory = environment.get("KACHE_CACHE_DIR")
    return Path(directory) / "events.jsonl" if directory else None


def events_mark(environment):
    """Return the size of the kache event log, so a later read sees only this build's events."""
    path = events_path(environment)
    try:
        return path.stat().st_size if path else 0
    except OSError:
        return 0


def target_is_fresh(target):
    """Whether Cargo has built nothing in `target`: a new worktree, or a new pooled directory.

    Wrapper bookkeeping files do not count. A profile counts once it holds compiled units.
    """
    try:
        profiles = list(Path(target).iterdir())
    except OSError:
        return True
    for profile in profiles:
        for layer in ("build", "deps", ".fingerprint"):
            try:
                if next((profile / layer).iterdir(), None) is not None:
                    return False
            except OSError:
                continue
    return True


def build_statistics(environment, root, mark):
    """Count the crates that this worktree's build restored from the cache or compiled.

    Returns None when the cache is off or left no event log. Passthroughs are not cacheable and are not counted.
    A log that rotated while the build ran restarts the read at its beginning.
    """
    path = events_path(environment)
    if not path or "RUSTC_WRAPPER" not in environment:
        return None
    hits = misses = 0
    compile_ms = 0
    root = str(Path(root).resolve())
    try:
        if path.stat().st_size < mark:
            mark = 0
        with open(path, "rb") as log:
            log.seek(mark)
            for line in log:
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(event, dict) or event.get("root") != root:
                    continue
                result = str(event.get("result", ""))
                if result.endswith("hit"):
                    hits += 1
                elif result == "miss":
                    misses += 1
                    compile_ms += event.get("compile_time_ms") or 0
    except OSError:
        return None
    return {"hits": hits, "misses": misses, "miss_compile_s": round(compile_ms / 1000, 1)}


def measurement(statistics, fresh):
    """The fields that build-times.jsonl records for the cache; empty when nothing was measured."""
    if not statistics:
        return {}
    total = statistics["hits"] + statistics["misses"]
    return {
        "cache_hits": statistics["hits"], "cache_misses": statistics["misses"],
        "cache_hit_rate": round(statistics["hits"] / total, 3) if total else None,
        "cache_miss_compile_s": statistics["miss_compile_s"], "fresh_target": fresh,
    }


def low_hit_notice(fields):
    """One line for a fresh target that mostly compiled; None when the cache served the build."""
    rate = fields.get("cache_hit_rate")
    total = fields.get("cache_hits", 0) + fields.get("cache_misses", 0)
    if not fields.get("fresh_target") or rate is None or total < MIN_CRATES or rate >= LOW_HIT_RATE:
        return None
    return (f"build cache: fresh worktree restored {fields['cache_hits']} of {total} crates ({rate:.0%}) and "
            f"compiled {fields['cache_misses']} in {fields['cache_miss_compile_s']:.0f} s. "
            "A first build of a profile or feature set compiles once; otherwise run `kache explain` "
            "and `kache stats` with the same KACHE_CACHE_DIR.")
