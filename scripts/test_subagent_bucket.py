#!/usr/bin/env python3
"""Verify which Agent spawns the subagent_bucket hook denies."""

import importlib.util
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / ".agents/hooks/subagent_bucket.py"
SPEC = importlib.util.spec_from_file_location("subagent_bucket", SCRIPT)
subagent_bucket = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(subagent_bucket)

SIZED = {"description": "[standard] x", "model": "sonnet", "effort": "medium"}


class SubagentBucket(unittest.TestCase):
    def test_a_worker_with_worktree_isolation_is_denied(self):
        reason = subagent_bucket.problem({**SIZED, "subagent_type": "kuluu-worker", "isolation": "worktree"})
        self.assertIn("worker_worktree.py", reason or "")

    def test_isolation_on_other_agents_and_a_sized_worker_pass(self):
        self.assertIsNone(subagent_bucket.problem({**SIZED, "isolation": "worktree"}))
        self.assertIsNone(subagent_bucket.problem({**SIZED, "subagent_type": "kuluu-worker"}))

    def test_each_bucket_takes_its_model_and_its_allowed_efforts(self):
        allowed = {("light", "haiku"): ["low"], ("standard", "sonnet"): ["low", "medium", "high"],
                   ("deep", "opus"): ["low", "medium", "high"], ("frontier", "fable"): ["high"]}
        for (bucket, model), efforts in allowed.items():
            for effort in ("low", "medium", "high", "xhigh", ""):
                reason = subagent_bucket.problem({"description": f"[{bucket}] x", "model": model, "effort": effort})
                self.assertEqual(reason is None, effort in efforts, (bucket, effort))
        self.assertIsNotNone(subagent_bucket.problem({"description": "[standard] x", "model": "opus", "effort": "medium"}))
        self.assertIn("Default:", subagent_bucket.problem({"description": "x"}))

    def test_an_unsized_spawn_is_denied(self):
        self.assertIsNotNone(subagent_bucket.problem({"description": "x"}))


if __name__ == "__main__":
    unittest.main()
