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
"""

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

# Match only at a command position, so text in a heredoc or a commit message does not trip the hook.
START = r"(?:^|[;&|(]|\n)\s*(?:\w+=\S*\s+)*"
OWNED = re.compile(
    START + r"(?:python3?\s+)?\S*(?:lease\.py\s+(?:acquire|renew|release|clear)\b"
    r"|synthetic_provider\.py\s+(?:local\s+)?lock\s+(?:acquire|release)\b)"
    r"|" + START + r"bd\s+update\b[^\n;&|]*--claim\b"
)
NAMED = re.compile(r"\bBEADS_ACTOR=\S|--owner[\s=]\S|--actor[\s=]\S")
ACTOR = re.compile(r"(?:\bBEADS_ACTOR=|--owner[ =]|--actor[ =])[\"']?([A-Za-z][\w.-]*)")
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
    if event.get("tool_name") != "Bash" or not event.get("agent_id"):
        return 0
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
    reason = problem(command, known_actor(str(event["agent_id"])) if not actor else None)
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
