"""Refuse a lease taken under an inherited actor inside a worker worktree.

A worker inherits the coordinator's BEADS_ACTOR. A lease acquired without `--owner` is then recorded
under the coordinator, and the worker cannot release it cleanly. A worker actor ends in `-w<N>`.
So a linked worktree whose inherited actor lacks that suffix is almost surely a worker that skipped
`export BEADS_ACTOR=<actor>-w<N>`. Pass `--owner` to name the owner on purpose, or set
KULUU_ALLOW_INHERITED_ACTOR=1 when a coordinator works in a linked worktree.
"""

import os
from pathlib import Path
import re
import sys

WORKER = re.compile(r"-w\d+\Z")
OVERRIDE = "KULUU_ALLOW_INHERITED_ACTOR"


def in_linked_worktree(cwd):
    """True when `cwd` is inside a linked worktree, which has a `.git` file; the main checkout has a directory."""
    for directory in (Path(cwd), *Path(cwd).parents):
        marker = directory / ".git"
        if marker.is_file():
            return True
        if marker.is_dir():
            return False
    return False


def inherited_owner_problem(owner, environ=None, argv=None, cwd=None):
    """The refusal text when `owner` is a non-worker actor taken from the environment in a worktree, else None."""
    environ = os.environ if environ is None else environ
    argv = sys.argv if argv is None else argv
    if not owner or owner != environ.get("BEADS_ACTOR") or environ.get(OVERRIDE) == "1":
        return None
    if any(arg == "--owner" or arg.startswith("--owner=") for arg in argv):
        return None
    if WORKER.search(owner) or not in_linked_worktree(cwd or os.getcwd()):
        return None
    return (f"owner {owner!r} comes from BEADS_ACTOR and does not end in -w<N>, yet this is a linked worktree. "
            "A worker would hold the lease under its coordinator. Run again with "
            "`export BEADS_ACTOR=<actor>-w<N>; ` in front or pass --owner, "
            f"or set {OVERRIDE}=1 if you are the coordinator.")
