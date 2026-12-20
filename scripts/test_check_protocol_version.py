import subprocess
import tempfile
import unittest
from pathlib import Path

import check_protocol_version as cpv

PIN = "    fn pin() {\n        const VERSION: u32 = {v};\n        assert_eq!(PROTOCOL_VERSION, VERSION);\n    }\n"


def source(version, history=None, pin=None):
    history = range(1, version + 1) if history is None else history
    lines = "".join(f"// v{n}: change\n" for n in history)
    return f"{lines}pub const PROTOCOL_VERSION: u32 = {version};\n" + PIN.replace("{v}", str(pin or version))


class TreeTest(unittest.TestCase):
    def test_a_consistent_tree_passes(self):
        self.assertEqual(cpv.problems(source(5)), [])

    def test_the_real_tree_passes(self):
        self.assertEqual(cpv.problems((cpv.ROOT / cpv.SOURCE).read_text()), [])

    def test_a_repeated_current_number_is_found(self):
        self.assertTrue(any("2 `// v5:`" in p for p in cpv.problems(source(5, [1, 2, 3, 4, 5, 5]))))

    def test_old_repeats_are_allowed(self):
        self.assertEqual(cpv.problems(source(5, [1, 2, 2, 3, 4, 5])), [])

    def test_a_stale_pin_is_found(self):
        self.assertTrue(any("pin test VERSION is 4" in p for p in cpv.problems(source(5, pin=4))))

    def test_a_history_above_the_constant_is_found(self):
        self.assertTrue(any("above" in p for p in cpv.problems(source(5, [1, 2, 3, 4, 5, 6]))))


class BranchTest(unittest.TestCase):
    def setUp(self):
        self.repo = Path(tempfile.mkdtemp())
        self.sh("init", "-q", "-b", "main")
        self.sh("config", "user.email", "f@example.invalid")
        self.sh("config", "user.name", "f")
        self.commit(4, "base")

    def sh(self, *args):
        return subprocess.run(["git", *args], cwd=self.repo, check=True, text=True, capture_output=True).stdout

    def commit(self, version, message):
        path = self.repo / cpv.SOURCE
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(source(version))
        self.sh("add", "-A")
        self.sh("commit", "-q", "-m", message)

    def branch(self, name, version):
        self.sh("checkout", "-q", "-b", name, "main")
        if version:
            self.commit(version, name)
        self.sh("checkout", "-q", "main")

    def test_two_bumping_branches_collide(self):
        self.branch("a", 5)
        self.branch("b", 5)
        self.branch("c", None)
        found = cpv.bumpers("main", ["a", "b", "c"], self.repo)
        self.assertEqual(found, {"a": 5, "b": 5})

    def test_one_bump_is_not_a_collision(self):
        self.branch("a", 5)
        self.branch("c", None)
        self.assertEqual(cpv.bumpers("main", ["a", "c"], self.repo), {"a": 5})

    def test_a_bump_the_base_already_made_is_a_collision(self):
        self.branch("a", 5)
        self.commit(5, "base bump")
        found = cpv.bumpers("main", ["a"], self.repo)
        self.assertEqual(cpv.behind_base("main", found, self.repo), ["a"])
        self.branch("b", 6)
        self.assertEqual(cpv.behind_base("main", cpv.bumpers("main", ["b"], self.repo), self.repo), [])


if __name__ == "__main__":
    unittest.main()
