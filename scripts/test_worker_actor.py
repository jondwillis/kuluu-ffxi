#!/usr/bin/env python3
"""Verify which worker commands the worker_actor hook denies."""

import importlib.util
from pathlib import Path
import subprocess
import tempfile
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

    def test_a_linked_worktree_without_a_redirect_is_linked_once(self):
        with tempfile.TemporaryDirectory() as directory:
            main, tree = Path(directory, "main").resolve(), Path(directory, "tree").resolve()
            (main / ".beads").mkdir(parents=True)
            (main / ".beads" / "dolt-server.port").write_text("3307")
            git = {"cwd": main, "check": True, "capture_output": True}
            subprocess.run(["git", "init", "-q"], **git)
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                            "commit", "-q", "--allow-empty", "-m", "x"], **git)
            subprocess.run(["git", "-c", "core.hooksPath=/dev/null", "worktree", "add", "-q", str(tree)], **git)
            (tree / ".beads").mkdir()
            inner = tree / "scripts"
            inner.mkdir()
            self.assertEqual(worker_actor.worktree_root(str(inner)), tree)
            self.assertIsNone(worker_actor.worktree_root(str(main)))
            self.assertFalse(worker_actor.link_worktree(str(main)))
            self.assertTrue(worker_actor.link_worktree(str(inner)))
            self.assertEqual((tree / ".beads" / "redirect").read_text().strip(), str(main / ".beads"))
            self.assertFalse(worker_actor.link_worktree(str(inner)))


if __name__ == "__main__":
    unittest.main()
