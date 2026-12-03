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
"""

import json
import re
import sys

# Match only at a command position, so text in a heredoc or a commit message does not trip the hook.
START = r"(?:^|[;&|(]|\n)\s*(?:\w+=\S*\s+)*"
OWNED = re.compile(
    START + r"(?:python3?\s+)?\S*(?:lease\.py\s+(?:acquire|renew|release|clear)\b"
    r"|synthetic_provider\.py\s+(?:local\s+)?lock\s+(?:acquire|release)\b)"
    r"|" + START + r"bd\s+update\b[^\n;&|]*--claim\b"
)
NAMED = re.compile(r"\bBEADS_ACTOR=\S|--owner[\s=]\S|--actor[\s=]\S")


def problem(command: str) -> str | None:
    if OWNED.search(command) and not NAMED.search(command):
        return ("This worker inherits the coordinator's BEADS_ACTOR, so this lease or claim would belong to the "
                "coordinator. Prefix the command with your own actor, for example "
                "`BEADS_ACTOR=<coordinator>-w7 python3 scripts/lease.py ...` (bead-cycle skill, Identity).")
    return None


def main() -> int:
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    if event.get("tool_name") != "Bash" or not event.get("agent_id"):
        return 0
    reason = problem(str((event.get("tool_input") or {}).get("command") or ""))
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
