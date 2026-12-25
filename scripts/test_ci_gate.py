import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from unittest import mock

import ci_gate


def sh(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, text=True, capture_output=True).stdout.strip()


class WorkflowTest(unittest.TestCase):
    def test_ci_runs_every_stage_through_the_gate(self):
        workflow = (ci_gate.ROOT / ".github/workflows/ci.yml").read_text()
        called = re.findall(r"scripts/ci_gate\.py --stage ([\w-]+)", workflow)
        names = [name for name, _, _, _ in ci_gate.stages(ci_gate.ROOT)]
        self.assertEqual(sorted(called), sorted(names))
        for command in ("cargo.py clippy", "cargo.py test", "cargo.py check", "cargo fmt", "check-contracts.py"):
            self.assertNotIn(command, workflow, "a CI step runs a command outside scripts/ci_gate.py")

    def test_a_release_gate_waits_in_its_own_concurrency_group(self):
        # In a called workflow, github.workflow is the caller's name: "Release" for the release gate.
        workflow = (ci_gate.ROOT / ".github/workflows/ci.yml").read_text()
        self.assertIn("group: ci-${{ github.workflow }}-${{ github.ref }}", workflow)

    def test_enhanced_family_leaves_out_the_dlss_feature(self):
        features = ci_gate.enhanced_features(ci_gate.ROOT)[2].split(",")
        self.assertEqual(features[0], "native-window")
        self.assertIn("enhanced-targetname", features)
        self.assertNotIn("enhanced-neural-uplift", features)
        self.assertEqual(len(features), len(set(features)))


class ForDiffTest(unittest.TestCase):
    CRATES = {"kuluu-snapshot", "kuluu-render-effects", "kuluu-viewer-wasm", "ffxi-dat"}
    CLOSURE = {"kuluu-snapshot", "kuluu-viewer-wasm", "ffxi-dat"}

    def needed(self, *files):
        return ci_gate.stages_for_diff(list(files), self.CRATES, self.CLOSURE)

    def test_a_crate_in_the_wasm_closure_needs_the_wasm_stage(self):
        self.assertIn("wasm", self.needed("ffxi-dat/src/lib.rs"))

    def test_a_crate_outside_the_closure_skips_it(self):
        self.assertEqual(self.needed("kuluu-render-effects/src/a.rs"), ["fmt", "clippy"])

    def test_a_lock_file_change_needs_the_wasm_stage(self):
        self.assertEqual(self.needed("Cargo.lock"), ["clippy", "wasm"])

    def test_docs_need_no_stage(self):
        self.assertEqual(self.needed("docs/a.md", ".beads/issues.jsonl"), [])

    def test_the_real_closure_holds_the_viewer_and_its_snapshot(self):
        closure = ci_gate.wasm_closure(ci_gate.ROOT)
        self.assertLessEqual({"kuluu-viewer-wasm", "kuluu-snapshot"}, closure)
        self.assertNotIn("kuluu", closure)


class StageKeyTest(unittest.TestCase):
    def setUp(self):
        self.repo = Path(tempfile.mkdtemp())
        sh(self.repo, "init", "-q")
        sh(self.repo, "config", "user.email", "fixture@example.invalid")
        sh(self.repo, "config", "user.name", "fixture")
        self.write("scripts/ci_gate.py", "# gate\n")
        self.write("crate/src/lib.rs", 'const A: &str = include_str!(\n    "../../docs/read.json"\n);\n')
        self.write("docs/read.json", "{}\n")
        self.write("docs/record.md", "one\n")
        self.commit()
        self.cwd = os.getcwd()
        os.chdir(self.repo)

    def tearDown(self):
        os.chdir(self.cwd)

    def write(self, path, text):
        (self.repo / path).parent.mkdir(parents=True, exist_ok=True)
        (self.repo / path).write_text(text)

    def commit(self):
        sh(self.repo, "add", "-A")
        sh(self.repo, "commit", "-q", "-m", "change")
        return sh(self.repo, "rev-parse", "HEAD")

    def key(self, name="clippy", scripts_input=False):
        return ci_gate.stage_key("HEAD", name, [["cargo", name]], scripts_input)

    def test_a_file_that_rust_includes_is_an_input(self):
        self.assertEqual(ci_gate.included_paths("HEAD"), ["docs/read.json"])
        before = self.key()
        self.write("docs/read.json", '{"a": 1}\n')
        self.commit()
        self.assertNotEqual(self.key(), before)

    def test_docs_and_beads_changes_keep_the_key(self):
        before = self.key()
        self.write("docs/record.md", "two\n")
        self.write(".beads/issues.jsonl", "{}\n")
        self.commit()
        self.assertEqual(self.key(), before)

    def test_source_and_gate_changes_change_the_key(self):
        before = self.key()
        self.write("crate/src/lib.rs", "pub fn f() {}\n")
        self.commit()
        changed = self.key()
        self.assertNotEqual(changed, before)
        self.write("scripts/ci_gate.py", "# gate, changed\n")
        self.commit()
        self.assertNotEqual(self.key(), changed)

    def test_scripts_are_an_input_only_where_the_stage_reads_them(self):
        clippy, shape = self.key(), self.key("shape", scripts_input=True)
        self.write("scripts/other.py", "print()\n")
        self.commit()
        self.assertEqual(self.key(), clippy)
        self.assertNotEqual(self.key("shape", scripts_input=True), shape)

    def test_test_stages_read_the_whole_tree(self):
        before = self.key("test", scripts_input=True)
        self.write("docs/record.md", "two\n")
        self.commit()
        self.assertNotEqual(self.key("test", scripts_input=True), before)


class PrePushTest(unittest.TestCase):
    def test_only_a_push_to_the_hub_is_gated(self):
        tip, zero = "a" * 40, "0" * 40
        with mock.patch.object(ci_gate, "check", return_value=1) as check:
            self.assertEqual(ci_gate.pre_push([f"refs/heads/x {tip} refs/heads/review-ledger {zero}"]), 0)
            self.assertEqual(ci_gate.pre_push([f"(delete) {zero} refs/heads/kuluu-main {tip}"]), 0)
            check.assert_not_called()
            self.assertEqual(ci_gate.pre_push([f"refs/heads/main {tip} refs/heads/kuluu-main {zero}"]), 1)
            check.assert_called_once_with(tip)

    def test_the_environment_can_skip_one_push(self):
        with mock.patch.object(ci_gate, "check", return_value=1) as check, \
                mock.patch.dict(os.environ, {"KULUU_PUSH_GATE": "0"}):
            self.assertEqual(ci_gate.gate("HEAD"), 0)
            check.assert_not_called()


if __name__ == "__main__":
    unittest.main()
