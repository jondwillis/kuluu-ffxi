#!/usr/bin/env python3
"""Hold Claude Code subagent spawns to the bead-cycle difficulty buckets.

Claude Code runs this from a PreToolUse hook on the Agent tool. The bead-cycle
skill, section "Worker capability", defines the buckets and their effort rules.
`scripts/harness_buckets.py` holds the bucket table and Claude Code's model
selector for each one; `references/environment.md` section "Harnesses" points at it.

A spawn of `general-purpose` or of a project agent must start its description
with a bucket tag and pass the bucket's `model` and one of its `effort` levels.
Otherwise the hook denies the spawn and states the values to use. The hook never edits the input:
in auto mode a changed Agent call is denied or skips the safety review.
Built-in specialist agents and forks are not checked.
"""

import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(os.environ.get("CLAUDE_PROJECT_DIR") or Path(__file__).resolve().parents[2])
if str(ROOT / "scripts") not in sys.path:
    sys.path.insert(0, str(ROOT / "scripts"))
import harness_buckets  # noqa: E402

BUCKETS = {
    name: (harness_buckets.HARNESS_MODELS["claude"][name],
           rule["default_effort"], tuple(rule["other_efforts"]))
    for name, rule in harness_buckets.BUCKETS.items()
}
MAPPING = ", ".join(f"[{name}] {model} {effort}" for name, (model, effort, _) in BUCKETS.items())
BUCKET_TAG = re.compile(r"^\s*\[(" + "|".join(BUCKETS) + r")\]", re.IGNORECASE)


def is_checked(agent_type: str) -> bool:
    if agent_type == "general-purpose":
        return True
    return (ROOT / ".claude" / "agents" / f"{agent_type}.md").is_file()


def problem(tool_input: dict) -> str | None:
    agent_type = tool_input.get("subagent_type") or "general-purpose"
    if agent_type == "kuluu-worker" and tool_input.get("isolation") == "worktree":
        # Claude Code's isolation check refuses many ordinary worker commands, such as heredocs and `cd` prefixes.
        return (
            "Spawn kuluu-worker without `isolation`. The worker runs "
            "`python3 scripts/worker_worktree.py --actor <actor>` and works in the path it prints."
        )
    if not is_checked(agent_type):
        return None
    match = BUCKET_TAG.search(tool_input.get("description", ""))
    if not match:
        return (
            "Start the Agent description with a difficulty bucket and pass its `model` and "
            f"`effort` parameters in the same call: {MAPPING} (bead-cycle skill, Worker "
            "capability). The hook refuses a spawn that leaves either parameter unset. "
            'Default: description "[standard] ...", model "sonnet", effort "medium".'
        )
    bucket = match.group(1).lower()
    model, effort, others = BUCKETS[bucket]
    passed_model = (tool_input.get("model") or "").lower()
    passed_effort = (tool_input.get("effort") or "").lower()
    if passed_model != model or passed_effort not in (effort, *others):
        allowed = f"effort {effort}" + (f" (or {', '.join(others)} as a stated exception)" if others else "")
        return (
            f"[{bucket}] spawns use model {model} and {allowed}; this one passed "
            f"model {passed_model or 'unset'} and effort {passed_effort or 'unset'}. "
            "Spawn again with both parameters set to the matching values, or retag the task."
        )
    return None


def main() -> None:
    try:
        event = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError):
        return
    if event.get("tool_name") not in ("Agent", "Task"):
        return
    reason = problem(event.get("tool_input") or {})
    if reason:
        output = {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": "Subagent sizing: " + reason,
        }
        print(json.dumps({"hookSpecificOutput": output}))


if __name__ == "__main__":
    main()
