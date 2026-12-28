#!/usr/bin/env python3
"""Regression checks for reference_frames.py."""
import contextlib
import io
from pathlib import Path
import subprocess
import tempfile
import unittest

import reference_frames

ENTRY = {
    "path": "artifacts/a-w1/title.png",
    "pin": "4cb22de1",
    "game": "30261102_0",
    "settings": "baseline, 1280x720",
    "date": "2026-12-25",
    "record": "docs/record.json",
    "note": "Title menu, cursor on Select Character",
}


class ReferenceFramesTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.index = self.root / "index.json"

    def run_tool(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = reference_frames.main(["--index", str(self.index), *argv])
        return code, out.getvalue() + err.getvalue()

    def add(self, surface="lobby/title", **change):
        entry = dict(ENTRY, **change)
        flags = [part for key, value in entry.items() for part in (f"--{key}", value)]
        return self.run_tool("add", "--surface", surface, *flags)

    def test_merge_keeps_the_frames_of_both_sides(self):
        def git(*argv, code=0):
            result = subprocess.run(
                ["git", "-C", str(self.root), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *argv],
                capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, code, result.stderr + result.stdout)

        def commit(name):
            git("add", "index.json")
            git("commit", "-qm", name)

        git("init", "-qb", "ours")
        self.assertEqual(self.add()[0], 0)
        commit("base")
        self.assertNotEqual(self.run_tool("merge")[0], 0)
        git("checkout", "-qb", "theirs")
        self.add(path="artifacts/a-w2/theirs.png")
        self.add("map/zone", path="artifacts/a-w2/map.png")
        commit("theirs")
        git("checkout", "-q", "ours")
        self.add(path="artifacts/a-w3/ours.png")
        commit("ours")
        git("merge", "theirs", code=1)
        self.assertEqual(self.run_tool("merge")[0], 0)
        surfaces = reference_frames.load(self.index)
        self.assertEqual(
            [row["path"] for row in surfaces["lobby/title"]],
            [ENTRY["path"], "artifacts/a-w3/ours.png", "artifacts/a-w2/theirs.png"])
        self.assertEqual(len(surfaces["map/zone"]), 1)

    def test_find_without_an_entry_says_none_stored(self):
        self.assertEqual(self.run_tool("find", "lobby"), (0, "none stored\n"))

    def test_find_matches_the_surface_then_the_note(self):
        self.assertEqual(self.add()[0], 0)
        self.add("hud/chat", path="artifacts/a-w1/chat.png", note="Chat log beside the title box")
        code, out = self.run_tool("find", "title")
        self.assertEqual(code, 0)
        self.assertIn("lobby/title: artifacts/a-w1/title.png", out)
        self.assertNotIn("chat.png", out)
        self.assertIn("chat.png", self.run_tool("find", "chat", "log")[1])
        self.assertIn("title.png", self.run_tool("find", "cursor", "character")[1])
        self.assertIn("chat.png", self.run_tool("find", "chat log")[1])

    def test_add_keeps_surfaces_sorted_and_one_entry_per_line(self):
        self.add("lobby/title")
        self.add("config/global")
        self.add("lobby/title", path="artifacts/a-w1/title2.png")
        lines = self.index.read_text().splitlines()
        self.assertEqual(sum('"path"' in line for line in lines), 3)
        self.assertLess(lines.index('  "config/global": ['), lines.index('  "lobby/title": ['))
        self.assertEqual(len(reference_frames.load(self.index)["lobby/title"]), 2)

    def test_add_refuses_paths_that_do_not_last(self):
        for path in (
            "docs/title.png",
            "/Users/x/artifacts/a-w1/title.png",
            "artifacts/../build/title.png",
            "artifacts/../title.png",
            "build/a-w1/title.png",
            "artifacts/a-w1/build/title.png",
            ".claude/worktrees/a-w1/artifacts/title.png",
        ):
            code, out = self.add(path=path)
            self.assertEqual((code, "refused" in out), (1, True), path)
        self.assertFalse(self.index.exists())

    def test_add_refuses_a_duplicate_a_bad_date_and_a_bad_record(self):
        self.assertEqual(self.add()[0], 0)
        before = self.index.read_text()
        self.assertEqual(self.add()[0], 1)
        self.assertEqual(self.add(path="artifacts/a-w1/b.png", date="25 Dec")[0], 1)
        self.assertEqual(self.add(path="artifacts/a-w1/b.png", record="notes.json")[0], 1)
        self.assertEqual(self.add(path="artifacts/a-w1/b.png", note=" ")[0], 1)
        self.assertEqual(self.index.read_text(), before)
        self.assertEqual(self.add("lobby/roster")[0], 0)

    def test_check_warns_about_a_missing_frame_and_exits_zero(self):
        self.add()
        self.add(path="artifacts/a-w1/gone.png")
        frame = self.root / ENTRY["path"]
        frame.parent.mkdir(parents=True)
        frame.write_bytes(b"png")
        code, out = self.run_tool("check", "--root", str(self.root))
        self.assertEqual(code, 0)
        self.assertIn("warning: lobby/title: artifacts/a-w1/gone.png", out)
        self.assertNotIn("title.png is not", out)
        self.assertIn("2 entries, 1 surfaces, 1 not on this host", out)

    def test_the_tracked_index_is_in_the_written_layout(self):
        tracked = reference_frames.DEFAULT_INDEX
        surfaces = reference_frames.load(tracked)
        rebuilt = {}
        for name, rows in surfaces.items():
            for row in rows:
                reference_frames.add_entry(rebuilt, name, row)
        self.assertEqual(reference_frames.dump(rebuilt), tracked.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
