"""Check the inherited-actor guard on lease and lock acquisition."""
from pathlib import Path
import tempfile
import unittest

import actor_guard


class ActorGuard(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        root = Path(self.directory.name)
        self.main = root / "main"
        (self.main / ".git").mkdir(parents=True)
        self.worktree = self.tree(".claude/worktrees/implement-3471-r12")

    def tree(self, relative):
        path = self.main / relative
        path.mkdir(parents=True)
        (path / ".git").write_text("gitdir: elsewhere\n")
        return path

    def tearDown(self):
        self.directory.cleanup()

    def problem(self, owner, cwd, environ=None, argv=("lease.py", "acquire")):
        environ = {"BEADS_ACTOR": owner} if environ is None else environ
        return actor_guard.inherited_owner_problem(owner, environ, list(argv), str(cwd))

    def test_a_coordinator_actor_in_a_worktree_is_refused(self):
        self.assertIn("BEADS_ACTOR=implement-3471-r12", self.problem("implement-3471", self.worktree))

    def test_a_submodule_or_a_harness_worktree_names_no_actor(self):
        self.assertIsNone(self.problem("implement-3471", self.tree("reference/xi-on-anything")))
        self.assertIsNone(self.problem("implement-3471", self.tree(".claude/worktrees/agent-a0091e6f")))
        self.assertIsNone(self.problem("implement-3471", self.tree(".claude/worktrees/wf_f8fa035b-04f-2")))

    def test_the_worktree_actor_the_main_checkout_and_no_owner_pass(self):
        self.assertIsNone(self.problem("implement-3471-r12", self.worktree))
        self.assertIsNone(self.problem("implement-3471", self.main))
        self.assertIsNone(actor_guard.inherited_owner_problem("", {}, [], str(self.worktree)))

    def test_an_explicit_owner_or_the_override_passes(self):
        self.assertIsNone(self.problem("me", self.worktree, argv=("x", "--owner", "me")))
        self.assertIsNone(self.problem("me", self.worktree, argv=("x", "--owner=me")))
        self.assertIsNone(self.problem("me", self.worktree, environ={"BEADS_ACTOR": "me", "KULUU_ALLOW_INHERITED_ACTOR": "1"}))

    def test_an_owner_not_from_the_environment_passes(self):
        self.assertIsNone(self.problem("other", self.worktree, environ={"BEADS_ACTOR": "me"}))


if __name__ == "__main__":
    unittest.main()
