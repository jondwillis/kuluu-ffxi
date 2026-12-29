#!/usr/bin/env python3
"""Verify the Rust layout hook, publish check, and merge driver in a scratch repository."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hub_push  # noqa: E402
import rust_format  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "rust_format.py"
MESSY = "fn  main( ){let a=1;\n    println!(\"{}\",a);}\n"
CLEAN = "fn main() {\n    let a = 1;\n    println!(\"{}\", a);\n}\n"


def sh(cwd, *args, check=True):
    return subprocess.run(["git", *args], cwd=cwd, check=check, capture_output=True, text=True)


@unittest.skipUnless(rust_format.rustfmt_path(), "rustfmt is not installed")
class RustFormatTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "repo"
        self.repo.mkdir()
        sh(self.repo, "init", "-q", "-b", "main")
        for key, value in (("user.email", "test@invalid"), ("user.name", "test"), ("commit.gpgsign", "false")):
            sh(self.repo, "config", key, value)
        hooks = self.repo / "hooks"
        hooks.mkdir()
        (hooks / "pre-commit").write_text(f'#!/bin/sh\nexec python3 "{SCRIPT}" --pre-commit\n')
        (hooks / "pre-commit").chmod(0o755)
        sh(self.repo, "config", "core.hooksPath", str(hooks))
        (self.repo / "seed.txt").write_text("seed\n")
        sh(self.repo, "add", "seed.txt")
        sh(self.repo, "commit", "-q", "-m", "seed")
        self.cwd = os.getcwd()
        os.chdir(self.repo)

    def tearDown(self):
        os.chdir(self.cwd)
        self.tmp.cleanup()

    def write(self, name, text):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def committed(self, name, revision="HEAD"):
        return sh(self.repo, "show", f"{revision}:{name}").stdout

    def status(self):
        return sh(self.repo, "status", "--short", "--untracked-files=no").stdout

    def test_a_staged_commit_holds_the_layout_and_leaves_a_clean_tree(self):
        self.write("a.rs", MESSY)
        sh(self.repo, "add", "a.rs")
        sh(self.repo, "commit", "-q", "-m", "add")
        self.assertEqual(self.committed("a.rs"), CLEAN)
        self.assertEqual((self.repo / "a.rs").read_text(), CLEAN)
        self.assertEqual(self.status(), "")

    def test_fix_without_paths_takes_only_the_files_that_differ_from_the_hub(self):
        for name in ("old.rs", "vendor/v.rs"):
            self.write(name, MESSY)
        sh(self.repo, "add", ".")
        sh(self.repo, "commit", "-q", "--no-verify", "-m", "hub")
        sh(self.repo, "update-ref", "refs/remotes/origin/kuluu-main", "HEAD")
        self.write("committed.rs", MESSY)
        sh(self.repo, "add", "committed.rs")
        sh(self.repo, "commit", "-q", "--no-verify", "-m", "branch")
        self.write("untracked.rs", MESSY)
        self.assertEqual(rust_format.fix([]), ["committed.rs", "untracked.rs"])
        self.assertEqual((self.repo / "old.rs").read_text(), MESSY)
        self.assertEqual(rust_format.fix([], every=True), ["old.rs"])
        self.assertEqual((self.repo / "vendor/v.rs").read_text(), MESSY)

    def test_commit_all_holds_the_layout(self):
        self.write("a.rs", CLEAN)
        sh(self.repo, "add", "a.rs")
        sh(self.repo, "commit", "-q", "-m", "add")
        self.write("a.rs", MESSY)
        sh(self.repo, "commit", "-q", "-a", "-m", "edit")
        self.assertEqual(self.committed("a.rs"), CLEAN)
        self.assertEqual(self.status(), "")

    def test_unstaged_edits_in_the_working_file_survive(self):
        self.write("a.rs", MESSY)
        sh(self.repo, "add", "a.rs")
        later = MESSY + "fn later( ){}\n"
        self.write("a.rs", later)
        sh(self.repo, "commit", "-q", "-m", "add")
        self.assertEqual(self.committed("a.rs"), CLEAN)
        self.assertEqual((self.repo / "a.rs").read_text(), later)

    def test_a_path_commit_formats_the_file_and_asks_for_a_second_run(self):
        self.write("a.rs", CLEAN)
        sh(self.repo, "add", "a.rs")
        sh(self.repo, "commit", "-q", "-m", "add")
        self.write("a.rs", MESSY.replace("a=1", "a=2"))
        first = sh(self.repo, "commit", "-q", "-m", "edit", "--", "a.rs", check=False)
        self.assertNotEqual(first.returncode, 0)
        self.assertIn("run the commit again", first.stderr)
        sh(self.repo, "commit", "-q", "-m", "edit", "--", "a.rs")
        self.assertEqual(self.committed("a.rs"), CLEAN.replace("a = 1", "a = 2"))
        self.assertEqual(self.status(), "")

    def test_vendor_files_and_unparsable_files_pass_unchanged(self):
        broken = "fn main( {\n"
        self.write("vendor/dep/lib.rs", MESSY)
        self.write("broken.rs", broken)
        sh(self.repo, "add", "vendor", "broken.rs")
        sh(self.repo, "commit", "-q", "-m", "add")
        self.assertEqual(self.committed("vendor/dep/lib.rs"), MESSY)
        self.assertEqual(self.committed("broken.rs"), broken)

    def test_the_publish_scan_names_an_unformatted_file_until_it_is_fixed(self):
        sh(self.repo, "branch", "base")
        self.write("a.rs", MESSY)
        self.write("b.rs", CLEAN)
        sh(self.repo, "add", "a.rs", "b.rs")
        sh(self.repo, "commit", "-q", "--no-verify", "-m", "add")
        self.assertEqual(rust_format.unformatted("base"), ["a.rs"])
        self.assertTrue(any("a.rs" in problem and "rustfmt" in problem for problem in hub_push.scan("base")))
        self.assertEqual(rust_format.fix([]), ["a.rs"])
        sh(self.repo, "commit", "-q", "-a", "-m", "format")
        self.assertEqual(hub_push.scan("base"), [])

    def test_a_branch_from_before_a_format_change_merges_clean(self):
        body = "".join(f"fn  f{n}( ){{let a={n};\n    println!(\"{{}}\",a);}}\n" for n in range(12))
        self.write(".gitattributes", "*.rs merge=rustfmt\n")
        self.write("a.rs", body)
        sh(self.repo, "add", ".gitattributes", "a.rs")
        sh(self.repo, "commit", "-q", "--no-verify", "-m", "old layout")
        sh(self.repo, "config", "merge.rustfmt.driver", f'python3 "{SCRIPT}" --merge-driver %O %A %B %P')
        sh(self.repo, "checkout", "-q", "-b", "work")
        self.write("a.rs", body.replace("let a=7;", "let a=70;"))
        sh(self.repo, "commit", "-q", "--no-verify", "-a", "-m", "edit in the old layout")
        sh(self.repo, "checkout", "-q", "main")
        rust_format.fix([])
        sh(self.repo, "commit", "-q", "-a", "-m", "format")
        self.assertEqual(hub_push.conflicts("work"), [])
        sh(self.repo, "merge", "-q", "--no-edit", "work")
        merged = (self.repo / "a.rs").read_text()
        self.assertIn("let a = 70;", merged)
        self.assertEqual(rust_format.formatted(merged.encode()).decode(), merged)
        self.assertEqual(rust_format.unformatted("HEAD~1"), [])


if __name__ == "__main__":
    unittest.main()
