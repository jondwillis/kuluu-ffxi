#!/usr/bin/env python3
"""Print what an optimized build stamps in the launcher footer as KULUU_BUILD_COMMIT.

`release` for a clean checkout of the tag that matches the workspace version. Otherwise the short
commit, with `-modified` when tracked build inputs have uncommitted changes. Empty without Git.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VARIABLE = "KULUU_BUILD_COMMIT"
# Other sessions edit these in the shared checkout, and no binary contains them.
NOT_BUILD_INPUTS = (":!scripts", ":!.agents", ":!.claude", ":!.beads", ":!.github", ":!docs", ":!*.md")


def git(root, *arguments):
    return subprocess.run(["git", "-C", str(root), *arguments], check=True, capture_output=True, text=True).stdout.strip()


def workspace_version(root):
    section = (root / "Cargo.toml").read_text(encoding="utf-8").split("[workspace.package]", 1)[1]
    return re.search(r'^version = "([^"]+)"', section, re.MULTILINE).group(1)


def build_commit(root=ROOT):
    try:
        commit = git(root, "rev-parse", "--short=9", "HEAD")
        tags = git(root, "tag", "--points-at", "HEAD").split()
        modified = git(root, "status", "--porcelain", "--untracked-files=no", "--", ".", *NOT_BUILD_INPUTS)
    except (OSError, subprocess.CalledProcessError):
        return ""
    if modified:
        return f"{commit}-modified"
    return "release" if f"v{workspace_version(root)}" in tags else commit


def is_optimized(options):
    """Debug builds carry no commit, so a new commit does not recompile the client."""
    named = [value for flag, value in zip(options, options[1:]) if flag == "--profile"]
    named += [option.split("=", 1)[1] for option in options if option.startswith("--profile=")]
    return "--release" in options or "-r" in options or any(name in ("release", "dist") for name in named)


def stamp(environment, options, root=ROOT):
    """Set the variable for an optimized build. A caller's own value wins."""
    if not environment.get(VARIABLE) and is_optimized(options):
        environment[VARIABLE] = build_commit(root)


if __name__ == "__main__":
    sys.stdout.write(build_commit() + "\n")
