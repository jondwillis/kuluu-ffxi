#!/usr/bin/env python3
"""Select the optional kache compiler cache for wrapped Cargo commands."""

import os
from pathlib import Path
import shutil
import sys

# Storage ownership stays with storage_hygiene.py and build leases, so every kache feature
# that deletes or redirects Cargo output is off. Executable caching runs dsymutil on each
# link, which costs minutes for the client binary.
SETTINGS = {
    "KACHE_LOCAL_ONLY": "1",
    "KACHE_CACHE_EXECUTABLES": "false",
    "KACHE_MAX_SIZE": "20GiB",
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
