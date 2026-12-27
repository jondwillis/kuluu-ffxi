import json
import os
import sys
import tempfile
import time
import unittest
import unittest.mock
from argparse import Namespace
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent))
import claim_reap  # noqa: E402


def stamp(hours_ago):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - hours_ago * 3600))


def issue(name, actor, hours_ago, notes="", **extra):
    return {"id": name, "assignee": actor, "updated_at": stamp(hours_ago), "notes": notes, **extra}


def args(**over):
    base = dict(grace=7200, owner=None, owner_prefix=None, include_unassigned=False, apply=False, bd_dir=None)
    return Namespace(**{**base, **over})


class FakeBd:
    def __init__(self, issues, fail=()):
        self.issues, self.fail, self.calls = issues, set(fail), []

    def __call__(self, command, cwd=None):
        self.calls.append(command)
        if command[1] == "list":
            return SimpleNamespace(returncode=0, stdout=json.dumps(self.issues), stderr="")
        code = 13 if command[2] in self.fail else 0
        return SimpleNamespace(returncode=code, stdout="", stderr="guard" if code else "")


class ClaimsTest(unittest.TestCase):
    def run_claims(self, issues, leases=None, clients=None, processes=None, **over):
        bd, lines = FakeBd(issues, over.pop("fail", ())), []
        code = claim_reap.claims_command(
            args(**over), runner=bd, leases=leases or {}, clients=clients or {}, processes=processes or [],
            out=lines.append)
        return code, bd, "\n".join(lines)

    def writes(self, bd):
        return [c for c in bd.calls if c[1] == "update"]

    def test_dry_run_prints_command_and_writes_nothing(self):
        code, bd, text = self.run_claims([issue("b1", "survey-x-w3", 5, "Next check: pair the rows.")])
        self.assertEqual(code, 0)
        self.assertEqual(self.writes(bd), [])
        self.assertIn("would run: bd update b1 --if-assignee survey-x-w3 --status open", text)
        self.assertIn("Last next check: pair the rows.", text)

    def test_apply_reopens_with_guard_and_note(self):
        _, bd, _ = self.run_claims([issue("b1", "survey-x-w3", 5, "Next check: pair the rows.")], apply=True)
        (command,) = self.writes(bd)
        self.assertEqual(command[:5], ["bd", "update", "b1", "--if-assignee", "survey-x-w3"])
        self.assertEqual(command[command.index("--assignee") + 1], "")
        # bd refuses --force together with --if-assignee.
        self.assertNotIn("--force", command)
        note = command[command.index("--append-notes") + 1]
        self.assertIn("survey-x-w3", note)
        self.assertIn("no live lease", note)
        self.assertIn("pair the rows", note)
        self.assertNotIn("..", note)

    def test_live_signs_keep_the_claim(self):
        cases = {
            "recent update": dict(issues=[issue("b", "survey-x-w3", 0.5)]),
            "lease": dict(issues=[issue("b", "survey-x-w3", 9)], leases={"survey-x-w3": ["account:a"]}),
            "client": dict(issues=[issue("b", "survey-x-w3", 9)], clients={"survey-x-w3": 77}),
            "process": dict(issues=[issue("b", "survey-x-w3", 9)], processes=["python lease.py --owner survey-x-w3"]),
            "bead lease": dict(issues=[issue("b", "survey-x-w3", 9, lease_expires_at=stamp(-1))]),
            "bead heartbeat": dict(issues=[issue("b", "survey-x-w3", 9, heartbeat_at=stamp(0.1))]),
        }
        for name, case in cases.items():
            with self.subTest(name):
                _, bd, text = self.run_claims(apply=True, **case)
                self.assertEqual(self.writes(bd), [], text)
                self.assertIn("keep b", text)

    def test_humans_sessions_and_unassigned_are_not_touched(self):
        issues = [issue("h", "jon@example.com", 99), issue("s", "survey-cr1", 99), issue("u", None, 99),
                  issue("w", "survey-x-w3@x", 99)]
        _, bd, _ = self.run_claims(issues, apply=True)
        self.assertEqual(self.writes(bd), [])

    def test_explicit_prefix_widens_to_sessions_but_never_humans(self):
        issues = [issue("s", "survey-cr1", 99), issue("h", "jon@example.com", 99)]
        _, bd, _ = self.run_claims(issues, apply=True, owner_prefix="survey-")
        self.assertEqual([c[2] for c in self.writes(bd)], ["s"])
        _, bd, _ = self.run_claims(issues, apply=True, owner="jon@example.com")
        self.assertEqual(self.writes(bd), [])

    def test_owner_prefix_limits_workers(self):
        issues = [issue("a", "survey-aa-w1", 9), issue("b", "survey-bb-w1", 9)]
        _, bd, _ = self.run_claims(issues, apply=True, owner_prefix="survey-aa-w")
        self.assertEqual([c[2] for c in self.writes(bd)], ["a"])

    def test_unassigned_reopens_only_on_flag_and_without_guard(self):
        _, bd, _ = self.run_claims([issue("u", None, 9)], apply=True, include_unassigned=True)
        (command,) = self.writes(bd)
        self.assertNotIn("--if-assignee", command)

    def test_failed_write_exits_3_and_reports(self):
        code, _, text = self.run_claims([issue("b", "survey-x-w3", 9)], apply=True, fail=["b"])
        self.assertEqual(code, 3)
        self.assertIn("failed (exit 13", text)

    def test_unreachable_bd_exits_4(self):
        def broken(command, cwd=None):
            return SimpleNamespace(returncode=1, stdout="", stderr="unreachable")
        code = claim_reap.claims_command(args(), runner=broken, leases={}, clients={}, processes=[], out=lambda _: None)
        self.assertEqual(code, 4)

    def test_grace_defaults_to_two_hours_and_parses(self):
        self.assertEqual(claim_reap.build_parser().parse_args(["claims"]).grace, 7200)
        self.assertEqual(claim_reap.build_parser().parse_args(["claims", "--grace", "30m"]).grace, 1800)


class WorktreesTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.paths = {}
        for name in ("merged", "equiv", "stranded", "dirty", "busy", "evid"):
            path = Path(self.tmp.name) / name
            path.mkdir()
            self.paths[name] = str(path.resolve())
        self.root = Path(self.tmp.name) / "main"
        self.root.mkdir()
        self.calls = []

    def tearDown(self):
        self.tmp.cleanup()

    def runner(self, command, cwd=None):
        self.calls.append(command)
        out = ""
        if command[:3] == ["git", "worktree", "list"]:
            out = f"worktree {self.root}\nHEAD m\nbranch refs/heads/main\n\n"
            for name, path in self.paths.items():
                out += f"worktree {path}\nHEAD {name}\nbranch refs/heads/b-{name}\n\n"
        elif command[:2] == ["git", "rev-list"]:
            out = "0" if command[-1].endswith("..merged") else "2"
        elif command[:2] == ["git", "cherry"]:
            out = {"equiv": "- x\n", "evid": "- x\n", "merged": ""}.get(command[-1], "+ x\n- y\n")
        elif command[:2] == ["git", "log"]:
            out = "2026-11-20T10:00:00+00:00\tFix kuluu-next-abc.1 thing"
        elif command == claim_reap.STATUS_COMMAND:
            out = " M f\0" if cwd == self.paths["dirty"] else ""
            out += "!! __pycache__/\0!! target/\0"
            if cwd == self.paths["evid"]:
                out += "!! artifacts/zdd.74-c7a1/\0"
        return SimpleNamespace(returncode=0, stdout=out, stderr="")

    def report(self, owners=frozenset(), **over):
        lines = []
        opts = dict(prune_merged=False, include_equivalent=False, verbose=False, min_age=0)
        self.archived = []
        claim_reap.worktrees_command(Namespace(**{**opts, **over}), runner=self.runner, root=self.root,
                                     busy={self.paths["busy"]}, out=lines.append, owners=set(owners),
                                     archive=lambda row, root: self.archived.append(row))
        return "\n".join(lines)

    def removed(self):
        return [c[-1] for c in self.calls if c[:3] == ["git", "worktree", "remove"]]

    def test_report_lists_unmerged_with_owner_hint_and_state(self):
        text = self.report()
        self.assertIn("unmerged work: 3", text)
        self.assertIn("b-dirty", text)
        self.assertIn("DIRTY", text)
        self.assertIn("kuluu-next-abc.1", text)
        self.assertIn("2026-11-20", text)
        self.assertEqual(self.removed(), [])

    def test_prune_removes_only_clean_merged_without_force(self):
        self.report(prune_merged=True)
        self.assertEqual(self.removed(), [self.paths["merged"]])
        self.assertTrue(all("--force" not in c and "-f" not in c for c in self.calls))
        self.assertFalse(any(c[:2] == ["git", "branch"] for c in self.calls))

    def test_equivalent_patches_prune_only_on_flag(self):
        self.report(prune_merged=True, include_equivalent=True)
        self.assertEqual(sorted(self.removed()), sorted([self.paths["merged"], self.paths["equiv"], self.paths["evid"]]))

    def test_a_client_running_from_a_worktree_build_keeps_the_worktree(self):
        client = self.paths["merged"] + "/target/debug/kuluu"
        running = claim_reap.running_executables([f"{client} --key-drive 62324", "python3 scripts/goal", "  "])
        self.assertEqual(running, {os.path.realpath(client)})
        opts = Namespace(prune_merged=True, include_equivalent=False, verbose=False, min_age=0)
        claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=running, out=lambda line: None,
                                     owners=set(), archive=lambda row, root: None)
        self.assertNotIn(self.paths["merged"], self.removed())
        claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=set(), out=lambda line: None,
                                     owners=set(), archive=lambda row, root: None)
        self.assertIn(self.paths["merged"], self.removed())

    def test_busy_dirty_and_stranded_are_kept(self):
        self.report(prune_merged=True, include_equivalent=True)
        for name in ("stranded", "dirty", "busy"):
            self.assertNotIn(self.paths[name], self.removed())

    def test_ignored_artifacts_are_archived_before_the_worktree_goes(self):
        text = self.report(prune_merged=True, include_equivalent=True)
        self.assertEqual([row["path"] for row in self.archived], [self.paths["evid"]])
        self.assertIn(self.paths["evid"], self.removed())
        self.assertIn("artifacts/zdd.74-c7a1", text)

    def test_a_failed_archive_keeps_the_worktree(self):
        def fail(row, root):
            raise OSError("disk full")
        lines = []
        opts = Namespace(prune_merged=True, include_equivalent=True, verbose=False, min_age=0)
        claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=set(), out=lines.append,
                                     owners=set(), archive=fail)
        self.assertNotIn(self.paths["evid"], self.removed())
        self.assertIn("archive failed", "\n".join(lines))

    def test_archive_moves_files_and_skips_links(self):
        tree = Path(self.tmp.name) / "tree"
        (tree / "build" / "w1").mkdir(parents=True)
        (tree / "build" / "w1" / "frame.png").write_text("x")
        (tree / "build" / "shared").symlink_to(self.root)
        row = {"path": str(tree), "branch": "b/w1", "ignored": ["build/w1/", "build/shared", "build/gone.log"]}
        with unittest.mock.patch.dict(os.environ, {"KULUU_TRIAL_TIMING_DIR": str(self.root / "timing")}):
            self.assertEqual(claim_reap.archive_ignored(row, self.root), 1)
        self.assertTrue((self.root / "build/worktree-archive/b_w1/build/w1/frame.png").is_file())
        self.assertTrue((tree / "build" / "shared").is_symlink())

    def test_a_live_lease_owner_named_in_the_branch_keeps_the_worktree(self):
        self.report(prune_merged=True, owners={"b-merged"})
        self.assertEqual(self.removed(), [])

    def test_a_coordinator_lease_does_not_hold_its_workers_worktrees(self):
        row = {"path": "/r/.claude/worktrees/implement-e684-w4", "branch": "implement-e684-w4"}
        self.assertIsNone(claim_reap.leased_by(row, {"implement-e684", "implement-e684-w43"}))
        self.assertEqual(claim_reap.leased_by(row, {"implement-e684-w4"}), "implement-e684-w4")
        side = {"path": "/r/.claude/worktrees/implement-e684", "branch": "implement-e684-notes"}
        self.assertEqual(claim_reap.leased_by(side, {"implement-e684"}), "implement-e684")

    def test_unknown_lease_state_keeps_every_worktree(self):
        lines = []
        opts = Namespace(prune_merged=True, include_equivalent=False, verbose=False, min_age=0)
        with unittest.mock.patch.object(claim_reap, "lease_owner_names", lambda: None):
            claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=set(), out=lines.append)
        self.assertEqual(self.removed(), [])

    def test_a_fresh_worktree_is_kept_and_an_old_merged_one_is_pruned(self):
        now = 1_000_000.0
        ages = {self.paths["merged"]: now - 7 * 3600}
        lines = []
        opts = Namespace(prune_merged=True, include_equivalent=True, verbose=False, min_age=6 * 3600)
        # Every other worktree counts as just touched; the old merged one is past the limit.
        claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=set(), out=lines.append,
                                     owners=set(), activity=lambda path: ages.get(path, now - 60), clock=lambda: now)
        self.assertEqual(self.removed(), [self.paths["merged"]])
        self.assertEqual(claim_reap.build_parser().parse_args(["worktrees"]).min_age, 2 * 3600)

    def test_a_dry_run_does_not_list_a_fresh_worktree(self):
        now = 1_000_000.0
        lines = []
        opts = Namespace(prune_merged=False, include_equivalent=False, verbose=False, min_age=3600)
        claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=set(), out=lines.append,
                                     owners=set(), activity=lambda path: now - 60, clock=lambda: now)
        self.assertNotIn(f"would remove {self.paths['merged']}", "\n".join(lines))

    def retire(self, idle_days, prune=True, owners=(), **over):
        """Run the unmerged retirement. Every worktree has been idle for `idle_days`."""
        now = 10_000_000.0
        lines, self.noted = [], []
        opts = Namespace(prune_merged=prune, include_equivalent=False, verbose=False, min_age=0,
                         retire_unmerged_after=7 * 86400, **over)
        claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy={self.paths["busy"]}, out=lines.append,
                                     owners=set(owners), activity=lambda path: now - idle_days * 86400,
                                     clock=lambda: now, archive=lambda row, root: self.archived.append(row))
        self.retired = [path for path in self.removed() if path != self.paths["merged"]]
        return "\n".join(lines)

    def test_an_old_clean_unmerged_worktree_is_retired_and_its_branch_kept(self):
        self.archived = []
        text = self.retire(8)
        self.assertEqual(self.retired, [self.paths["stranded"]])
        self.assertIn("retiring", text)
        self.assertIn("[b-stranded], 2 commits, Bead kuluu-next-abc.1", text)
        self.assertFalse([c for c in self.calls if c[:2] == ["git", "branch"] or "-D" in c])
        notes = [c for c in self.calls if c[:2] == ["bd", "update"]]
        self.assertEqual([c[2] for c in notes], ["kuluu-next-abc.1"])
        self.assertIn("--append-notes", notes[0])
        self.assertNotIn("--notes", notes[0])

    def test_a_recent_unmerged_worktree_is_kept(self):
        self.archived = []
        self.retire(6)
        self.assertEqual(self.retired, [])

    def test_leased_unmerged_worktrees_are_kept(self):
        self.archived = []
        self.retire(30, owners=["b-stranded"])
        self.assertEqual(self.retired, [])

    def test_listing_reports_and_removes_nothing(self):
        self.archived = []
        text = self.retire(30, prune=False)
        self.assertIn("would retire", text)
        self.assertEqual(self.retired, [])

    def test_retirement_is_off_by_default_and_a_failed_note_does_not_stop_it(self):
        self.assertEqual(claim_reap.build_parser().parse_args(["worktrees"]).retire_unmerged_after, 0)
        self.assertEqual(claim_reap.build_parser().parse_args(
            ["worktrees", "--retire-unmerged-after", "7d"]).retire_unmerged_after, 7 * 86400)
        self.archived = []
        base = self.runner

        def failing(command, cwd=None):
            if command[:2] == ["bd", "update"]:
                raise FileNotFoundError("bd")
            return base(command, cwd=cwd)

        self.runner = failing
        self.retire(8)
        self.assertEqual(self.retired, [self.paths["stranded"]])

    def test_last_activity_reads_the_newest_mtime_of_the_tree_and_its_git_files(self):
        import subprocess
        repo = Path(self.tmp.name) / "repo"
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        old = 1_000_000_000
        for item in (repo, repo / ".git" / "HEAD", repo / ".git" / "index", repo / ".git" / "logs" / "HEAD"):
            if item.exists():
                os.utime(item, (old, old))
        self.assertEqual(claim_reap.last_activity(str(repo)), old)
        (repo / ".git" / "index").write_text("x")
        self.assertGreater(claim_reap.last_activity(str(repo)), old)

    def test_a_rewritten_reflog_is_not_activity_but_its_last_entry_is(self):
        import subprocess
        repo = Path(self.tmp.name) / "repo"
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        old = 1_000_000_000
        log = repo / ".git" / "logs" / "HEAD"
        log.parent.mkdir(exist_ok=True)
        log.write_text(f"0 1 a <a@b> {old + 50} -0800\tcommit: x\n1 1 a <a@b> {old + 90} -0800\treset: moving to HEAD\n")
        for item in (repo, repo / ".git" / "HEAD"):
            os.utime(item, (old, old))
        self.assertEqual(claim_reap.last_activity(str(repo)), old + 90)
        self.assertTrue(claim_reap.made_commits(str(repo)))
        log.write_text(f"0 1 a <a@b> {old} -0800\treset: moving to HEAD\n")
        self.assertFalse(claim_reap.made_commits(str(repo)))

    def test_a_merged_worktree_with_its_own_commits_waits_one_hour(self):
        now = 1_000_000.0
        for idle, removed in ((50 * 60, []), (70 * 60, [self.paths["merged"]])):
            self.calls.clear()
            opts = Namespace(prune_merged=True, include_equivalent=True, verbose=False, min_age=2 * 3600)
            claim_reap.worktrees_command(opts, runner=self.runner, root=self.root, busy=set(), out=lambda line: None,
                                         owners=set(), activity=lambda path: now - idle, clock=lambda: now,
                                         worked=lambda path: True, archive=lambda row, root: None)
            self.assertEqual(self.removed(), removed)

    def test_tidy_runs_once_an_hour_and_logs(self):
        seen = []

        def command(args, root, out):
            seen.append(args)
            out("Worktrees: 0")
            return 0
        self.assertEqual(claim_reap.tidy(self.root, command=command), 0)
        self.assertEqual(claim_reap.tidy(self.root, command=command), 0)
        self.assertEqual(len(seen), 1)
        self.assertTrue(seen[0].prune_merged and seen[0].include_equivalent)
        self.assertEqual(seen[0].retire_unmerged_after, 7 * 86400)
        self.assertEqual((self.root / "build/flow/worktree-prune.log").read_text(), "Worktrees: 0\n")

    def test_swept_target_and_beads_locks_do_not_dirty_a_worktree(self):
        status = " D target/.metadata_never_index\0!! .beads.gate.lock\0!! .beads/.local_version\0!! target/\0"
        self.assertEqual(claim_reap.worktree_state(status), (False, []))
        self.assertEqual(claim_reap.worktree_state(" M kuluu/src/main.rs\0")[0], True)

    def test_ignored_paths_keep_spaces_and_quotes_and_noise_matches_whole_components(self):
        status = ('!! artifacts/run "a" b/\0!! build/w1/target/\0!! artifacts/target-frames/\0'
                  '!! scripts/__pycache__/\0!! target/debug/\0')
        self.assertEqual(claim_reap.worktree_state(status),
                         (False, ['artifacts/run "a" b/', "build/w1/target/", "artifacts/target-frames/"]))

    def test_a_rename_entry_consumes_its_source_path(self):
        dirty, kept = claim_reap.worktree_state("R  new name.rs\0old name.rs\0!! artifacts/x/\0")
        self.assertEqual((dirty, kept), (True, ["artifacts/x/"]))

    def test_next_check_cut_at_word_boundary_with_marker(self):
        text = "Next check: " + "word " * 100
        got = claim_reap.last_next_check(text)
        self.assertTrue(got.endswith(" [...]"))
        self.assertEqual(claim_reap.last_next_check("Next check: short."), "short")


if __name__ == "__main__":
    unittest.main()
