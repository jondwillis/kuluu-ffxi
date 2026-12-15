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


class MainCheckoutGuard(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.main = Path(self.directory.name, "main").resolve()
        self.tree = self.main / ".claude" / "worktrees" / "impl-w3"
        self.main.mkdir()
        (self.main / ".gitignore").write_text("build/\n.claude/\n")
        git = {"cwd": self.main, "check": True, "capture_output": True}
        subprocess.run(["git", "init", "-q"], **git)
        subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                        "commit", "-q", "--allow-empty", "-m", "x"], **git)
        subprocess.run(["git", "-c", "core.hooksPath=/dev/null", "worktree", "add", "-q", str(self.tree)], **git)
        self.saved = worker_actor.main_checkout
        worker_actor.main_checkout = lambda: self.main

    def tearDown(self):
        worker_actor.main_checkout = self.saved
        self.directory.cleanup()

    def bash(self, command, cwd=None, actor="impl-w3", agent_type="kuluu-worker"):
        event = {"tool_name": "Bash", "cwd": str(cwd or self.main), "agent_type": agent_type,
                 "tool_input": {"command": command}}
        return worker_actor.guard(event, actor)

    def test_changing_git_in_the_main_checkout_is_denied(self):
        for command in ("git commit -m x", "git add -A && git commit -m x", "git -c a=b merge --ff-only main",
                        "echo hi; git stash", f"cd {self.tree} && cd {self.main} && git reset --hard",
                        f"git -C {self.main} checkout -b x"):
            self.assertIn("worker_worktree.py --actor impl-w3", self.bash(command) or "", command)
        self.assertIsNotNone(self.bash(f"git -C {self.main} rebase main", cwd=self.tree))

    def test_worktree_commands_reads_and_other_agents_pass(self):
        for command in (f"cd {self.tree} && git add -A && git commit -m 'x; git reset'",
                        f"cd '{self.tree}'; git merge --ff-only main", f"git -C {self.tree} commit -m x",
                        "git status && git log --oneline -3 && git diff main", "git stash list",
                        "git worktree list", 'cd "$WT" && git commit -m x', "python3 scripts/worker_worktree.py"):
            self.assertIsNone(self.bash(command), command)
        for command in ("git merge-base --is-ancestor HEAD main", "git commit-graph verify", "git clean -n",
                        "git add --dry-run ."):
            self.assertIsNone(self.bash(command), command)
        for command in ("git revert HEAD", "git pull", "git apply x.patch", "git commit -n -m x",
                        "for f in a b; do git add $f; done"):
            self.assertIsNotNone(self.bash(command), command)
        self.assertIsNone(self.bash("git commit -m x", cwd=self.tree / "scripts"))
        self.assertIsNone(self.bash("git commit -m x", actor="implement-5ef9"))
        self.assertIsNone(self.bash("git commit -m x", actor=None))
        self.assertIsNone(self.bash("git commit -m x", agent_type="general-purpose"))

    def test_edits_of_main_checkout_files_that_git_does_not_ignore_are_denied(self):
        def edit(path, actor="impl-w3"):
            event = {"tool_name": "Edit", "agent_type": "kuluu-worker", "tool_input": {"file_path": str(path)}}
            return worker_actor.guard(event, actor)
        self.assertIsNotNone(edit(self.main / "crates" / "x.rs"))
        self.assertIsNone(edit(self.main / "crates" / "x.rs", actor="implement-5ef9"))
        for path in (self.tree / "crates" / "x.rs", self.main / "build" / "impl-w3" / "x.py", "/tmp/elsewhere.txt"):
            self.assertIsNone(edit(path), path)

    def test_an_internal_error_allows(self):
        worker_actor.main_checkout = lambda: 1 / 0
        event = {"tool_name": "Bash", "tool_input": {"command": "git commit"}}
        self.assertIsNone(worker_actor.guarded(event, "impl-w3"))


if __name__ == "__main__":
    unittest.main()
