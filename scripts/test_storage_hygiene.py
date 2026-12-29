"""Protect reusable artifacts and active compilers during cache maintenance."""

import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import storage_hygiene as hygiene


@unittest.skipUnless(os.name == "posix", "POSIX file locks")
class CachePolicy(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.workspace = Path(self.temp.name).resolve()
        self.target = self.workspace / "target"
        self.profile = self.target / "debug"
        self.profile.mkdir(parents=True)
        for name in hygiene.LOCKS:
            (self.profile / name).touch()

    def cache(self, profile=None):
        path = (profile or self.profile) / "incremental" / "crate" / "state.bin"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"state" * 4096)
        return path

    def run_policy(self, **kwargs):
        return hygiene.maintain([self.target], workspace=self.workspace, min_free=0, **kwargs)

    def test_report_preserves_cache_and_creates_no_lock(self):
        cache = self.cache()
        result = self.run_policy(cap=0)
        self.assertTrue(cache.exists())
        self.assertEqual(result["removed_bytes"], 0)
        self.assertTrue(result["profiles"][0]["actions"])
        for name in hygiene.GLOBAL_LOCKS:
            self.assertFalse((self.target / name).exists())

    def test_under_cap_retains_cache(self):
        cache = self.cache()
        self.run_policy(apply=True, cap=hygiene.GIB)
        self.assertTrue(cache.exists())

    def test_over_cap_preserves_dependencies_fingerprints_and_executables(self):
        cache = self.cache()
        for name in ["deps/old.rlib", ".fingerprint/unit/lib.json", "build/unit/out/data", "kuluu", "examples/old"]:
            path = self.profile / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("preserve")
            os.utime(path, (1, 1))
        result = self.run_policy(apply=True, cap=0)
        self.assertFalse(cache.exists())
        self.assertGreater(result["removed_bytes"], 0)
        self.assertEqual((self.profile / "deps/old.rlib").read_text(), "preserve")
        self.assertTrue((self.profile / ".fingerprint/unit/lib.json").exists())
        self.assertTrue((self.profile / "build/unit/out/data").exists())
        self.assertTrue((self.profile / "kuluu").exists())
        self.assertTrue((self.profile / "examples/old").exists())

    def test_each_cargo_lock_prevents_deletion(self):
        for name in hygiene.LOCKS:
            with self.subTest(lock=name):
                cache = self.cache()
                with hygiene.exclusive(self.profile / name):
                    started = time.monotonic()
                    result = self.run_policy(apply=True, cap=0)
                self.assertLess(time.monotonic() - started, 1)
                self.assertTrue(cache.exists())
                self.assertIn("busy", result["profiles"][0]["skipped"])

    def test_older_cargo_lock_alone_is_respected(self):
        (self.profile / ".cargo-build-lock").unlink()
        (self.profile / ".cargo-artifact-lock").unlink()
        cache = self.cache()
        with hygiene.exclusive(self.profile / ".cargo-lock"):
            self.run_policy(apply=True, cap=0)
        self.assertTrue(cache.exists())

    def test_pressure_can_reclaim_an_under_budget_cache(self):
        cache = self.cache()
        result = hygiene.maintain([self.target], workspace=self.workspace, apply=True,
                                 cap=hygiene.GIB, min_free=2 ** 80)
        self.assertFalse(cache.exists())
        self.assertGreater(result["removed_bytes"], 0)

    def test_nested_profiles_share_one_budget(self):
        first = self.cache()
        nested = self.target / "idx-check/debug"
        nested.mkdir(parents=True)
        (nested / ".cargo-build-lock").touch()
        second = self.cache(nested)
        cap = max(hygiene.allocated(self.profile / "incremental"), hygiene.allocated(nested / "incremental"))
        result = self.run_policy(apply=True, cap=cap)
        self.assertEqual(len(result["profiles"]), 2)
        self.assertLessEqual(result["incremental_remaining_estimate"], cap)
        self.assertEqual(sum(p.exists() for p in [first, second]), 1)

    def test_release_cache_is_preserved(self):
        release = self.target / "release"
        release.mkdir()
        (release / ".cargo-build-lock").touch()
        cache = self.cache(release)
        self.run_policy(apply=True, cap=0)
        self.assertTrue(cache.exists())

    def test_symlinked_cache_cannot_delete_its_target(self):
        outside = self.workspace / "evidence"
        outside.mkdir()
        (outside / "keep").write_text("keep")
        (self.profile / "incremental").symlink_to(outside, target_is_directory=True)
        result = self.run_policy(apply=True, cap=0)
        self.assertTrue((outside / "keep").exists())
        self.assertIn("symlink", result["profiles"][0]["skipped"])

    def test_symlinked_root_and_external_root_are_refused(self):
        alias = self.workspace / "alias"
        alias.symlink_to(self.target, target_is_directory=True)
        for root in [alias, self.workspace.parent, self.workspace]:
            with self.subTest(root=root), self.assertRaises(ValueError):
                hygiene.maintain([root], workspace=self.workspace, apply=True)

    def test_symlinked_lock_is_refused(self):
        lock = self.profile / ".cargo-build-lock"
        lock.unlink()
        lock.symlink_to(self.profile / ".cargo-lock")
        cache = self.cache()
        self.run_policy(apply=True, cap=0)
        self.assertTrue(cache.exists())

    def test_inner_symlink_is_unlinked_without_following(self):
        self.cache()
        outside = self.workspace / "keep"
        outside.mkdir()
        (outside / "evidence").write_text("keep")
        (self.profile / "incremental/link").symlink_to(outside, target_is_directory=True)
        self.run_policy(apply=True, cap=0)
        self.assertTrue((outside / "evidence").exists())

    def test_optional_example_pruning_has_an_age_boundary(self):
        examples = self.profile / "examples"
        examples.mkdir()
        for name in ["old", "new"]:
            (examples / name).write_text(name)
        os.utime(examples / "old", (1, 1))
        self.run_policy(apply=True, cap=hygiene.GIB, example_days=3)
        self.assertFalse((examples / "old").exists())
        self.assertTrue((examples / "new").exists())

    def test_invalid_thresholds_cannot_delete(self):
        cache = self.cache()
        with self.assertRaises(ValueError):
            self.run_policy(apply=True, cap=-1)
        self.assertTrue(cache.exists())

    def test_network_or_unknown_filesystem_is_refused(self):
        cache = self.cache()
        with patch.object(hygiene, "local_filesystem", return_value=False):
            with self.assertRaisesRegex(ValueError, "filesystem"):
                self.run_policy(apply=True, cap=0)
        self.assertTrue(cache.exists())

    def test_concurrent_maintenance_is_nonblocking(self):
        cache = self.cache()
        for name in (".target-hygiene.lock", ".storage-hygiene.lock"):
            with self.subTest(name), hygiene.exclusive(self.target / name, create=True):
                result = self.run_policy(apply=True, cap=0)
                self.assertTrue(cache.exists())
                self.assertIn("active", result["skipped"][0])

    def test_maintenance_holds_the_old_and_new_lock_names(self):
        self.cache()

        def both_held(path, workspace):
            for name in (".target-hygiene.lock", ".storage-hygiene.lock"):
                with self.assertRaises(hygiene.Busy), hygiene.exclusive(self.target / name):
                    pass

        with patch.object(hygiene, "remove_cache", side_effect=both_held) as remove:
            self.run_policy(apply=True, cap=0)
        remove.assert_called_once()


class CargoWrapper(unittest.TestCase):
    def setUp(self):
        # Cargo is mocked here, so a test must not queue behind this host's builds for a slot.
        self.enterContext(patch.dict(os.environ, {"KULUU_BUILD_SLOTS": "0"}))

    def load(self):
        spec = importlib.util.spec_from_file_location("cargo_wrapper", Path(__file__).with_name("cargo.py"))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module

    def test_status_and_arguments_are_preserved(self):
        module = self.load()
        args = ["cargo.py", "test", "-p", "kuluu", "--", "--exact", "test_name"]
        with patch("sys.argv", args), patch.object(hygiene, "automatic") as automatic:
            with patch.object(module.subprocess, "call", return_value=101) as call:
                self.assertEqual(module.main(), 101)
        self.assertEqual(call.call_args.args[0], ["cargo", *args[1:]])
        self.assertEqual(automatic.call_count, 2)

    def test_help_does_not_clean(self):
        module = self.load()
        with patch("sys.argv", ["cargo.py", "--help"]), patch.object(hygiene, "automatic") as automatic:
            with patch.object(module.subprocess, "call", return_value=0):
                self.assertEqual(module.main(), 0)
        automatic.assert_not_called()

    def test_maintenance_failure_does_not_hide_cargo_result(self):
        module = self.load()
        with patch("sys.argv", ["cargo.py", "check"]), contextlib.redirect_stderr(io.StringIO()):
            with patch.object(hygiene, "cargo_roots", side_effect=ValueError("unsupported")):
                with patch.object(module.subprocess, "call", return_value=7):
                    self.assertEqual(module.main(), 7)

    def test_storage_timeout_preserves_cargo_status(self):
        import build_storage
        module = self.load()
        with patch.object(build_storage, "run", side_effect=subprocess.TimeoutExpired("cargo metadata", 30)):
            with patch("sys.argv", ["cargo.py", "check"]), contextlib.redirect_stderr(io.StringIO()):
                with patch.object(module.subprocess, "call", return_value=7):
                    self.assertEqual(module.main(), 7)

    def test_cli_target_override_and_runtime_separator(self):
        metadata = {"workspace_root": str(hygiene.ROOT), "target_directory": str(hygiene.ROOT / "target"),
                    "build_directory": str(hygiene.ROOT / "target")}
        response = subprocess.CompletedProcess([], 0, stdout=json.dumps(metadata))
        with patch.object(hygiene.subprocess, "run", return_value=response):
            roots = hygiene.cargo_roots(["test", "--target-dir", "target/idx-test", "--", "--target-dir", "/outside"])
        self.assertEqual(roots, [hygiene.ROOT / "target/idx-test"])

    def test_recent_sweep_is_repeated_only_when_it_can_help(self):
        with tempfile.TemporaryDirectory() as temporary:
            stamp = Path(temporary) / "storage-sweep.json"
            usage = lambda free: patch.object(hygiene.shutil, "disk_usage", return_value=SimpleNamespace(free=free))
            gib = hygiene.GIB
            with patch.object(hygiene, "sweep_stamp", return_value=stamp):
                self.assertTrue(hygiene.sweep_due(60 * gib, clock=lambda: 1000))
                hygiene.record_sweep({"removed_bytes": 0, "free_after": 50 * gib}, clock=lambda: 1000)
                with usage(100 * gib):
                    self.assertFalse(hygiene.sweep_due(60 * gib, clock=lambda: 1100))
                    self.assertTrue(hygiene.sweep_due(60 * gib, clock=lambda: 1000 + hygiene.SWEEP_INTERVAL))
                with usage(49 * gib):
                    self.assertFalse(hygiene.sweep_due(60 * gib, clock=lambda: 1100))
                with usage(45 * gib):
                    self.assertTrue(hygiene.sweep_due(60 * gib, clock=lambda: 1100))
                hygiene.record_sweep({"removed_bytes": gib, "free_after": 50 * gib}, clock=lambda: 1000)
                with usage(50 * gib):
                    self.assertTrue(hygiene.sweep_due(60 * gib, clock=lambda: 1100))

    def test_shared_policy_receives_cargo_arguments(self):
        result = {"removed_bytes": 0, "free_after": 100 * hygiene.GIB, "limits_unmet": False}
        import build_storage
        with patch.object(build_storage, "run", return_value=result) as run, \
                patch.object(hygiene, "sweep_due", return_value=True), patch.object(hygiene, "record_sweep") as record:
            hygiene.automatic(["check"])
        run.assert_called_once_with(apply=True, arguments=["check"])
        record.assert_called_once_with(result)
        with patch.object(build_storage, "run") as run, patch.object(hygiene, "sweep_due", return_value=False):
            hygiene.automatic(["check"])
        run.assert_not_called()

    def test_protected_skip_diagnostic_does_not_claim_observed_excess(self):
        import build_storage
        result = {"removed_bytes": 0, "free_after": 100 * hygiene.GIB,
                  "limits_unmet": True, "budget_coverage_unproven": True}
        output = io.StringIO()
        with patch.object(build_storage, "run", return_value=result), contextlib.redirect_stderr(output), \
                patch.object(hygiene, "sweep_due", return_value=True), patch.object(hygiene, "record_sweep"):
            hygiene.automatic(["check"])
        self.assertIn("budget coverage unproven", output.getvalue())
        self.assertNotIn("limits unmet", output.getvalue())

    def test_invalid_configuration_cannot_block_cargo(self):
        module = self.load()
        with patch.dict(os.environ, {"KULUU_INCREMENTAL_CAP_GIB": "inf"}):
            with patch("sys.argv", ["cargo.py", "check"]), contextlib.redirect_stderr(io.StringIO()):
                with patch.object(module.subprocess, "call", return_value=7):
                    self.assertEqual(module.main(), 7)


@unittest.skipUnless(os.name == "posix" and shutil.which("cargo"), "Cargo and POSIX locks")
class CargoIntegration(unittest.TestCase):
    def test_active_build_is_protected_and_cached_outputs_survive(self):
        with tempfile.TemporaryDirectory(prefix="kuluu-hygiene-cargo-") as directory:
            workspace = Path(directory).resolve()
            (workspace / "src").mkdir()
            (workspace / "src/lib.rs").write_text("pub fn value() -> u8 { 1 }\n")
            (workspace / "Cargo.toml").write_text(
                '[package]\nname="hygiene-fixture"\nversion="0.0.0"\nedition="2021"\n'
            )
            (workspace / "build.rs").write_text('''fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    std::fs::write("ready", "ready").unwrap();
    while !std::path::Path::new("release").exists() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
''')
            target = workspace / "target"
            environment = os.environ.copy()
            environment["CARGO_TARGET_DIR"] = str(target)
            environment["CARGO_BUILD_BUILD_DIR"] = str(target)
            process = subprocess.Popen(["cargo", "build", "--offline"], cwd=workspace,
                                       env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                deadline = time.monotonic() + 30
                while not (workspace / "ready").exists() and process.poll() is None and time.monotonic() < deadline:
                    time.sleep(.05)
                self.assertTrue((workspace / "ready").exists(), "Cargo fixture did not start")
                cache = target / "debug/incremental/probe/state"
                cache.parent.mkdir(parents=True)
                cache.write_text("preserve during compilation")
                result = hygiene.maintain([target], workspace=workspace, apply=True, cap=0, min_free=0)
                self.assertTrue(cache.exists())
                self.assertIn("busy", result["profiles"][0]["skipped"])
                import build_storage
                result = build_storage.sweep(
                    [{"path": str(target / "debug"), "owner": str(workspace), "rank": 2}],
                    config=build_storage.DEFAULTS | {"cap_gib": 0, "target_gib": 0, "min_free_gib": 0, "warm_hours": 0},
                    state=workspace / "state", apply=True,
                )
                self.assertTrue(cache.exists())
                self.assertIn("busy", result["profiles"][0]["skipped"])
            finally:
                (workspace / "release").touch()
                _, errors = process.communicate(timeout=30)
            self.assertEqual(process.returncode, 0, errors)
            library = target / "debug/libhygiene_fixture.rlib"
            modified = library.stat().st_mtime_ns
            result = hygiene.maintain([target], workspace=workspace, apply=True, cap=0, min_free=0)
            self.assertFalse(cache.exists())
            self.assertGreater(result["removed_bytes"], 0)
            rebuilt = subprocess.run(["cargo", "build", "--offline"], cwd=workspace, env=environment,
                                     capture_output=True, text=True, timeout=30)
            self.assertEqual(rebuilt.returncode, 0, rebuilt.stderr)
            self.assertNotIn("Compiling", rebuilt.stderr)
            self.assertEqual(library.stat().st_mtime_ns, modified)


if __name__ == "__main__":
    unittest.main()
