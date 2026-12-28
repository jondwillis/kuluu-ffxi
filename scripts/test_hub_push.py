import contextlib
import io
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import hub_push


# Built at run time so this file does not itself trip the scan in hub_push.py.
PW, KEY = "pass" + "word", "PRIVATE " + "KEY"


def flagged(line):
    return any(p.search(line) for p in hub_push.SECRET_LINES) and not hub_push.PLACEHOLDER.search(line)


class CiLineTest(unittest.TestCase):
    @staticmethod
    def run_of(conclusion, sha="abcdef0123", status="completed"):
        return {"status": status, "conclusion": conclusion, "headSha": sha, "databaseId": 7}

    def test_a_passed_newest_run_is_silent(self):
        self.assertIsNone(hub_push.ci_line([self.run_of("success"), self.run_of("failure")]))
        self.assertIsNone(hub_push.ci_line([]))

    def test_failures_since_the_last_pass_are_counted(self):
        runs = [self.run_of("", status="in_progress"), self.run_of("cancelled"),
                self.run_of("failure", "1234567890"), self.run_of("failure"), self.run_of("success"),
                self.run_of("failure")]
        line = hub_push.ci_line(runs)
        self.assertIn("newest 2 finished run(s)", line)
        self.assertIn("123456789", line)


class ScanPatternTest(unittest.TestCase):
    def test_credentials_are_flagged(self):
        for line in [
            f"+{PW}=hunter22x",
            f'+  "{PW}": "abcdefgh"',
            f"+export BEADS_DOLT_{PW.upper()}=abcdef123",
            "+key sk-ant-oat01-" + "a" * 40,
            f"+-----BEGIN OPENSSH {KEY}-----",
        ]:
            self.assertTrue(flagged(line), line)

    def test_code_and_placeholders_pass(self):
        for line in [
            '+token = token.replace("\\\\", "/")',
            "+    pub token: String,",
            "+credentials.write_text(json.dumps({'password': 'synthetic-secret'}))",
            '+BEADS_DOLT_PASSWORD=$(awk -F= "/password=/" creds)',
            "+password = <password>",
        ]:
            self.assertFalse(flagged(line), line)

    def test_only_fonts_listed_in_sources_may_publish_as_binary(self):
        data = b"font bytes"
        digest = hub_push.hashlib.sha256(data).hexdigest()
        sources = f"- SHA-256: `{digest}`"
        self.assertTrue(hub_push.font_listed("kuluu-render/assets/fonts/A-Bold.ttf", data, sources))
        self.assertFalse(hub_push.font_listed("kuluu-render/assets/fonts/A-Bold.ttf", b"other", sources))
        self.assertFalse(hub_push.font_listed("kuluu-render/assets/fonts/A.png", data, sources))
        self.assertFalse(hub_push.font_listed("assets/fonts/A-Bold.ttf", data, sources))

    def test_only_the_approved_steam_art_may_publish(self):
        root = Path(hub_push.__file__).resolve().parents[1]
        self.assertEqual(len(hub_push.APPROVED_ART), 4)
        for path in hub_push.APPROVED_ART:
            data = (root / path).read_bytes()
            self.assertTrue(hub_push.art_approved(path, data), path)
            self.assertFalse(hub_push.art_approved(path, data + b"x"), path)
            self.assertFalse(hub_push.art_approved("kuluu/assets/branding/steam/other.png", data), path)

    def test_game_and_build_paths_are_blocked(self):
        for path in ["build/game-installs/x/ROM/0/0.DAT", "reference/xi-on-anything/generated/a.c",
                     "target-perf/debug/kuluu", ".beads/embeddeddolt/x", "local-login.json",
                     "reel/footage/ice-cluster/20261224-01/kuluu/f000000.png", "reel/takes/shot/t01.mov",
                     "reel/shots.json", "docs/reel/frame.png"]:
            self.assertTrue(hub_push.BLOCKED_PATHS.search(path), path)
        for path in ["scripts/goal", "docs/parity-scorecard.json", "kuluu-render/src/hud/mod.rs",
                     "scripts/reel.py", "docs/reel.md", "docs/reel-shots.json", "scripts/test_reel.py"]:
            self.assertFalse(hub_push.BLOCKED_PATHS.search(path), path)
        for path in ["target/.metadata_never_index", "build/.metadata_never_index", "artifacts/.metadata_never_index",
                     "reel/.metadata_never_index"]:
            self.assertTrue(hub_push.ALLOWED_MARKERS.fullmatch(path), path)
        for path in ["target/x/.metadata_never_index", "target-perf/.metadata_never_index", "scripts/.metadata_never_index"]:
            self.assertFalse(hub_push.ALLOWED_MARKERS.fullmatch(path), path)



class PushOutcomeTest(unittest.TestCase):
    def test_a_lost_race_is_retried(self):
        self.assertTrue(hub_push.hub_moved(" ! [rejected]        HEAD -> kuluu-main (fetch first)"))
        self.assertTrue(hub_push.hub_moved(" ! [rejected]        HEAD -> kuluu-main (non-fast-forward)"))

    def test_a_server_policy_refusal_stops(self):
        stderr = ("remote: error: GH007: Your push would publish a private email address.\n"
                  " ! [remote rejected]   HEAD -> kuluu-main (push declined due to email privacy restrictions)")
        self.assertFalse(hub_push.hub_moved(stderr))
        self.assertFalse(hub_push.hub_moved("fatal: Could not read from remote repository."))


def sh(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


class HubRepoTest(unittest.TestCase):
    """Two clones of one bare hub: `here` is this machine, `there` is the other host."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.hub, self.here, self.there = root / "hub.git", root / "here", root / "there"
        sh(root, "init", "-q", "--bare", "-b", hub_push.HUB, str(self.hub))
        for clone in (self.here, self.there):
            sh(root, "clone", "-q", str(self.hub), str(clone))
            sh(clone, "config", "user.email", "test@invalid")
            sh(clone, "config", "user.name", "test")
            sh(clone, "config", "commit.gpgsign", "false")
        self.commit(self.here, "a.txt", "one\n")
        sh(self.here, "branch", "-M", hub_push.LOCAL)
        sh(self.here, "push", "-q", "origin", f"{hub_push.LOCAL}:{hub_push.HUB}")
        sh(self.there, "fetch", "-q")
        sh(self.there, "checkout", "-q", "-b", hub_push.LOCAL, f"origin/{hub_push.HUB}")
        self.cwd = os.getcwd()
        os.chdir(self.here)

    def tearDown(self):
        os.chdir(self.cwd)
        self.tmp.cleanup()

    def commit(self, clone, name, text):
        (clone / name).write_text(text)
        sh(clone, "add", name)
        sh(clone, "commit", "-q", "-m", f"edit {name}")

    def push_there(self, name, text):
        self.commit(self.there, name, text)
        sh(self.there, "push", "-q", "origin", f"HEAD:{hub_push.HUB}")

    def quietly(self, call, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            call(*args)
        return out.getvalue()

    def test_sync_fast_forwards_and_keeps_unrelated_dirty_files(self):
        self.push_there("b.txt", "other host\n")
        (self.here / "a.txt").write_text("uncommitted\n")
        self.assertIn("fast-forwarded", self.quietly(hub_push.sync))
        self.assertEqual((self.here / "b.txt").read_text(), "other host\n")
        self.assertEqual((self.here / "a.txt").read_text(), "uncommitted\n")

    def test_sync_merges_diverged_history(self):
        self.push_there("b.txt", "other host\n")
        self.commit(self.here, "c.txt", "this host\n")
        self.assertIn("merged", self.quietly(hub_push.sync))
        self.assertTrue((self.here / "b.txt").exists() and (self.here / "c.txt").exists())

    def test_sync_stops_before_a_conflict_and_changes_nothing(self):
        self.push_there("a.txt", "theirs\n")
        self.commit(self.here, "a.txt", "ours\n")
        (self.here / "d.txt").write_text("untracked work\n")
        head = sh(self.here, "rev-parse", "HEAD")
        with self.assertRaises(SystemExit) as stop:
            self.quietly(hub_push.sync)
        self.assertIn("a.txt", str(stop.exception.code))
        self.assertEqual(sh(self.here, "rev-parse", "HEAD"), head)
        self.assertEqual((self.here / "d.txt").read_text(), "untracked work\n")
        self.assertFalse((self.here / ".git" / "MERGE_HEAD").exists())

    def shard_rows(self, clone, scenarios):
        rows = [{"family": "menus", "scenario": name, "status": status} for name, status in scenarios]
        hub_push.scorecard_store.save({"version": 1, "rows": rows}, root=clone)
        sh(clone, "add", hub_push.scorecard_store.SHARD_DIR)
        sh(clone, "commit", "-q", "-m", "score rows")

    def test_sync_joins_rows_that_each_host_added_to_one_shard(self):
        self.shard_rows(self.here, [("base", "matched")])
        sh(self.here, "push", "-q", "origin", f"{hub_push.LOCAL}:{hub_push.HUB}")
        sh(self.there, "pull", "-q", "origin", hub_push.HUB)
        self.shard_rows(self.there, [("base", "matched"), ("theirs", "matched")])
        sh(self.there, "push", "-q", "origin", f"HEAD:{hub_push.HUB}")
        self.shard_rows(self.here, [("base", "matched"), ("ours", "different")])
        self.assertIn("joined scorecard rows", self.quietly(hub_push.sync))
        rows = hub_push.scorecard_store.load_at("HEAD", self.here)["rows"]
        self.assertEqual(sorted(row["scenario"] for row in rows), ["base", "ours", "theirs"])
        self.assertFalse((self.here / ".git" / "MERGE_HEAD").exists())

    def test_sync_keeps_an_uncommitted_row_in_another_shard(self):
        self.shard_rows(self.here, [("base", "matched")])
        sh(self.here, "push", "-q", "origin", f"{hub_push.LOCAL}:{hub_push.HUB}")
        sh(self.there, "pull", "-q", "origin", hub_push.HUB)
        self.shard_rows(self.there, [("base", "matched"), ("theirs", "matched")])
        sh(self.there, "push", "-q", "origin", f"HEAD:{hub_push.HUB}")
        self.shard_rows(self.here, [("base", "matched"), ("ours", "different")])
        store = hub_push.scorecard_store
        doc = store.load(root=self.here)
        doc["rows"].append({"family": "map", "scenario": "unsaved", "status": "different"})
        store.save(doc, root=self.here)
        before = sh(self.here, "rev-parse", "HEAD")
        with self.assertRaisesRegex(SystemExit, "uncommitted scorecard rows"):
            self.quietly(hub_push.sync)
        self.assertEqual(sh(self.here, "rev-parse", "HEAD"), before)
        self.assertIn("unsaved", [row["scenario"] for row in store.load(root=self.here)["rows"]])

    def change_log(self, clone, changes, start="2026-12-12"):
        path = clone / hub_push.CHANGE_LOG
        path.parent.mkdir(parents=True, exist_ok=True)
        entries = ",\n".join('    ' + json.dumps({"date": "2026-12-24", "change": c}) for c in changes)
        path.write_text('{\n  "start": "%s",\n  "changes": [\n%s\n  ],\n  "verdict": null\n}\n' % (start, entries))
        sh(clone, "add", hub_push.CHANGE_LOG)
        sh(clone, "commit", "-q", "-m", "log a change")

    def test_sync_joins_change_log_entries_that_each_host_appended(self):
        self.change_log(self.here, ["base"])
        sh(self.here, "push", "-q", "origin", f"{hub_push.LOCAL}:{hub_push.HUB}")
        sh(self.there, "pull", "-q", "origin", hub_push.HUB)
        self.change_log(self.there, ["base", "theirs"])
        sh(self.there, "push", "-q", "origin", f"HEAD:{hub_push.HUB}")
        self.change_log(self.here, ["base", "ours one", "ours two"])
        self.assertIn("change log entries", self.quietly(hub_push.sync))
        log = json.loads((self.here / hub_push.CHANGE_LOG).read_text())
        self.assertEqual([c["change"] for c in log["changes"]], ["base", "theirs", "ours one", "ours two"])
        self.assertFalse((self.here / ".git" / "MERGE_HEAD").exists())
        self.assertEqual(sh(self.here, "status", "--porcelain"), "")

    def test_sync_stops_when_the_change_log_differs_outside_its_list(self):
        self.change_log(self.here, ["base"])
        sh(self.here, "push", "-q", "origin", f"{hub_push.LOCAL}:{hub_push.HUB}")
        sh(self.there, "pull", "-q", "origin", hub_push.HUB)
        self.change_log(self.there, ["base", "theirs"], start="2026-12-13")
        sh(self.there, "push", "-q", "origin", f"HEAD:{hub_push.HUB}")
        self.change_log(self.here, ["base", "ours"], start="2026-12-14")
        head = sh(self.here, "rev-parse", "HEAD")
        with self.assertRaises(SystemExit) as stop:
            self.quietly(hub_push.sync)
        self.assertIn("outside its `changes` list", str(stop.exception.code))
        self.assertEqual(sh(self.here, "rev-parse", "HEAD"), head)
        self.assertFalse((self.here / ".git" / "MERGE_HEAD").exists())

    def test_fetch_tries_again_only_when_the_network_did_not_answer(self):
        answers = [("ssh: connect to host github.com port 22: Operation timed out", 128), ("", 0)]
        waits = []

        def fake_git(*args, check=True, timeout=None, env=None):
            stderr, code = answers.pop(0)
            return subprocess.CompletedProcess(args, code, "", stderr)

        real, hub_push.git = hub_push.git, fake_git
        try:
            self.quietly(lambda: hub_push.fetch_hub(wait=waits.append))
            self.assertEqual((waits, answers), ([hub_push.FETCH_WAITS[0]], []))
            answers[:] = [("fatal: couldn't find remote ref kuluu-main", 128), ("", 0)]
            with self.assertRaises(SystemExit):
                self.quietly(lambda: hub_push.fetch_hub(wait=waits.append))
            self.assertEqual(len(answers), 1)
        finally:
            hub_push.git = real

    def test_sync_stops_when_both_hosts_changed_one_row(self):
        self.shard_rows(self.here, [("base", "different")])
        sh(self.here, "push", "-q", "origin", f"{hub_push.LOCAL}:{hub_push.HUB}")
        sh(self.there, "pull", "-q", "origin", hub_push.HUB)
        self.shard_rows(self.there, [("base", "matched")])
        sh(self.there, "push", "-q", "origin", f"HEAD:{hub_push.HUB}")
        self.shard_rows(self.here, [("base", "missing")])
        head = sh(self.here, "rev-parse", "HEAD")
        with self.assertRaises(SystemExit) as stop:
            self.quietly(hub_push.sync)
        self.assertIn("base", str(stop.exception.code))
        self.assertEqual(sh(self.here, "rev-parse", "HEAD"), head)
        self.assertFalse((self.here / ".git" / "MERGE_HEAD").exists())

    def test_sync_refuses_to_overwrite_an_uncommitted_file(self):
        self.push_there("a.txt", "theirs\n")
        (self.here / "a.txt").write_text("uncommitted\n")
        with self.assertRaises(SystemExit):
            self.quietly(hub_push.sync)
        self.assertEqual((self.here / "a.txt").read_text(), "uncommitted\n")

    def test_sync_requires_main(self):
        sh(self.here, "checkout", "-q", "-b", "elsewhere")
        with self.assertRaises(SystemExit) as stop:
            hub_push.sync()
        self.assertIn("check out main", str(stop.exception.code))

    def test_status_reports_behind_ahead_and_branch(self):
        self.push_there("b.txt", "other host\n")
        self.commit(self.here, "c.txt", "this host\n")
        text = self.quietly(hub_push.status)
        self.assertIn("main is 1 behind and 1 ahead", text)
        self.assertIn("--sync", text)
        sh(self.here, "checkout", "-q", "-b", "elsewhere")
        self.assertIn("main worktree is on elsewhere", self.quietly(hub_push.status))

    def test_pre_push_scans_only_the_outgoing_commits(self):
        base = sh(self.here, "rev-parse", "HEAD")
        self.commit(self.here, "ok.txt", "fine\n")
        tip = sh(self.here, "rev-parse", "HEAD")
        line = f"refs/heads/main {tip} refs/heads/{hub_push.HUB} {base}"
        self.assertEqual(hub_push.pre_push([line]), 0)
        (self.here / "build").mkdir()
        self.commit(self.here, "build/out.txt", "build output\n")
        tip = sh(self.here, "rev-parse", "HEAD")
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = hub_push.pre_push([f"refs/heads/main {tip} refs/heads/new {'0' * 40}"])
        self.assertEqual(code, 1)
        self.assertIn("blocked path: build/out.txt", err.getvalue())
        self.assertEqual(hub_push.pre_push([f"(delete) {'0' * 40} refs/heads/old {base}"]), 0)

    def test_scan_stops_a_new_binary_file_and_passes_its_deletion(self):
        before = sh(self.here, "rev-parse", "HEAD")
        (self.here / "a.xyz").write_bytes(b"\0\1\2")
        sh(self.here, "add", "a.xyz")
        sh(self.here, "commit", "-q", "-m", "add a binary")
        self.assertEqual(hub_push.scan(before), ["binary file: a.xyz"])
        added = sh(self.here, "rev-parse", "HEAD")
        sh(self.here, "rm", "-q", "a.xyz")
        sh(self.here, "commit", "-q", "-m", "delete it")
        self.assertEqual(hub_push.scan(added), [])
        self.assertEqual(hub_push.scan(before), ["binary file in an earlier commit: a.xyz"])

    def test_scan_stops_a_blocked_path_that_a_later_commit_deletes(self):
        before = sh(self.here, "rev-parse", "HEAD")
        (self.here / "build").mkdir()
        self.commit(self.here, "build/out.txt", "build output\n")
        sh(self.here, "rm", "-q", "build/out.txt")
        sh(self.here, "commit", "-q", "-m", "delete it")
        self.assertEqual(hub_push.scan(before), ["blocked path in an earlier commit: build/out.txt"])

    def test_scan_stops_a_commit_that_kept_conflict_markers(self):
        base = sh(self.here, "rev-parse", "HEAD")
        self.commit(self.here, "rows.json", '{\n<<<<<<< HEAD\n "a": 1\n=======\n "a": 2\n>>>>>>> other\n}\n')
        self.assertEqual(hub_push.scan(base), ["merge conflict marker in rows.json (resolve the merge, then commit)"])
        self.commit(self.here, "rows.json", '{\n "a": 1\n}\n')
        self.assertEqual(hub_push.scan(base), [])
        self.commit(self.here, "notes.md", "A conflict looks like this:\n<<<<<<< HEAD\n")
        self.assertEqual(hub_push.scan(base), [])

    def test_doc_warnings_name_code_added_under_a_kept_doc_and_do_not_stop_the_push(self):
        self.commit(self.here, "lib.rs", "/// Adds one.\nfn add_one() {}\n")
        base = sh(self.here, "rev-parse", "HEAD")
        self.commit(self.here, "lib.rs", "/// Adds one.\nfn add_two() {}\nfn add_one() {}\n")
        self.assertEqual(hub_push.doc_warnings(base),
                         ["lib.rs:2 code added after a doc comment: fn add_two() {}"])
        self.commit(self.here, "lib.rs", "/// Adds two.\nfn add_two() {}\n/// Adds one.\nfn add_one() {}\n")
        self.assertEqual(hub_push.doc_warnings(base), [])


if __name__ == "__main__":
    unittest.main()
