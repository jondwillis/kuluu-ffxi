#!/usr/bin/env python3
"""Verify which worker commands the worker_actor hook denies."""

import importlib.util
from pathlib import Path
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / ".agents/hooks/worker_actor.py"
SPEC = importlib.util.spec_from_file_location("worker_actor", SCRIPT)
worker_actor = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(worker_actor)


class WorkerActor(unittest.TestCase):
    def test_owned_commands_without_an_actor_are_denied(self):
        for command in ("python3 scripts/lease.py renew account:x",
                        "cd /x && python3 scripts/lease.py acquire pair",
                        "FOO=1 python3 scripts/lease.py release --all",
                        "python3 scripts/synthetic_provider.py local lock acquire",
                        "bd update k-1 --claim"):
            self.assertIsNotNone(worker_actor.problem(command), command)

    def test_the_denial_names_the_actor_the_worker_used_before(self):
        self.assertIn("export BEADS_ACTOR=me-w3; ", worker_actor.problem("bd update k-1 --claim", "me-w3"))
        self.assertIn("<coordinator>-w7", worker_actor.problem("bd update k-1 --claim"))

    def test_named_actors_reads_and_quoted_text_pass(self):
        for command in ("BEADS_ACTOR=me-w1 python3 scripts/lease.py release --all",
                        "bd update k-1 --claim --actor me-w2",
                        "python3 scripts/lease.py list",
                        "cat > doc.md <<'X'\n- Lock holds: `python3 scripts/synthetic_provider.py lock acquire` leases it\nX",
                        'git commit -m "document lease.py acquire usage"'):
            self.assertIsNone(worker_actor.problem(command), command)


if __name__ == "__main__":
    unittest.main()
