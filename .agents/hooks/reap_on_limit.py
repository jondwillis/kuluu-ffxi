#!/usr/bin/env python3
"""Reap a worker's leases, local server, and clients when an API usage limit ends the worker.

Claude Code only. Codex and pi have no equivalent event: run `scripts/lease.py reap` on resume instead.

Claude Code runs this from two hook events:
- `StopFailure`, which fires instead of `Stop` when an API error ends a turn. Its input has
  `error` (the error type) and `error_details`. This hook acts on `billing_error`, and on
  `rate_limit` only when the text names a usage or spend limit, so a brief 429 does nothing.
- `SubagentStop`, whose input has `agent_transcript_path`. It carries no error field, so the hook
  reads the last transcript record for the limit error line.

A subagent's actor comes from the `BEADS_ACTOR=` and `--owner` words in its own transcript. A
`StopFailure` without a subagent transcript reaps every worker of this session's actor
(`$BEADS_ACTOR-w`). The reaper runs detached, because stopping a local server takes minutes.
Its log is `$TMPDIR/kuluu-reap-hook.log`. Whether `StopFailure` fires for a subagent turn is not
confirmed; `SubagentStop` covers that case.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LIMIT_TEXT = re.compile(r"spend limit|usage limit|monthly limit|weekly limit", re.IGNORECASE)
# The API error line that ends a worker, for example "hit your monthly spend limit".
LIMIT_ERROR = re.compile(r"hit your [\w ]{0,30}limit|API Error[^\n]{0,200}limit", re.IGNORECASE)
ACTOR = re.compile(r"(?:BEADS_ACTOR=|--owner[ =])([A-Za-z][\w.-]*-w\d+)\b")
TAIL_BYTES = 40_000


def is_limit(event: dict) -> bool:
    if event.get("hook_event_name") != "StopFailure":
        return False
    text = f"{event.get('error_details') or ''} {event.get('last_assistant_message') or ''}"
    return event.get("error") == "billing_error" or (
        event.get("error") == "rate_limit" and bool(LIMIT_TEXT.search(text)))


def tail(path: str | None) -> str:
    try:
        with open(path or "", "rb") as handle:
            handle.seek(0, os.SEEK_END)
            handle.seek(max(0, handle.tell() - TAIL_BYTES))
            return handle.read().decode("utf-8", "replace")
    except OSError:
        return ""


def died_on_limit(path: str | None) -> bool:
    """True when the last transcript record is the limit error, not text that merely mentions it."""
    lines = [line for line in tail(path).splitlines() if line.strip()]
    return bool(lines) and bool(LIMIT_ERROR.search(lines[-1]))


def worker_actors(path: str | None) -> list[str]:
    try:
        text = Path(path or "").read_text(errors="replace")
    except OSError:
        return []
    return sorted(set(ACTOR.findall(text)))


def reap_arguments(event: dict, environ=os.environ) -> list[list[str]]:
    """Return the `lease.py reap` argument lists to run for this event; empty when none apply."""
    common = ["--grace", "0s", "--terminate-clients"]
    coordinator = environ.get("BEADS_ACTOR", "")
    if event.get("hook_event_name") == "SubagentStop":
        path = event.get("agent_transcript_path")
        if not died_on_limit(path):
            return []
        return [["--owner", actor, *common] for actor in worker_actors(path) if actor != coordinator]
    if not is_limit(event):
        return []
    path = event.get("agent_transcript_path") if event.get("agent_id") else None
    actors = [actor for actor in worker_actors(path) if actor != coordinator]
    if actors:
        return [["--owner", actor, *common] for actor in actors]
    return [["--owner-prefix", f"{coordinator}-w", *common]] if coordinator else []


def record_limit_stop(event: dict, reaps: list[list[str]]) -> None:
    """Log the stop for scripts/flow_report.py, which flags usage-limit stops. A failure here must not stop the reap."""
    try:
        sys.path.insert(0, str(ROOT / "scripts"))
        import flow_report
        flow_report.append_event("limit-stops.jsonl", event=event.get("hook_event_name"),
                                 actor=" ".join(arguments[1] for arguments in reaps))
    except Exception:
        pass


def main() -> int:
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    log = Path(tempfile.gettempdir()) / "kuluu-reap-hook.log"
    reaps = reap_arguments(event)
    if reaps:
        record_limit_stop(event, reaps)
    for arguments in reaps:
        with open(log, "ab") as out:
            subprocess.Popen([sys.executable, str(ROOT / "scripts/lease.py"), "reap", *arguments],
                             stdin=subprocess.DEVNULL, stdout=out, stderr=out, start_new_session=True)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:  # A hook failure must never block the harness.
        raise SystemExit(0)
