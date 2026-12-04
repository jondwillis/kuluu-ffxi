#!/usr/bin/env python3
"""Verify when the reap_on_limit hook runs the lease reaper."""

import importlib
import importlib.util
import json
import tempfile
from pathlib import Path
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / ".agents/hooks/reap_on_limit.py"
SPEC = importlib.util.spec_from_file_location("reap_on_limit", SCRIPT)
hook = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(hook)

LIMIT = "Agent terminated early due to an API error: You've hit your monthly spend limit"


class ReapOnLimit(unittest.TestCase):
    def transcript(self, text):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "agent.jsonl"
        path.write_text(text)
        return str(path)

    def test_billing_error_reaps_the_session_workers(self):
        event = {"hook_event_name": "StopFailure", "error": "billing_error"}
        self.assertEqual(hook.reap_arguments(event, {"BEADS_ACTOR": "survey-a0a0"}),
                         [["--owner-prefix", "survey-a0a0-w", "--grace", "0s", "--terminate-clients"]])

    def test_brief_rate_limit_does_nothing(self):
        event = {"hook_event_name": "StopFailure", "error": "rate_limit", "error_details": "429 slow down"}
        self.assertEqual(hook.reap_arguments(event, {"BEADS_ACTOR": "survey-a0a0"}), [])

    def test_usage_limit_text_counts_as_a_limit(self):
        event = {"hook_event_name": "StopFailure", "error": "rate_limit", "error_details": "usage limit reached"}
        self.assertEqual(len(hook.reap_arguments(event, {"BEADS_ACTOR": "survey-a0a0"})), 1)

    def test_other_errors_and_missing_actor_do_nothing(self):
        self.assertEqual(hook.reap_arguments({"hook_event_name": "StopFailure", "error": "server_error"},
                                             {"BEADS_ACTOR": "x"}), [])
        self.assertEqual(hook.reap_arguments({"hook_event_name": "StopFailure", "error": "billing_error"}, {}), [])

    def test_subagent_stop_reaps_the_actor_in_its_transcript(self):
        path = self.transcript("BEADS_ACTOR=survey-a0a0-w66 python3 scripts/lease.py acquire --pool pair\n"
                               "BEADS_ACTOR=survey-a0a0 bd list\n" + LIMIT)
        event = {"hook_event_name": "SubagentStop", "agent_transcript_path": path}
        self.assertEqual(hook.reap_arguments(event, {"BEADS_ACTOR": "survey-a0a0"}),
                         [["--owner", "survey-a0a0-w66", "--grace", "0s", "--terminate-clients"]])

    def test_subagent_that_finished_normally_is_left_alone(self):
        path = self.transcript("BEADS_ACTOR=survey-a0a0-w66 python3 scripts/lease.py release --all\ndone")
        self.assertEqual(hook.reap_arguments({"hook_event_name": "SubagentStop", "agent_transcript_path": path}, {}), [])

    def test_finished_worker_that_mentions_billing_or_limits_is_left_alone(self):
        text = ("BEADS_ACTOR=survey-a0a0-w66 done. mentions billing address UI and the weekly limit docs; "
                "work complete")
        path = self.transcript(text + "\n" + json.dumps({"type": "assistant", "text": text}))
        self.assertEqual(hook.reap_arguments({"hook_event_name": "SubagentStop", "agent_transcript_path": path}, {}), [])


if __name__ == "__main__":
    unittest.main()
