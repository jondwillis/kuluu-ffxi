"""Exercise source identity and real Cargo reuse across source roots."""

import contextlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import cargo_provenance as provenance

ROOT = Path(__file__).resolve().parents[1]
WRAPPER = ROOT / "scripts/cargo.py"


class SourceIdentity(unittest.TestCase):
    def test_metadata_preserves_resolution_flags_and_build_directory(self):
        root = ROOT.resolve()
        response = subprocess.CompletedProcess([], 0, stdout=json.dumps({
            "workspace_root": str(root), "target_directory": str(root / "target"),
            "build_directory": str(root / "target/build-cache"), "packages": [{"name": "fixture"}],
        }))
        arguments = ["+stable", "test", "--locked", "--offline", "--config", "build.jobs=2",
                     "--target-dir=target/output", "--", "--target-dir", "/runtime-argument"]
        with patch.object(provenance.subprocess, "run", return_value=response) as run:
            _, roots, packages = provenance.metadata(arguments, root)
        self.assertEqual(roots, sorted([root / "target/output", root / "target/build-cache"]))
        self.assertEqual(packages, ["fixture"])
        self.assertEqual(run.call_args.args[0], ["cargo", "+stable", "metadata", "--no-deps",
                         "--format-version", "1", "--locked", "--offline", "--config", "build.jobs=2"])

    def test_git_bytes_added_deleted_and_old_timestamps(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            subprocess.run(["git", "init", "-q", str(root)], check=True)
            path = root / "lib.rs"
            path.write_text("old")
            subprocess.run(["git", "add", "lib.rs"], cwd=root, check=True)
            first = provenance.source_digest(root)
            path.write_text("new")
            os.utime(path, ns=(1, 1))
            second = provenance.source_digest(root)
            self.assertNotEqual(first, second)
            added = root / "new.rs"
            added.write_text("new module")
            self.assertNotEqual(second, provenance.source_digest(root))
            added.unlink()
            self.assertEqual(second, provenance.source_digest(root))
            path.unlink()
            self.assertNotEqual(second, provenance.source_digest(root))

    def test_source_changes_cannot_certify_cargo(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory).resolve()
            source, target = base / "source", base / "target"
            source.mkdir()
            (source / "lib.rs").write_text("old")
            with patch.object(provenance, "metadata", return_value=(source, [target], ["fixture"])):
                with self.assertRaisesRegex(provenance.ProvenanceError, "Sources changed"):
                    with provenance.source_session([], source):
                        (source / "lib.rs").write_text("new")
            self.assertFalse((target / ".kuluu-provenance.json").exists())

    def test_only_local_fingerprints_are_removed(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory).resolve()
            profile = target / "debug"
            for package in ("local-crate", "dependency"):
                entry = profile / ".fingerprint" / (package + "-012abc")
                entry.mkdir(parents=True)
                (entry / "lib-marker").write_text("fingerprint")
            (profile / ".cargo-build-lock").touch()
            binary = profile / "local-crate"
            binary.write_bytes(b"retained binary")
            self.assertEqual(provenance.invalidate(target, {"local-crate"}), 1)
            self.assertFalse((profile / ".fingerprint/local-crate-012abc/lib-marker").exists())
            self.assertTrue((profile / ".fingerprint/dependency-012abc/lib-marker").exists())
            self.assertEqual(binary.read_bytes(), b"retained binary")

    def test_symlinked_fingerprints_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            (root / "debug").mkdir()
            (root / "elsewhere").mkdir()
            (root / "debug/.fingerprint").symlink_to(root / "elsewhere", target_is_directory=True)
            with self.assertRaises(provenance.ProvenanceError):
                provenance.invalidate(root, {"fixture"})

    def test_custom_and_cross_target_profile_discovery_is_bounded(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            wanted = {root / "debug", root / "build", root / "aarch64-apple-darwin/custom"}
            for profile in wanted | {root / "unrelated/source/deep/profile"}:
                (profile / ".fingerprint").mkdir(parents=True)
            for name, marker in (("owned", ".kuluu-provenance.lock"), ("legacy", ".rustc_info.json")):
                (root / name / "debug/.fingerprint").mkdir(parents=True)
                (root / name / marker).touch()
            (root / "aarch64-apple-darwin/CACHEDIR.TAG").touch()
            self.assertEqual(set(provenance.profiles(root)), wanted)


class WrapperContract(unittest.TestCase):
    def load(self):
        spec = importlib.util.spec_from_file_location("cargo_wrapper", WRAPPER)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module

    def test_arguments_features_runtime_separator_and_status(self):
        module = self.load()
        arguments = ["test", "-p", "fixture", "--features", "chosen", "--", "--exact", "selected"]
        with patch.object(sys, "argv", [str(WRAPPER), *arguments]):
            with patch.object(module, "managed_session", return_value=contextlib.nullcontext()):
                with patch.object(module, "source_session", return_value=contextlib.nullcontext()) as guard:
                    with patch.object(module.subprocess, "call", return_value=101) as call:
                        self.assertEqual(module.main(), 101)
        guard.assert_called_once_with(arguments, module.ROOT)
        call.assert_called_once_with(["cargo", *arguments], cwd=module.ROOT)

    def test_guard_failure_prevents_cargo(self):
        module = self.load()
        with patch.object(sys, "argv", [str(WRAPPER), "check"]):
            with patch.object(module, "managed_session", return_value=contextlib.nullcontext()):
                with patch.object(module, "source_session", side_effect=provenance.ProvenanceError("unsafe")):
                    with patch.object(module.subprocess, "call") as call:
                        self.assertEqual(module.main(), 2)
        call.assert_not_called()

    def test_help_does_not_require_metadata(self):
        module = self.load()
        with patch.object(sys, "argv", [str(WRAPPER), "--help"]):
            with patch.object(module, "managed_session", return_value=contextlib.nullcontext()):
                with patch.object(module, "source_session") as guard:
                    with patch.object(module.subprocess, "call", return_value=0):
                        self.assertEqual(module.main(), 0)
        guard.assert_not_called()

    def test_runtime_help_still_checks_compilation_provenance(self):
        module = self.load()
        with patch.object(sys, "argv", [str(WRAPPER), "test", "--", "--help"]):
            with patch.object(module, "managed_session", return_value=contextlib.nullcontext()):
                with patch.object(module, "source_session", return_value=contextlib.nullcontext()) as guard:
                    with patch.object(module.subprocess, "call", return_value=0):
                        self.assertEqual(module.main(), 0)
        guard.assert_called_once()


class CargoIntegration(unittest.TestCase):
    def setUp(self):
        # One disposable shared target is required to reproduce cross-root reuse.
        parent = ROOT / "target/cargo-provenance-tests"
        parent.mkdir(parents=True, exist_ok=True)
        self.temporary = tempfile.TemporaryDirectory(dir=parent)
        self.base = Path(self.temporary.name).resolve()
        self.addCleanup(self.temporary.cleanup)
        self.target = self.base / "shared"
        for name in ("a", "b"):
            source = self.base / name
            (source / "src").mkdir(parents=True)
            (source / "Cargo.toml").write_text(
                '[package]\nname="provenance-fixture"\nversion="0.1.0"\nedition="2021"\n'
                '[features]\nchosen=[]\n[workspace]\n')
            (source / "src/lib.rs").write_text(
                '#[test]\nfn selected() { assert!(cfg!(feature="chosen")); }\n')
            subprocess.run(["git", "init", "-q", str(source)], check=True)
            subprocess.run(["git", "add", "."], cwd=source, check=True)
            subprocess.run(["git", "-c", "user.name=Cargo fixture", "-c", "user.email=fixture@invalid",
                            "-c", "core.hooksPath=/dev/null", "commit", "-qm", "Fixture baseline"],
                           cwd=source, check=True)

    def command(self, source, *arguments):
        return [sys.executable, str(WRAPPER), *arguments,
                "--manifest-path", str(self.base / source / "Cargo.toml"), "--target-dir", str(self.target)]

    def run_cargo(self, source, *arguments, expected=0):
        result = subprocess.run(self.command(source, *arguments), cwd=ROOT, text=True,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        self.assertEqual(result.returncode, expected, result.stdout)
        return result.stdout

    def test_two_roots_old_added_module_and_same_root_dirty_edits(self):
        self.run_cargo("a", "check", "--offline")
        self.run_cargo("b", "check", "--offline")
        source = self.base / "a/src/lib.rs"
        source.write_text("pub mod added;\n")
        added = source.with_name("added.rs")
        added.write_text("pub fn broken() { missing_name; }\n")
        for path in (source, added):
            os.utime(path, ns=(1, 1))
        self.run_cargo("a", "check", "--offline", expected=101)
        added.write_text("pub fn fixed() {}\n")
        os.utime(added, ns=(1, 1))
        self.run_cargo("a", "check", "--offline")
        self.assertIn("Fresh provenance-fixture", self.run_cargo("a", "check", "--offline", "-v"))
        added.write_text("pub fn broken_again() { missing_again; }\n")
        os.utime(added, ns=(1, 1))
        self.run_cargo("a", "check", "--offline", expected=101)
        self.assertEqual(source.stat().st_mtime_ns, 1)
        self.assertEqual(added.stat().st_mtime_ns, 1)

    def test_features_and_real_test_filter(self):
        command = self.command("a", "test", "--offline", "--features", "chosen")
        result = subprocess.run([*command, "--", "--exact", "selected"], cwd=ROOT,
                                text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("1 passed", result.stdout)
        self.run_cargo("b", "test", "--offline", expected=101)

    def test_older_source_roots_execute_their_own_code(self):
        for name, value in (("a", 1), ("b", 2)):
            path = self.base / name / "src/main.rs"
            path.write_text(f'fn main() {{ println!("{value}"); }}\n')
            os.utime(path, ns=(1, 1))
        for name, value in (("a", 1), ("b", 2), ("a", 1)):
            output = self.run_cargo(name, "run", "--offline", "--quiet")
            self.assertIn(f"\n{value}\n", output)

    def test_old_build_script_changes_are_recompiled(self):
        self.run_cargo("a", "check", "--offline")
        script = self.base / "a/build.rs"
        script.write_text("fn main() { missing_build_input; }\n")
        os.utime(script, ns=(1, 1))
        self.run_cargo("a", "check", "--offline", expected=101)

    def test_unignored_custom_output_directory_is_not_a_source_input(self):
        self.target = self.base / "a/build-output"
        self.run_cargo("a", "check", "--offline")
        self.assertIn("Fresh provenance-fixture", self.run_cargo("a", "check", "--offline", "-v"))

    def test_concurrent_wrapper_waits_for_owner(self):
        self.run_cargo("a", "check", "--offline")
        with provenance.locked(self.target / ".kuluu-provenance.lock"):
            process = subprocess.Popen(self.command("b", "check", "--offline"), cwd=ROOT,
                                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            time.sleep(0.4)
            self.assertIsNone(process.poll())
        output, _ = process.communicate(timeout=60)
        self.assertEqual(process.returncode, 0, output)
        self.assertIn("Checking provenance-fixture", output)

    def test_cargo_profile_lock_blocks_invalidation(self):
        self.run_cargo("a", "check", "--offline")
        markers = list((self.target / "debug/.fingerprint").glob("*/lib-provenance_fixture"))
        self.assertTrue(markers)
        with provenance.locked(self.target / "debug/.cargo-build-lock"):
            process = subprocess.Popen(self.command("b", "check", "--offline"), cwd=ROOT,
                                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            time.sleep(0.4)
            self.assertIsNone(process.poll())
            self.assertTrue(markers[0].exists())
        output, _ = process.communicate(timeout=60)
        self.assertEqual(process.returncode, 0, output)


if __name__ == "__main__":
    unittest.main()
