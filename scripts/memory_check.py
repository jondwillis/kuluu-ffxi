#!/usr/bin/env python3
"""Keep Beads memories small and general.

`bd prime` loads every memory into each session start, so per-run logs and
duplicated how-tos cost every later session context. Hosts also truncate large
hook output, which hides the memories that matter. This check flags memories
that look like per-run logs and a set that exceeds its budget.

    python3 scripts/memory_check.py            # report; exit 1 on a finding
    python3 scripts/memory_check.py --startup  # one line, only on a finding
    python3 scripts/memory_check.py hook       # Claude Code PreToolUse on Bash

`.beads/PRIME.md` says what belongs in a memory and where logs go instead.
"""

import argparse
import json
import re
import shlex
import subprocess
import sys

MAX_COUNT = 30
MAX_CHARS = 8000

# A worker or run identifier, or a date leading the key, marks a per-run record.
RUN_ID = re.compile(r"\b(?:implement|survey)-[0-9a-f]{4}\b|-w\d+\b|^20\d\d-\d\d-\d\d")
FIXTURE_WORDS = re.compile(r"\bfixture\b|\brestor|\brevert|\bstaged\b|before\.sql", re.I)
CHARACTER = re.compile(r"\bchar(?:id|s)? ?\d+|\bchars? \d+/\d+", re.I)
REMEMBER = re.compile(r"(?:^|[;&|(]|\n)\s*(?:\w+=\S*\s+)*bd\s+remember\b")


def log_like(key: str, text: str) -> bool:
    """Return whether a memory reads as a per-run record instead of a lesson."""
    if RUN_ID.search(key) or RUN_ID.search(text):
        return True
    return bool(FIXTURE_WORDS.search(text) and CHARACTER.search(text))


def memories() -> dict[str, str] | None:
    try:
        done = subprocess.run(["bd", "memories", "--json"], capture_output=True, text=True, timeout=20)
        loaded = json.loads(done.stdout) if done.returncode == 0 else None
    except (OSError, subprocess.TimeoutExpired, ValueError):
        return None
    if not isinstance(loaded, dict):
        return None
    return {k: v for k, v in loaded.items() if isinstance(v, str)}


def findings(found: dict[str, str]) -> list[str]:
    out = [f"log-like memory `{k}`" for k, v in found.items() if log_like(k, v)]
    chars = sum(map(len, found.values()))
    if len(found) > MAX_COUNT or chars > MAX_CHARS:
        out.append(f"{len(found)} memories, {chars} chars (budget {MAX_COUNT} memories, {MAX_CHARS} chars)")
    return out


def remembered(command: str) -> tuple[str, str] | None:
    """Return the key and text of a `bd remember` command, or None."""
    match = REMEMBER.search(command)
    if not match:
        return None
    try:
        words = shlex.split(command[match.end():].split("\n", 1)[0], posix=True)
    except ValueError:
        return "", command[match.end():]
    key, text, skip = "", [], False
    for i, word in enumerate(words):
        if skip:
            skip = False
        elif word in ("&&", "||", ";", "|"):
            break
        elif word == "--key" and i + 1 < len(words):
            key, skip = words[i + 1], True
        elif word.startswith("--key="):
            key = word.split("=", 1)[1]
        elif not word.startswith("-"):
            text.append(word)
    return key, " ".join(text)


def hook_reason(command: str, current: dict[str, str] | None) -> str | None:
    entry = remembered(command)
    if entry is None:
        return None
    key, text = entry
    if log_like(key, text):
        return ("This memory reads as a per-run log, and memories load into every session. "
                "Record it on the owning Bead with `bd update <id> --append-notes`. Update the registry `fixture` note "
                "when the change stays. Phrase a real cross-Bead lesson without run ids or character numbers (.beads/PRIME.md).")
    if current is not None and key not in current:
        chars = sum(map(len, current.values())) + len(text)
        if len(current) + 1 > MAX_COUNT or chars > MAX_CHARS:
            return (f"Memories are over budget ({len(current) + 1} memories, {chars} chars; budget {MAX_COUNT}, {MAX_CHARS}). "
                    "Update a related memory with `bd remember --key <key>`, or put a how-to in a skill reference or doc.")
    return None


def hook() -> int:
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    command = str((event.get("tool_input") or {}).get("command") or "")
    if event.get("tool_name") != "Bash" or not REMEMBER.search(command):
        return 0
    reason = hook_reason(command, memories())
    if reason:
        print(json.dumps({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}))
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("mode", nargs="?", choices=["report", "hook"], default="report")
    parser.add_argument("--startup", action="store_true", help="print one line only when there is a finding")
    args = parser.parse_args(argv)
    if args.mode == "hook":
        return hook()
    found = memories()
    if found is None:
        if not args.startup:
            print("memory check: `bd memories --json` was unavailable")
        return 0 if args.startup else 2
    problems = findings(found)
    if args.startup:
        if problems:
            print(f"Beads memories need cleanup: {len(problems)} finding(s). Run `python3 scripts/memory_check.py`.")
        return 0
    for line in problems:
        print(line)
    print(f"memory check: {len(found)} memories, {sum(map(len, found.values()))} chars, {len(problems)} finding(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:  # A hook or startup check must never block the session.
        raise SystemExit(0)
