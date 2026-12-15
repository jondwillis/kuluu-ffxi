#!/usr/bin/env python3
"""Keep Claude Code subagents from leasing or claiming under the coordinator's actor.

Claude Code runs this from a PreToolUse hook on Bash. A subagent inherits the
coordinator's BEADS_ACTOR, and shell variables do not persist between Bash calls.
So a worker lease or claim without a per-command actor is recorded under the
coordinator, and the worker cannot release it cleanly.

The hook acts only on calls that carry an `agent_id`, which marks a subagent.
It denies lease acquisition, renewal, release, lock holds, and Bead claims that
name no actor in the same command. Without one, `release --all` would release
every lease of the coordinator.
The bead-cycle skill, section "Identity", gives the rule.

The hook also records which actor each subagent uses, in `build/flow/worker-actors.json` of the
main checkout. `worker_stop_reap.py` reads that map when the subagent stops. Entries older than
two days are dropped.

The hook also links the `.beads` directory of the subagent's worktree to the main checkout.

A worker's shell returns to the main checkout after each call. So for a kuluu-worker subagent with a worker actor,
the hook denies a state-changing Git command that would run in the main checkout, and a Write or Edit of a
main-checkout file that Git does not ignore. Read-only Git, the main session, and other subagents pass.
"""

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

# Match only at a command position, so text in a heredoc or a commit message does not trip the hook.
START = r"(?:^|[;&|(]|\n|\b(?:then|do|else)\s)\s*(?:\w+=\S*\s+)*"
OWNED = re.compile(
    START + r"(?:python3?\s+)?\S*(?:lease\.py\s+(?:acquire|renew|release|clear)\b"
    r"|synthetic_provider\.py\s+(?:local\s+)?lock\s+(?:acquire|release)\b)"
    r"|" + START + r"bd\s+update\b[^\n;&|]*--claim\b"
)
NAMED = re.compile(r"\bBEADS_ACTOR=\S|--owner[\s=]\S|--actor[\s=]\S")
ACTOR = re.compile(r"(?:\bBEADS_ACTOR=|--owner[ =]|--actor[ =])[\"']?([A-Za-z][\w.-]*)")
# A `cd` or a Git command at a command position. A changing subcommand may follow global options.
STEP = re.compile(START + r"(?:cd\s+(?P<cd>[^\s;&|)]+)|git\s+(?P<options>(?:-[cC]\s+\S+\s+|--?[\w-]+(?:=\S+)?\s+)*)"
                  r"(?P<sub>commit|merge|rebase|reset|checkout|switch|cherry-pick|revert|pull|am|apply|add|rm|mv|restore|clean|stash)(?![\w-])"
                  r"(?P<rest>[^\n;&|]*))")
GIT_DIR = re.compile(r"-C\s+(\S+)")
# `-n` is a dry run only for these subcommands; for `commit` it skips the hooks.
DRY_RUN = re.compile(r"\s(?:-n|--dry-run)(?=\s|$)")
DRY_RUN_SUBCOMMANDS = ("clean", "add", "rm", "mv")
EDIT_TOOLS = ("Write", "Edit", "MultiEdit", "NotebookEdit")
WORKER_AGENT = "kuluu-worker"
MAP_NAME = "worker-actors.json"
MAP_MAX_AGE = 2 * 86400


def main_checkout() -> Path:
    """Return the main worktree, where build/ lives."""
    root = Path(__file__).resolve().parents[2]
    result = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                            capture_output=True, text=True, cwd=root)
    common = Path(result.stdout.strip() or root / ".git")
    return common.parent if common.name == ".git" else root


def map_path() -> Path:
    return Path(os.environ.get("KULUU_FLOW_DIR") or main_checkout() / "build" / "flow") / MAP_NAME


def actor_in(command: str) -> str | None:
    """Return the first actor that the command names, or None."""
    match = ACTOR.search(command)
    return match.group(1) if match else None


def load_map(path: Path, now: float) -> dict:
    """Read the map, without entries older than two days."""
    try:
        data = json.loads(path.read_text())
    except (OSError, ValueError):
        return {}
    if not isinstance(data, dict):
        return {}
    return {key: item for key, item in data.items()
            if isinstance(item, dict) and now - float(item.get("at", 0) or 0) < MAP_MAX_AGE}


def record(agent_id: str, actor: str, path: Path | None = None, now: float | None = None) -> None:
    """Store agent_id -> actor. The newest actor of an agent wins."""
    now = time.time() if now is None else now
    path = path or map_path()
    entries = load_map(path, now)
    if entries.get(agent_id, {}).get("actor") == actor:
        entries[agent_id]["at"] = now
    else:
        entries[agent_id] = {"actor": actor, "at": now}
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(f".{os.getpid()}.tmp")
    temporary.write_text(json.dumps(entries))
    os.replace(temporary, path)


def problem(command: str, known: str | None = None) -> str | None:
    """Return the denial text for an owned command without an actor. `known` is the actor this worker used before."""
    if OWNED.search(command) and not NAMED.search(command):
        actor = known or "<coordinator>-w7"
        return ("This worker inherits the coordinator's BEADS_ACTOR, so this lease or claim would belong to the "
                f"coordinator. Run the same command again with `export BEADS_ACTOR={actor}; ` in front "
                "(bead-cycle skill, Identity).")
    return None


def known_actor(agent_id: str) -> str | None:
    """The actor this subagent named in an earlier command, or None."""
    try:
        return load_map(map_path(), time.time()).get(agent_id, {}).get("actor")
    except (OSError, ValueError):
        return None


def worktree_root(cwd: str) -> Path | None:
    """The linked worktree that holds `cwd`, or None in the main checkout or outside Git.

    A linked worktree has a `.git` file; the main checkout has a `.git` directory.
    """
    for directory in (Path(cwd), *Path(cwd).parents):
        marker = directory / ".git"
        if marker.is_file():
            return directory
        if marker.is_dir():
            return None
    return None


def is_worker(actor: str | None) -> bool:
    if not actor:
        return False
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
    import claim_reap
    return claim_reap.is_worker(actor)


def place(directory: str, base: Path) -> Path | None:
    """The absolute path a `cd` or `-C` argument names, or None when the shell would expand it."""
    directory = directory.strip("'\"")
    if not directory or any(mark in directory for mark in "$`*"):
        return None
    return (base / Path(directory).expanduser()).resolve()


def in_main_checkout(path: Path, main: Path) -> bool:
    """True when `path` is the main checkout or below it, outside any linked worktree."""
    return (path == main or main in path.parents) and worktree_root(str(path)) is None


def main_checkout_git(command: str, cwd: str, main: Path) -> str | None:
    """The first state-changing Git subcommand that would run in the main checkout, or None."""
    here: Path | None = Path(cwd).resolve()
    for step in STEP.finditer(command):
        if step.group("cd"):
            here = place(step.group("cd"), here) if here else None
            continue
        if step.group("sub") == "stash" and re.match(r"\s+(?:list|show)\b", step.group("rest")):
            continue
        if step.group("sub") in DRY_RUN_SUBCOMMANDS and DRY_RUN.search(step.group("rest")):
            continue
        target = GIT_DIR.search(step.group("options") or "")
        where = place(target.group(1), here) if target and here else here
        if where is not None and in_main_checkout(where, main):
            return step.group("sub")
    return None


def main_checkout_edit(file_path: str, main: Path) -> bool:
    """True for a main-checkout file that Git does not ignore."""
    path = Path(file_path).resolve()
    if not file_path or not in_main_checkout(path.parent, main):
        return False
    ignored = subprocess.run(["git", "-C", str(main), "check-ignore", "-q", str(path)], capture_output=True, timeout=3)
    return ignored.returncode != 0


def guard(event: dict, actor: str | None) -> str | None:
    """Return the denial text for a worker change to the main checkout, or None."""
    # Any subagent can name a worker actor in passing, so a known agent type must also be the worker's.
    if event.get("agent_type", WORKER_AGENT) != WORKER_AGENT or not is_worker(actor):
        return None
    main = main_checkout().resolve()
    tool_input = event.get("tool_input") or {}
    if event.get("tool_name") in EDIT_TOOLS:
        file_path = str(tool_input.get("file_path") or tool_input.get("notebook_path") or "")
        if main_checkout_edit(file_path, main):
            return (f"{file_path} is in the main checkout. Edit the copy in your worktree; "
                    f"`python3 scripts/worker_worktree.py --actor {actor}` prints its path.")
        return None
    sub = main_checkout_git(str(tool_input.get("command") or ""), str(event.get("cwd") or main), main)
    if sub:
        return (f"`git {sub}` would run in the main checkout. Start the command with `cd <worktree> && `; "
                f"`python3 scripts/worker_worktree.py --actor {actor}` prints the path.")
    return None


def link_worktree(cwd: str) -> bool:
    """Point the worker's worktree `.beads` at the main one, so `bd` finds the server. True when it wrote the link.

    Claude Code creates agent worktrees without the `post-checkout` Git hook, so the first shell command links them.
    """
    root = worktree_root(cwd) if cwd else None
    if root is None or (root / ".beads" / "redirect").exists():
        return False
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
    import checkout_root
    return checkout_root.link_beads(root)


def main() -> int:
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    if event.get("tool_name") not in ("Bash", *EDIT_TOOLS) or not event.get("agent_id"):
        return 0
    if event.get("tool_name") != "Bash":
        return deny(guarded(event, known_actor(str(event["agent_id"]))))
    try:
        link_worktree(str(event.get("cwd") or ""))
    except Exception:  # A link failure must never block or deny the command.
        pass
    command = str((event.get("tool_input") or {}).get("command") or "")
    actor = actor_in(command)
    if actor:
        try:
            record(str(event["agent_id"]), actor)
        except OSError:
            pass
    known = known_actor(str(event["agent_id"])) if not actor else None
    return deny(problem(command, known) or guarded(event, actor or known))


def guarded(event: dict, actor: str | None) -> str | None:
    """`guard`, allowing on any internal error."""
    try:
        return guard(event, actor)
    except Exception:  # The guard must never block a command by its own failure.
        return None


def deny(reason: str | None) -> int:
    if reason:
        print(json.dumps({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:  # A hook failure must never block a command.
        raise SystemExit(0)
