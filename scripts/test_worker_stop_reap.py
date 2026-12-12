#!/usr/bin/env python3
"""Verify the actor map, the SubagentStop reap decision, and the scripts/goal reap prefix."""

import importlib.util
import sys
import tempfile
from pathlib import Path
import json
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(ROOT / ".agents/hooks"))


def load(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


worker_actor = load("worker_actor", ".agents/hooks/worker_actor.py")
stop = load("worker_stop_reap", ".agents/hooks/worker_stop_reap.py")
import lease_reap


class ActorMap(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "worker-actors.json"

    def test_actor_is_read_from_the_command(self):
        self.assertEqual(worker_actor.actor_in("BEADS_ACTOR=survey-a0a0-w3 python3 scripts/lease.py list"), "survey-a0a0-w3")
        self.assertEqual(worker_actor.actor_in("bd update k-1 --claim --actor me-w2"), "me-w2")
        self.assertEqual(worker_actor.actor_in("python3 scripts/lease.py reap --owner=me-w9"), "me-w9")
        self.assertIsNone(worker_actor.actor_in("cargo test"))

    def test_record_and_lookup(self):
        worker_actor.record("agent1", "s-a0-w1", self.path, now=1000)
        self.assertEqual(stop.actor_for("agent1", self.path, now=1500), "s-a0-w1")
        self.assertIsNone(stop.actor_for("agent2", self.path, now=1500))

    def test_entries_older_than_two_days_are_dropped(self):
        worker_actor.record("old", "s-a0-w1", self.path, now=1000)
        later = 1000 + 3 * 86400
        worker_actor.record("new", "s-a0-w2", self.path, now=later)
        self.assertEqual(sorted(worker_actor.load_map(self.path, later)), ["new"])
        self.assertIsNone(stop.actor_for("old", self.path, now=later))

    def test_a_damaged_map_reads_as_empty(self):
        self.path.write_text("not json")
        self.assertEqual(worker_actor.load_map(self.path, 0), {})


class ReapDecision(unittest.TestCase):
    def test_zero_grace_only_after_the_final_report(self):
        self.assertEqual(stop.reap_arguments("survey-a0a0-w7", final=True),
                         ["--owner", "survey-a0a0-w7", "--grace", "0s", "--terminate-clients"])
        self.assertEqual(stop.reap_arguments("survey-a0a0-w7"),
                         ["--owner", "survey-a0a0-w7", "--terminate-clients"])

    def transcript(self, *blocks):
        path = Path(tempfile.mkdtemp()) / "agent.jsonl"
        path.write_text("".join(json.dumps({"message": {"content": [block]}}) + "\n" for block in blocks))
        return str(path)

    def test_handback_is_final_until_a_later_tool_call(self):
        handback = {"type": "tool_use", "name": "SubagentHandback", "input": {}}
        delivered = {"type": "tool_result", "content": [{"type": "text", "text": stop.HANDBACK_DONE}]}
        bash = {"type": "tool_use", "name": "Bash", "input": {}}
        note = {"type": "text", "text": "another watch notice"}
        self.assertTrue(stop.handed_back(self.transcript(bash, handback, delivered, note)))
        self.assertFalse(stop.handed_back(self.transcript(handback, delivered, bash)))
        self.assertFalse(stop.handed_back(self.transcript(bash, note)))
        self.assertFalse(stop.handed_back(None))
        self.assertFalse(stop.handed_back("/nonexistent/agent.jsonl"))

    def test_coordinator_and_unknown_actors_are_not_reaped(self):
        for actor in ("survey-a0a0", "session:survey-a0a0", "jon", "", None):
            self.assertIsNone(stop.reap_arguments(actor), actor)


class GoalPrefix(unittest.TestCase):
    def test_goal_reaps_by_session_prefix_with_normal_grace(self):
        text = (ROOT / "scripts/goal").read_text()
        line = next(line for line in text.splitlines() if line.startswith("reap_workers()"))
        self.assertIn('--owner-prefix "$BEADS_ACTOR-w"', line)
        self.assertIn("--terminate-clients", line)
        self.assertNotIn("--grace", line)
        self.assertIn(">/dev/null 2>&1 || true", line)

    def test_prefix_matches_only_this_sessions_workers(self):
        owners = ("survey-a0a0-w3", "survey-a0a0", "session:survey-a0a0", "survey-a0a1-w3", "implement-a0a0-w3")
        state = {f"lease{i}": {"owner": owner, "expires": 1, "ttl": 60} for i, owner in enumerate(owners)}
        dead = lease_reap.dead_owners(state, None, "survey-a0a0-w", 1200, 10_000)
        self.assertEqual(sorted(dead), ["survey-a0a0-w3"])


if __name__ == "__main__":
    unittest.main()
