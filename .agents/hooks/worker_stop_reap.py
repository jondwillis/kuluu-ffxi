#!/usr/bin/env python3
"""Reap a finished worker's own leases, local server, and clients when its subagent stops.

Claude Code runs this from a SubagentStop hook. `worker_actor.py` records which actor each
subagent used, keyed by `agent_id`. This hook looks up the stopped subagent there. It runs
`lease.py reap --owner <actor> --grace 0s --terminate-clients` only for a worker actor
(`*-w<digits>`, the rule of claim_reap.py). It never reaps a coordinator, and it does nothing
for an agent without a recorded actor.

The hook never blocks the stop and always exits 0. Each run logs to `worker-reap.jsonl` in
build/flow/, so the log shows whether SubagentStop fires for stopped workers. The reap runs
under a time limit of 25 s. A slower server stop is left to the lease loop of scripts/goal.
"""

import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
REAP_SECONDS = 25


def is_worker(actor: str) -> bool:
    import claim_reap
    return claim_reap.is_worker(actor)


def actor_for(agent_id: str, path: Path | None = None, now: float | None = None) -> str | None:
    import worker_actor
    entries = worker_actor.load_map(path or worker_actor.map_path(), time.time() if now is None else now)
    return (entries.get(agent_id) or {}).get("actor")


def reap_arguments(actor: str | None) -> list[str] | None:
    """Return the `lease.py reap` arguments for this actor, or None when it must not be reaped."""
    if not actor or not is_worker(actor):
        return None
    return ["--owner", actor, "--grace", "0s", "--terminate-clients"]


def log(**fields) -> None:
    try:
        import flow_report
        flow_report.append_event("worker-reap.jsonl", **fields)
    except Exception:
        pass


def main() -> int:
    try:
        event = json.load(sys.stdin)
    except ValueError:
        return 0
    agent_id = str(event.get("agent_id") or "")
    if not agent_id:
        return 0
    actor = actor_for(agent_id)
    arguments = reap_arguments(actor)
    if arguments is None:
        log(event="skip", agent_id=agent_id, agent_type=event.get("agent_type"), actor=actor)
        return 0
    try:
        done = subprocess.run([sys.executable, str(ROOT / "scripts/lease.py"), "reap", *arguments],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=REAP_SECONDS)
        log(event="reap", agent_id=agent_id, actor=actor, exit=done.returncode, tail=(done.stdout + done.stderr)[-300:])
    except subprocess.TimeoutExpired:
        log(event="reap-timeout", agent_id=agent_id, actor=actor)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except SystemExit:
        raise
    except Exception:  # A hook failure must never block the harness.
        raise SystemExit(0)
