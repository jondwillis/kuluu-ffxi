#!/usr/bin/env python3
"""Remind Claude Code sessions to size each subagent by task difficulty.

Claude Code runs this from a PostToolUse hook on the Agent tool. It never blocks
a spawn and never picks a model. It adds a short reminder when the task
description lacks a bead-cycle difficulty bucket, or when the `model` passed does
not match Claude Code's mapping for that bucket. Agent types whose definition
file pins a model are skipped. The buckets are defined in the bead-cycle skill,
section "Subagents".
"""

import json
import os
import re
import sys
from pathlib import Path

# Claude Code's bucket mapping; other harnesses map the buckets themselves.
MODEL_FOR_BUCKET = {"light": "haiku", "standard": "sonnet", "deep": "opus"}
BUCKET_TAG = re.compile(r"^\s*\[(light|standard|deep)\]", re.IGNORECASE)
PINNED_MODEL = re.compile(r"^model:\s*\S", re.MULTILINE)


def pins_model(agent_type: str) -> bool:
    root = Path(os.environ.get("CLAUDE_PROJECT_DIR", "."))
    for base in (root / ".claude" / "agents", Path.home() / ".claude" / "agents"):
        path = base / f"{agent_type}.md"
        if path.is_file():
            head = path.read_text(errors="ignore").split("---", 2)
            return len(head) > 2 and bool(PINNED_MODEL.search(head[1]))
    return False


def reminder(tool_input: dict) -> str | None:
    agent_type = tool_input.get("subagent_type") or "general-purpose"
    if agent_type == "fork" or pins_model(agent_type):
        return None
    text = f"{tool_input.get('description', '')} {tool_input.get('prompt', '')[:200]}"
    match = BUCKET_TAG.search(tool_input.get("description", "")) or BUCKET_TAG.search(text)
    model = (tool_input.get("model") or "").lower()
    if not match:
        return (
            "Subagent sizing: start the next task description with a difficulty bucket, "
            "[light], [standard] or [deep] (bead-cycle skill, Subagents). "
            "On Claude Code pass model haiku, sonnet or opus to match. Default to [standard]."
        )
    bucket = match.group(1).lower()
    want = MODEL_FOR_BUCKET[bucket]
    if model != want:
        shown = model or "unset"
        return (
            f"Subagent sizing: this spawn is tagged [{bucket}] but passed model {shown}. "
            f"On Claude Code, [{bucket}] maps to {want}. Retag the task or pass the matching model next time."
        )
    return None


def main() -> None:
    try:
        event = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError):
        return
    if event.get("tool_name") not in ("Agent", "Task"):
        return
    text = reminder(event.get("tool_input") or {})
    if text:
        print(
            json.dumps(
                {"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": text}}
            )
        )


if __name__ == "__main__":
    main()
