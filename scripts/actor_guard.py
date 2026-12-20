"""Refuse a lease taken under an inherited actor inside a worker worktree.

A worker inherits the coordinator's BEADS_ACTOR. A lease acquired without `--owner` is then recorded
under the coordinator, and the worker cannot release it cleanly. `worker_worktree.py` puts each worker
in `.claude/worktrees/<actor>`, so the directory names the actor that should own the lease.
An inherited actor that differs from that name is almost surely a worker that skipped
`export BEADS_ACTOR=<actor>`. Pass `--owner` to name the owner on purpose, or set
KULUU_ALLOW_INHERITED_ACTOR=1 to work in another actor's worktree.
"""

import os
from pathlib import Path
import sys

OVERRIDE = "KULUU_ALLOW_INHERITED_ACTOR"
# Harness-made worktrees are named for an agent or a workflow run, not for an actor.
UNNAMED = ("agent-", "wf_")


def worktree_actor(cwd):
    """The actor a worker worktree at or above `cwd` is named for, else None."""
    for directory in (Path(cwd), *Path(cwd).parents):
        marker = directory / ".git"
        if marker.is_dir():
            return None
        if marker.is_file():
            named = directory.parent.name == "worktrees" and directory.parent.parent.name == ".claude"
            return directory.name if named and not directory.name.startswith(UNNAMED) else None
    return None


def inherited_owner_problem(owner, environ=None, argv=None, cwd=None):
    """The refusal text when `owner` comes from the environment and differs from the worktree's actor, else None."""
    environ = os.environ if environ is None else environ
    argv = sys.argv if argv is None else argv
    if not owner or owner != environ.get("BEADS_ACTOR") or environ.get(OVERRIDE) == "1":
        return None
    if any(arg == "--owner" or arg.startswith("--owner=") for arg in argv):
        return None
    actor = worktree_actor(cwd or os.getcwd())
    if actor is None or actor == owner:
        return None
    return (f"owner {owner!r} comes from BEADS_ACTOR, yet this worktree belongs to {actor!r}. "
            "A worker would hold the lease under its coordinator. Run again with "
            f"`export BEADS_ACTOR={actor}; ` in front or pass --owner, "
            f"or set {OVERRIDE}=1 to hold it as {owner!r}.")
