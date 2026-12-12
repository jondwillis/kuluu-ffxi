#!/usr/bin/env python3
"""Reap a finished worker's own leases, local server, and clients when its subagent stops.

Claude Code runs this from a SubagentStop hook. `worker_actor.py` records which actor each
subagent used, keyed by `agent_id`. This hook looks up the stopped subagent there. It reaps only a
worker actor (`*-w<digits>`, the rule of claim_reap.py), never a coordinator, and does nothing for
an agent without a recorded actor.

SubagentStop fires at the end of every subagent turn, also when a background task wakes a live
worker that then stops again. It does not fire on TaskStop (checked 2026-12-12). So the hook uses
`--grace 0s` only after the worker delivered its final report: the transcript holds a successful
SubagentHandback with no later tool call. Otherwise it uses the normal grace, which never reaps a
live worker's long leases. The scripts/goal lease loop covers stopped and killed workers.

The hook starts the reap in its own process group and returns at once, so a slow server stop is
not cut off. The reap logs `reap` with its output to `worker-reap.jsonl` in build/flow/; the hook
logs `skip` when it does nothing. The hook never blocks the stop and always exits 0.
"""

import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
REAP_SECONDS = 1200
HANDBACK_DONE = "Report delivered to your caller"
TAIL_BYTES = 400_000


def is_worker(actor: str) -> bool:
    import claim_reap
    return claim_reap.is_worker(actor)


def actor_for(agent_id: str, path: Path | None = None, now: float | None = None) -> str | None:
    import worker_actor
    entries = worker_actor.load_map(path or worker_actor.map_path(), time.time() if now is None else now)
    return (entries.get(agent_id) or {}).get("actor")


def handed_back(transcript: str | None) -> bool:
    """True when the transcript's last tool call is a delivered SubagentHandback."""
    if not transcript:
        return False
    try:
        with open(transcript, "rb") as file:
            file.seek(0, 2)
            file.seek(max(0, file.tell() - TAIL_BYTES))
            lines = file.read().decode("utf-8", "replace").splitlines()
    except OSError:
        return False
    done = False
    for line in lines:
        try:
            content = json.loads(line).get("message", {}).get("content")
        except ValueError:
            continue
        for block in content if isinstance(content, list) else []:
            if block.get("type") == "tool_use" and block.get("name") != "SubagentHandback":
                done = False
            elif block.get("type") == "tool_result" and HANDBACK_DONE in json.dumps(block.get("content")):
                done = True
    return done


def reap_arguments(actor: str | None, final: bool = False) -> list[str] | None:
    """Return the `lease.py reap` arguments for this actor, or None when it must not be reaped."""
    if not actor or not is_worker(actor):
        return None
    return ["--owner", actor, *(["--grace", "0s"] if final else []), "--terminate-clients"]


def log(**fields) -> None:
    try:
        import flow_report
        flow_report.append_event("worker-reap.jsonl", **fields)
    except Exception:
        pass


def run(agent_id: str, arguments: list[str]) -> int:
    """Run the reap in the detached process and log its result."""
    try:
        done = subprocess.run([sys.executable, str(ROOT / "scripts/lease.py"), "reap", *arguments],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=REAP_SECONDS)
        log(event="reap", agent_id=agent_id, actor=arguments[1], final="0s" in arguments, exit=done.returncode,
            tail=(done.stdout + done.stderr)[-300:])
    except subprocess.TimeoutExpired:
        log(event="reap-timeout", agent_id=agent_id, actor=arguments[1])
    return 0


def main() -> int:
    if sys.argv[1:2] == ["--run"]:
        return run(sys.argv[2], sys.argv[3:])
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    agent_id = str(event.get("agent_id") or "")
    if not agent_id:
        return 0
    actor = actor_for(agent_id)
    final = handed_back(event.get("agent_transcript_path"))
    arguments = reap_arguments(actor, final)
    if arguments is None:
        log(event="skip", agent_id=agent_id, agent_type=event.get("agent_type"), actor=actor)
        return 0
    subprocess.Popen([sys.executable, __file__, "--run", agent_id, *arguments], stdin=subprocess.DEVNULL,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:  # A hook failure must never block the harness.
        raise SystemExit(0)
