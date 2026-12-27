import subprocess
import tempfile
import unittest
from pathlib import Path

from build_commit import VARIABLE, build_commit, is_optimized, stamp


class BuildCommitTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / "Cargo.toml").write_text('[workspace.package]\nversion = "1.2.3"\n')
        (self.root / "notes.md").write_text("a\n")
        self.git("init", "-q")
        self.git("add", ".")
        self.git("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false",
                 "commit", "-qm", "one", "--no-verify")
        self.commit = self.git("rev-parse", "--short=9", "HEAD")

    def git(self, *arguments):
        return subprocess.run(["git", "-C", str(self.root), *arguments], check=True, capture_output=True,
                              text=True).stdout.strip()

    def test_only_the_matching_tag_is_a_release(self):
        self.assertEqual(build_commit(self.root), self.commit)
        self.git("tag", "v1.2.2")
        self.assertEqual(build_commit(self.root), self.commit)
        self.git("tag", "v1.2.3")
        self.assertEqual(build_commit(self.root), "release")

    def test_changed_build_inputs_are_marked_and_notes_are_not(self):
        self.git("tag", "v1.2.3")
        (self.root / "notes.md").write_text("b\n")
        self.assertEqual(build_commit(self.root), "release")
        with (self.root / "Cargo.toml").open("a") as file:
            file.write("# edit\n")
        self.assertEqual(build_commit(self.root), f"{self.commit}-modified")

    def test_no_repository_gives_no_commit(self):
        with tempfile.TemporaryDirectory() as empty:
            self.assertEqual(build_commit(Path(empty)), "")

    def test_only_optimized_builds_are_stamped_and_a_caller_wins(self):
        self.assertTrue(is_optimized(["build", "--release"]))
        self.assertTrue(is_optimized(["build", "--profile", "dist"]))
        self.assertFalse(is_optimized(["build", "-p", "kuluu"]))
        debug, given, release = {}, {VARIABLE: "release"}, {}
        stamp(debug, ["build"], self.root)
        stamp(given, ["build", "--release"], self.root)
        stamp(release, ["build", "--release"], self.root)
        self.assertEqual((debug, given[VARIABLE], release[VARIABLE]), ({}, "release", self.commit))


if __name__ == "__main__":
    unittest.main()
