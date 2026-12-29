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
OLD_TIMESTAMP_NS = 946684800_000000000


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
        # The patched vendor crates are not workspace members; only the lockfile names them here.
        self.assertLessEqual({"fixture", "cab", "bevy_framepace", "recastnavigation-rs"}, set(packages))
        self.assertEqual(run.call_args.args[0], ["cargo", "+stable", "metadata", "--no-deps",
                         "--format-version", "1", "--locked", "--offline", "--config", "build.jobs=2"])

    def test_locked_local_packages_are_those_without_a_source(self):
        with tempfile.TemporaryDirectory() as directory:
            lockfile = Path(directory) / "Cargo.lock"
            self.assertEqual(provenance.locked_local_packages(lockfile), set())
            lockfile.write_text('version = 4\n\n[[package]]\nname = "patched"\nversion = "1.0.0"\n\n'
                                '[[package]]\nname = "remote"\nversion = "1.0.0"\nsource = "registry+x"\n\n'
                                '[[patch.unused]]\nname = "unused"\nversion = "1.0.0"\n')
            self.assertEqual(provenance.locked_local_packages(lockfile), {"patched"})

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

    def test_only_local_fingerprints_are_removed_in_the_per_package_layout(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory).resolve()
            profile = target / "debug"
            for package in ("local-crate", "dependency"):
                unit = profile / "build" / package / "012abc"
                (unit / "fingerprint").mkdir(parents=True)
                (unit / "fingerprint/lib-marker").write_text("fingerprint")
                (unit / "out").mkdir()
                (unit / "out/liboutput.rlib").write_bytes(b"retained output")
            (profile / ".cargo-build-lock").touch()
            self.assertEqual(provenance.invalidate(target, {"local-crate"}), 1)
            self.assertFalse((profile / "build/local-crate/012abc/fingerprint/lib-marker").exists())
            self.assertTrue((profile / "build/local-crate/012abc/out/liboutput.rlib").exists())
            self.assertTrue((profile / "build/dependency/012abc/fingerprint/lib-marker").exists())

    def test_symlinked_fingerprints_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            (root / "debug").mkdir()
            (root / "elsewhere").mkdir()
            try:
                (root / "debug/.fingerprint").symlink_to(root / "elsewhere", target_is_directory=True)
            except OSError as error:
                if os.name != "nt" or getattr(error, "winerror", None) != 1314:
                    raise
                self.skipTest(f"Symlink privilege unavailable: {error}")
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


def fixture_markers(profile):
    """Find the fixture library's fingerprint in the layout of the installed Cargo."""
    return [*profile.glob(".fingerprint/*/lib-provenance_fixture"),
            *profile.glob("build/*/*/fingerprint/lib-provenance_fixture")]


def setUpModule():
    # These cases must not queue behind other sessions or depend on an installed compiler cache.
    # CI sets CARGO_TERM_COLOR=always; ANSI codes would split the Cargo status words that tests match.
    unittest.enterModuleContext(patch.dict(os.environ, {"KULUU_BUILD_SLOTS": "0", "KULUU_BUILD_CACHE": "0",
                                                        "CARGO_TERM_COLOR": "never"}))


class WrapperContract(unittest.TestCase):
    def load(self):
        spec = importlib.util.spec_from_file_location("cargo_wrapper", WRAPPER)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module

    def test_arguments_features_runtime_separator_and_status(self):
        module = self.load()
        arguments = ["test", "-p", "fixture", "--features", "chosen", "--", "--exact", "selected"]
        # The baseline game default would add FFXI_DAT_PATH on hosts that have that game.
        with patch.object(sys, "argv", [str(WRAPPER), *arguments]), patch.object(module, "baseline_test_game"):
            with patch.object(module, "managed_session", return_value=contextlib.nullcontext()):
                with patch.object(module, "source_session", return_value=contextlib.nullcontext()) as guard:
                    with patch.object(module.subprocess, "call", return_value=101) as call:
                        self.assertEqual(module.main(), 101)
        guard.assert_called_once_with(arguments, module.ROOT)
        call.assert_called_once_with(["cargo", *arguments], cwd=module.ROOT, env=dict(os.environ))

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
                            "-c", f"core.hooksPath={source / '.git/no-hooks'}",
                            "commit", "-qm", "Fixture baseline"],
                           cwd=source, check=True)

    def command(self, source, *arguments):
        return [sys.executable, str(WRAPPER), *arguments,
                "--manifest-path", str(self.base / source / "Cargo.toml"), "--target-dir", str(self.target)]

    def run_cargo(self, source, *arguments, expected=0):
        result = subprocess.run(self.command(source, *arguments), cwd=ROOT, text=True,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        self.assertEqual(result.returncode, expected, result.stdout)
        return result.stdout

    def start_cargo(self, source, *arguments):
        return self.start_process(self.command(source, *arguments), ROOT)

    def start_process(self, command, cwd):
        descriptor, name = tempfile.mkstemp(dir=self.base, suffix=".log")
        log = Path(name)
        self.addCleanup(log.unlink)
        with os.fdopen(descriptor, "w", encoding="utf-8") as output:
            process = subprocess.Popen(command, cwd=cwd, stdout=output,
                                       stderr=subprocess.STDOUT, text=True)

        def cleanup():
            if process.poll() is None:
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.terminate()
                    process.wait(timeout=15)

        self.addCleanup(cleanup)
        return process, log

    def wait_for(self, predicate, process, log):
        deadline = time.monotonic() + 30
        while not predicate():
            self.assertIsNone(process.poll(), log.read_text(encoding="utf-8"))
            self.assertLess(time.monotonic(), deadline, "Fixture readiness timed out")
            time.sleep(.02)

    def finish_cargo(self, process, log):
        status = process.wait(timeout=60)
        output = log.read_text(encoding="utf-8")
        self.assertEqual(status, 0, output)
        return output

    def executable(self, profile="debug"):
        suffix = ".exe" if os.name == "nt" else ""
        return self.target / profile / ("provenance-fixture" + suffix)

    def assert_executable(self, expected, profile="debug"):
        executable = self.executable(profile)
        self.assertTrue(executable.is_file(), executable)
        result = subprocess.run([str(executable)], capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), expected)

    def gated_build_script(self, source):
        (self.base / source / "build.rs").write_text(
            'use std::{env, fs, path::PathBuf, thread, time::{Duration, Instant}};\n'
            'fn main() {\n'
            ' println!("cargo:rerun-if-env-changed=PROVENANCE_FIXTURE_GATE");\n'
            ' if let Ok(directory) = env::var("PROVENANCE_FIXTURE_GATE") {\n'
            '  let gate = PathBuf::from(directory);\n'
            '  fs::write(gate.join("entered"), "ready").unwrap();\n'
            '  let deadline = Instant::now() + Duration::from_secs(30);\n'
            '  while !gate.join("release").exists() {\n'
            '   assert!(Instant::now() < deadline, "fixture gate timed out");\n'
            '   thread::sleep(Duration::from_millis(20));\n'
            '  }\n'
            ' }\n'
            '}\n')

    def start_gated_cargo(self, source, command="build"):
        gate = self.base / "gate"
        gate.mkdir()
        with patch.dict(os.environ, {"PROVENANCE_FIXTURE_GATE": str(gate)}):
            process, log = self.start_cargo(source, command, "--offline")
        self.addCleanup(lambda: (gate / "release").touch())
        self.wait_for(lambda: (gate / "entered").exists(), process, log)
        return process, log, gate

    def test_two_roots_old_added_module_and_same_root_dirty_edits(self):
        self.run_cargo("a", "check", "--offline")
        self.run_cargo("b", "check", "--offline")
        source = self.base / "a/src/lib.rs"
        source.write_text("pub mod added;\n")
        added = source.with_name("added.rs")
        added.write_text("pub fn broken() { missing_name; }\n")
        for path in (source, added):
            os.utime(path, ns=(OLD_TIMESTAMP_NS, OLD_TIMESTAMP_NS))
        self.run_cargo("a", "check", "--offline", expected=101)
        added.write_text("pub fn fixed() {}\n")
        os.utime(added, ns=(OLD_TIMESTAMP_NS, OLD_TIMESTAMP_NS))
        self.run_cargo("a", "check", "--offline")
        self.assertIn("Fresh provenance-fixture", self.run_cargo("a", "check", "--offline", "-v"))
        added.write_text("pub fn broken_again() { missing_again; }\n")
        os.utime(added, ns=(OLD_TIMESTAMP_NS, OLD_TIMESTAMP_NS))
        self.run_cargo("a", "check", "--offline", expected=101)
        self.assertEqual(source.stat().st_mtime_ns, OLD_TIMESTAMP_NS)
        self.assertEqual(added.stat().st_mtime_ns, OLD_TIMESTAMP_NS)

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
            os.utime(path, ns=(OLD_TIMESTAMP_NS, OLD_TIMESTAMP_NS))
        for name, value in (("a", 1), ("b", 2), ("a", 1)):
            self.run_cargo(name, "build", "--offline")
            self.assert_executable(str(value))
        self.run_cargo("a", "build", "--offline", "--release")
        self.assert_executable("1", "release")

    def test_concurrent_builds_publish_each_source_before_handoff(self):
        for name in ("a", "b"):
            (self.base / name / "src/main.rs").write_text(f'fn main() {{ println!("{name}"); }}\n')
        self.gated_build_script("a")
        owner, owner_log, gate = self.start_gated_cargo("a", "run")
        waiter, waiter_log = self.start_cargo("b", "build", "--offline")
        with self.assertRaises(subprocess.TimeoutExpired):
            waiter.wait(timeout=.5)
        (gate / "release").touch()
        self.assertIn("\na\n", self.finish_cargo(owner, owner_log))
        self.finish_cargo(waiter, waiter_log)
        self.assert_executable("b")
        receipt = json.loads((self.target / ".kuluu-provenance.json").read_text())
        self.assertEqual(receipt["digest"], provenance.source_digest(self.base / "b"))
        self.run_cargo("a", "build", "--offline")
        self.assert_executable("a")

    def test_real_cargo_waits_for_guard_profile_lock(self):
        self.run_cargo("a", "check", "--offline")
        profile = self.target / "debug"
        locks = [profile / name for name in (".cargo-build-lock", ".cargo-lock", ".cargo-artifact-lock")
                 if (profile / name).exists()]
        self.assertTrue(locks, "Cargo created no profile lock")
        with contextlib.ExitStack() as stack:
            for lock in locks:
                stack.enter_context(provenance.locked(lock))
            process, log = self.start_cargo("a", "check", "--offline")

            def cargo_waiting():
                return "Blocking waiting for file lock" in log.read_text(encoding="utf-8")

            self.wait_for(cargo_waiting, process, log)
            self.assertIsNone(process.poll())
        self.finish_cargo(process, log)

    def test_guard_invalidation_waits_for_real_cargo_profile_lock(self):
        self.gated_build_script("a")
        (self.base / "a/src/main.rs").write_text('fn main() {}\n')
        self.run_cargo("a", "build", "--offline")
        owner, owner_log, gate = self.start_gated_cargo("a")
        markers = fixture_markers(self.target / "debug")
        self.assertTrue(markers)
        code = ('import sys;from pathlib import Path;from cargo_provenance import invalidate;'
                'Path(sys.argv[3]).write_text("ready");'
                'invalidate(Path(sys.argv[1]), {"provenance-fixture"});'
                'Path(sys.argv[2]).write_text("invalidated")')
        completed = self.base / "invalidated"
        ready = self.base / "invalidation-ready"
        process, log = self.start_process(
            [sys.executable, "-c", code, str(self.target), str(completed), str(ready)], ROOT / "scripts")
        try:
            self.wait_for(lambda: ready.exists(), process, log)
            with self.assertRaises(subprocess.TimeoutExpired):
                process.wait(timeout=.5)
            self.assertFalse(completed.exists())
            self.assertTrue(all(marker.exists() for marker in markers))
            (gate / "release").touch()
            self.finish_cargo(owner, owner_log)
            self.finish_cargo(process, log)
            self.assertTrue(completed.exists())
            self.assertTrue(all(not marker.exists() for marker in markers))
        finally:
            (gate / "release").touch()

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

    @unittest.skipUnless(os.name == "nt", "a POSIX host takes the default slot path in every build")
    def test_the_wrapper_runs_with_default_slot_settings_on_windows(self):
        # setUpModule sets KULUU_BUILD_SLOTS=0. The release legs do not, so this case must not either.
        environment = {name: value for name, value in os.environ.items() if name != "KULUU_BUILD_SLOTS"}
        result = subprocess.run(self.command("a", "check", "--offline"), cwd=ROOT, env=environment, text=True,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("Checking provenance-fixture", result.stdout)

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
        markers = fixture_markers(self.target / "debug")
        self.assertTrue(markers)
        with provenance.locked(self.target / "debug/.cargo-build-lock"):
            process = subprocess.Popen(self.command("b", "check", "--offline"), cwd=ROOT,
                                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            time.sleep(0.4)
            self.assertIsNone(process.poll())
            self.assertTrue(markers[0].exists())
        output, _ = process.communicate(timeout=60)
        self.assertEqual(process.returncode, 0, output)


def scoped_layout(roots, graph=(), targets=None):
    """Build a Layout from synthetic metadata; `graph` holds (dependent, dependency) names."""
    base = Path("/fixture")
    packages = []
    for root in roots:
        name = Path(root).name
        packages.append({"id": name, "name": name, "source": None,
                         "manifest_path": str(base / root / "Cargo.toml"),
                         "targets": (targets or {}).get(root, [{"kind": ["lib"],
                                                               "src_path": str(base / root / "src/lib.rs")}])})
    nodes = [{"id": Path(root).name, "deps": [{"pkg": dependency} for dependent, dependency in graph
                                              if dependent == Path(root).name]} for root in roots]
    with patch.object(Path, "resolve", lambda self, strict=False: self):
        return provenance.Layout({"packages": packages, "resolve": {"nodes": nodes}}, base)


class ScopedOwnership(unittest.TestCase):
    def test_global_inputs_and_deepest_owner(self):
        layout = scoped_layout(["app", "vendor/extra"])
        self.assertEqual(layout.owner("app/src/main.rs"), "app")
        self.assertEqual(layout.owner("vendor/extra/src/lib.rs"), "vendor/extra")
        for name in ("Cargo.toml", "Cargo.lock", "app/Cargo.toml", "vendor/extra/Cargo.lock",
                     "rust-toolchain.toml", "rust-toolchain", ".cargo/config.toml", "app/.cargo/config",
                     "docs/notes.json", "vendor/README.md", "appendix/lib.rs"):
            self.assertIsNone(layout.owner(name), name)

    def test_readers_follow_path_tokens_links_and_dynamic_build_code(self):
        build = {"kind": ["custom-build"], "src_path": "/fixture/script/build.rs"}
        library = {"kind": ["lib"], "src_path": "/fixture/script/src/lib.rs"}
        layout = scoped_layout(["donor", "peer", "lonely", "script", "vendor/extra", "linked"],
                               targets={"script": [build, library]})
        texts = {
            ("peer", "peer/src/main.rs"): '#[path = "../../donor/src/shared.rs"] mod shared;',
            ("lonely", "lonely/src/lib.rs"): 'include_str!("../../docs/data.json"); "../src/own.rs"',
            ("lonely", "lonely/data.txt"): "../",
            ("script", "script/src/lib.rs"): "fn f(p: &Path) { p.parent(); }",
        }
        readers = layout.readers(texts, {("linked", "linked/vendor"): "../vendor"})
        self.assertEqual(readers["donor"], {"peer"})
        self.assertEqual(readers["vendor/extra"], {"linked"})
        self.assertEqual(readers["lonely"], set())
        texts[("script", "script/build.rs")] = 'let up = Path::new(".").parent();'
        readers = layout.readers(texts, {})
        self.assertTrue(all("script" in readers[root] for root in layout.roots if root != "script"))

    def test_affected_closes_over_readers_and_dependents(self):
        layout = scoped_layout(["base", "mid", "app", "donor", "peer", "lonely"],
                               graph=[("mid", "base"), ("app", "mid")])
        readers = {"donor": {"peer"}}
        self.assertEqual(layout.affected({"base"}, readers), {"base", "mid", "app"})
        self.assertEqual(layout.affected({"donor"}, readers), {"donor", "peer"})
        self.assertEqual(layout.everything(), {"base", "mid", "app", "donor", "peer", "lonely"})

    def test_invalidation_cause_names_packages_and_global_areas(self):
        layout = scoped_layout(["base", "lonely"])
        snapshot = SimpleSnapshot(shared="g2", owners={"base": "b2", "lonely": "l1"})
        snapshot.digest, snapshot.parts = "d2", {"docs": "x2", "scripts": "s1", "<root>": "r1"}
        receipt = {"schema": provenance.SCHEMA, "digest": "d1", "parts": {"docs": "x1", "scripts": "s1", "old": "o"},
                   "scope": {"global": "g1", "owners": {"base": "b1", "lonely": "l1"}}}
        cause = provenance.invalidation_cause
        self.assertEqual(cause({}, snapshot, layout), {"cause": "no-receipt"})
        self.assertEqual(cause({**receipt, "digest": "d2"}, snapshot, layout), {"cause": "none"})
        self.assertEqual(cause(receipt, snapshot, layout),
                         {"cause": "global", "areas": ["<root>", "docs", "old"], "packages": ["base"]})
        without_parts = {key: value for key, value in receipt.items() if key != "parts"}
        self.assertEqual(cause(without_parts, snapshot, layout), {"cause": "global", "packages": ["base"]})
        snapshot.shared = "g1"
        self.assertEqual(cause(receipt, snapshot, layout), {"cause": "package", "packages": ["base"]})
        self.assertEqual(cause(receipt, snapshot, None), {"cause": "layout"})
        self.assertEqual(cause({**receipt, "schema": 1}, snapshot, layout), {"cause": "layout"})

    def test_missing_old_or_global_receipts_invalidate_everything(self):
        layout = scoped_layout(["base", "lonely"])
        snapshot = SimpleSnapshot(shared="g", owners={"base": "b2", "lonely": "l1"})
        current = {"schema": provenance.SCHEMA, "packages": ["old"],
                   "scope": {"global": "g", "owners": {"base": "b1", "lonely": "l1"}}}
        self.assertEqual(provenance.stale_packages(current, snapshot, layout, ["base"]), {"base"})
        everything = {"base", "lonely", "old"}
        for previous in ({}, {**current, "schema": 1}, {**current, "scope": None},
                         {**current, "scope": {"global": "other", "owners": current["scope"]["owners"]}},
                         {**current, "scope": {"global": "g", "owners": {"base": "b1"}}}):
            expected = {"base", "lonely"} | set(previous.get("packages", []))
            self.assertEqual(provenance.stale_packages(previous, snapshot, layout, ["base"]), expected)
        self.assertEqual(provenance.stale_packages(current, snapshot, None, ["base"]), {"base", "old"})
        snapshot.configured = True
        self.assertEqual(provenance.stale_packages(current, snapshot, layout, ["base"]), everything)
        unchanged = SimpleSnapshot(shared="g", owners={"base": "b1", "lonely": "l1"})
        self.assertEqual(provenance.stale_packages(current, unchanged, layout, ["base"]), everything)


class ExternalReads(unittest.TestCase):
    """Which unowned files each package may read at compile time."""

    FILES = {
        "docs/a.json": "{}",
        "docs/b.md": "text",
        "vendor/inc/x.h": '#include "../../other/z.h"\n// ../../exact/src/lib.rs',
        "other/z.h": "",
        "unread/q.json": "{}",
        "root.h": "",
    }

    def reach(self, texts, links=None, unscanned=(), files=None, symlinks=()):
        build = {"kind": ["custom-build"], "src_path": "/fixture/script/build.rs"}
        library = {"kind": ["lib"], "src_path": "/fixture/script/src/lib.rs"}
        layout = scoped_layout(["exact", "code", "script", "plain", "linked", "deep/nested"],
                               targets={"script": [build, library]})
        files = self.FILES if files is None else files
        listing = provenance.Unowned(files, symlinks)

        def contents(top):
            for name, text in files.items():
                if name.startswith(top + "/"):
                    yield name, text, None

        reach, edges = provenance.external_reads(layout, texts, links or {}, set(unscanned), listing, contents)
        return {root: selectors - {None} for root, selectors in reach.items() if selectors - {None}}, edges

    def test_data_includes_reach_one_file_and_code_includes_reach_their_directories(self):
        reach, edges = self.reach({
            ("exact", "exact/src/lib.rs"): 'include_str!("../../docs/a.json"); include_str!("../../docs/none.json")',
            ("code", "code/src/lib.rs"): 'include_str!("../../vendor/inc/x.h")',
            ("plain", "plain/src/lib.rs"): 'include_str!("../../Docs/A.JSON")',
            ("deep/nested", "deep/nested/src/lib.rs"): 'include_str!("../../../unread/q.json")',
        })
        everything = provenance.EVERYTHING
        self.assertNotIn(everything, set().union(*reach.values()))
        self.assertEqual(reach["exact"], {("file", "docs/a.json")})
        self.assertEqual(reach["plain"], {("file", "docs/a.json")})
        self.assertEqual(reach["deep/nested"], {("file", "unread/q.json")})
        # The header's own include reaches `other`, and its path into `exact` makes `code` a reader of `exact`.
        self.assertEqual(reach["code"], {("area", "vendor"), ("area", "other")})
        self.assertEqual(edges["exact"], {"code"})
        self.assertEqual(edges["code"], set())

    def test_build_code_follows_its_reads(self):
        reach, _ = self.reach({("script", "script/build.rs"): 'let data = "../docs/a.json";'})
        self.assertEqual(reach, {"script": {("area", "docs")}})
        reach, _ = self.reach({("linked", "linked/src/lib.rs"): ""}, links={("linked", "linked/data"): "../docs"})
        self.assertEqual(reach, {"linked": {("area", "docs")}})

    def test_paths_that_can_lead_anywhere_reach_everything(self):
        everything = {provenance.EVERYTHING}
        cases = {
            "process": ({("script", "script/build.rs"): 'Command::new("make")'}, {}, (), "script"),
            "dynamic": ({("script", "script/build.rs"): 'Path::new(".").parent()'}, {}, (), "script"),
            "root code": ({("code", "code/src/lib.rs"): 'include_str!("../../root.h")'}, {}, (), "code"),
            "workspace": ({("exact", "exact/src/lib.rs"): 'include!("/fixture/other/z.h")'}, {}, (), "exact"),
            "undecoded": ({}, {}, ("plain",), "plain"),
            "parent": ({("code", "code/src/lib.rs"): 'include_str!("../../")'}, {}, (), "code"),
        }
        for label, (texts, links, unscanned, reader) in cases.items():
            with self.subTest(label):
                reach, edges = self.reach(texts, links, unscanned)
                self.assertEqual(reach[reader] & everything, everything)
                self.assertTrue(all(reader in edges[root] for root in edges if root != reader))
        reach, _ = self.reach({("code", "code/src/lib.rs"): 'include_str!("../../tools/x.json")'},
                              files={**self.FILES, "tools/x.json": "{}"}, symlinks=["tools"])
        self.assertEqual(reach["code"], everything)

    def test_data_paths_are_reads_only_with_build_code(self):
        # A web manifest's `"scope": "../"` names the workspace root for a browser, not for a build.
        manifest = '"scope": "../", "data": "../../docs/a.json"'
        reach, _ = self.reach({("plain", "plain/branding/site.webmanifest"): manifest})
        self.assertEqual(reach, {})
        reach, _ = self.reach({("script", "script/branding/site.webmanifest"): manifest})
        self.assertEqual(reach, {"script": {provenance.EVERYTHING, ("file", "docs/a.json")}})
        reach, _ = self.reach({("plain", "plain/askama.toml"): 'dirs = ["../docs"]'})
        self.assertEqual(reach, {"plain": {("area", "docs")}})

    def test_escapes_match_the_token_pattern(self):
        for text in ("a ../b", "x../y/../z q", "..\\a", "(../a)", "=../a", "...../a", "", "../", "a../b ../c",
                     'include_str!("../../docs/a.json")'):
            self.assertEqual(provenance.escapes(text), provenance.ESCAPE_RE.findall(text), text)


class SimpleSnapshot:
    def __init__(self, shared, owners):
        self.shared, self.owners, self.configured, self.texts, self.links = shared, owners, False, {}, {}
        self.edges = {}


SCOPED_CRATES = {
    # name: (dependencies, library source, binary source)
    "base": ((), "pub fn value() -> u32 { 1 }\n", None),
    "mid": (("base",), "pub fn value() -> u32 { base::value() * 10 }\n", None),
    "app": (("mid",), None, 'fn main() { println!("{}", mid::value()); }\n'),
    "lonely": (("vendor/extra",), "pub fn lonely() -> u32 { extra::extra() + DATA.len() as u32 }\n"
               'const DATA: &str = include_str!("../../docs/data.json");\n', None),
    "donor": ((), "pub mod shared;\n", None),
    "peer": ((), None, '#[path = "../../donor/src/shared.rs"]\nmod shared;\n'
             'fn main() { println!("{}", shared::shared()); }\n'),
    "vendor/extra": ((), "pub fn extra() -> u32 { 3 }\n", None),
}


class ScopedCargoIntegration(unittest.TestCase):
    """A real workspace whose packages share one target directory in the system temporary directory."""

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="kuluu-scoped-provenance-")
        self.addCleanup(self.temporary.cleanup)
        self.source = Path(self.temporary.name).resolve() / "workspace"
        self.target = Path(self.temporary.name).resolve() / "target"
        members = [name for name in SCOPED_CRATES if not name.startswith("vendor/")]
        self.write("Cargo.toml", '[workspace]\nresolver = "2"\nmembers = [%s]\nexclude = ["vendor/extra"]\n'
                   % ", ".join(f'"{name}"' for name in members))
        for name, (dependencies, library, binary) in SCOPED_CRATES.items():
            relative = os.path.relpath(self.source, self.source / name)
            manifest = f'[package]\nname = "{Path(name).name}"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n'
            manifest += "".join(f'{Path(d).name} = {{ path = "{relative}/{d}" }}\n' for d in dependencies)
            self.write(f"{name}/Cargo.toml", manifest)
            if library:
                self.write(f"{name}/src/lib.rs", library)
            if binary:
                self.write(f"{name}/src/main.rs", binary)
        self.write("donor/src/shared.rs", "pub fn shared() -> u32 { 5 }\n")
        self.write("README.md", "fixture\n")
        self.write("docs/data.json", "{}\n")
        self.write("docs/notes.md", "notes\n")
        self.environment = {key: value for key, value in os.environ.items() if key != "RUSTC_WRAPPER"}
        subprocess.run(["git", "init", "-q", str(self.source)], check=True)
        subprocess.run(["git", "add", "."], cwd=self.source, check=True)
        # The guard's metadata query is `--locked`, so it scopes only with an existing lockfile.
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=self.source, check=True,
                       env=self.environment, capture_output=True)
        self.first = self.build()

    def write(self, name, text, old=False):
        path = self.source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        if old:
            os.utime(path, ns=(OLD_TIMESTAMP_NS, OLD_TIMESTAMP_NS))

    def arguments(self, *extra):
        return ["build", "--offline", "--workspace", "-v", *extra,
                "--manifest-path", str(self.source / "Cargo.toml"), "--target-dir", str(self.target)]

    def build(self, expected=0, guarded=True):
        arguments = self.arguments()
        with provenance.source_session(arguments, self.source) if guarded else contextlib.nullcontext() as cause:
            self.cause = cause
            result = subprocess.run(["cargo", *arguments], cwd=self.source, env=self.environment, text=True,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120)
        self.assertEqual(result.returncode, expected, result.stdout)
        return result.stdout

    def compiled(self, output):
        names = {Path(name).name for name in SCOPED_CRATES}
        return {line.split()[1] for line in output.splitlines()
                if line.strip().startswith("Compiling") and line.split()[1] in names}

    def fresh(self, output):
        return {line.split()[1] for line in output.splitlines() if line.strip().startswith("Fresh")}

    def run_binary(self, name):
        suffix = ".exe" if os.name == "nt" else ""
        result = subprocess.run([str(self.target / "debug" / (name + suffix))], capture_output=True,
                                text=True, timeout=10, check=True)
        return result.stdout.strip()

    def test_nonmember_path_packages_are_local(self):
        layout = provenance.layout(self.arguments(), self.source, self.source)
        self.assertIn("vendor/extra", layout.roots)
        _, _, packages = provenance.metadata(self.arguments(), self.source)
        self.assertIn("extra", packages)

    def test_old_vendored_edit_rebuilds_without_resolved_metadata(self):
        with patch.object(provenance, "layout", return_value=None):
            (self.target / ".kuluu-provenance.json").unlink()
            self.build()
            self.write("vendor/extra/src/lib.rs", "pub fn extra() -> u32 { 4 }\n", old=True)
            self.assertIn("extra", self.compiled(self.build()))

    def test_old_edit_outside_the_workspace_rebuilds_its_package(self):
        self.write("../outside/Cargo.toml", '[package]\nname = "outside"\nversion = "0.1.0"\nedition = "2021"\n')
        self.write("../outside/src/lib.rs", "pub fn value() -> u32 { 1 }\n")
        manifest = self.source / "app/Cargo.toml"
        self.write("app/Cargo.toml", manifest.read_text() + 'outside = { path = "../../outside" }\n')
        self.write("app/src/main.rs", 'fn main() { println!("{}", outside::value()); }\n')
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=self.source, check=True,
                       env=self.environment, capture_output=True)
        self.build()
        self.write("../outside/src/lib.rs", "pub fn value() -> u32 { 2 }\n", old=True)
        self.build()
        self.assertEqual(self.run_binary("app"), "2")

    def test_layout_query_is_locked_and_offline(self):
        response = subprocess.CompletedProcess([], 0, stdout="{}")
        with patch.object(provenance.subprocess, "run", return_value=response) as run:
            provenance.layout(["+stable", "build", "--frozen", "--config", "x=1"], self.source, self.source)
        self.assertEqual(run.call_args.args[0], ["cargo", "+stable", "metadata", "--format-version", "1",
                                                 "--config", "x=1", "--locked", "--offline"])

    def test_stale_lockfile_is_not_written_and_falls_back(self):
        lock = self.source / "Cargo.lock"
        manifest = self.source / "app/Cargo.toml"
        self.write("app/Cargo.toml", manifest.read_text() + 'lonely = { path = "../lonely" }\n')
        before = lock.read_bytes()
        self.assertIsNone(provenance.layout(self.arguments(), self.source, self.source))
        self.assertEqual(lock.read_bytes(), before)
        # Cargo still updates the lockfile during the build, so the source check rejects it as before.
        with self.assertRaisesRegex(provenance.ProvenanceError, "Sources changed"):
            self.build()
        self.assertNotEqual(lock.read_bytes(), before)
        self.assertEqual(self.compiled(self.build()), {Path(name).name for name in SCOPED_CRATES})
        self.assertIn('"lonely"', lock.read_text().split('name = "app"')[1].split("[[package]]")[0])

    def test_old_edit_rebuilds_package_and_dependents_only(self):
        self.assertEqual(self.compiled(self.first), {Path(name).name for name in SCOPED_CRATES})
        self.assertEqual(self.compiled(self.build()), set())
        self.write("base/src/lib.rs", "pub fn value() -> u32 { 2 }\n", old=True)
        self.assertIn("base", self.fresh(self.build(guarded=False)))
        output = self.build()
        self.assertEqual(self.compiled(output), {"base", "mid", "app"})
        self.assertTrue({"lonely", "extra", "donor", "peer"} <= self.fresh(output))
        self.assertEqual(self.run_binary("app"), "20")

    def test_old_new_module_rebuilds_its_package(self):
        self.write("mid/src/lib.rs", "pub mod added;\npub fn value() -> u32 { added::scale() }\n", old=True)
        self.write("mid/src/added.rs", "pub fn scale() -> u32 { missing_name }\n", old=True)
        self.assertIn("missing_name", self.build(expected=101))
        self.write("mid/src/added.rs", "pub fn scale() -> u32 { 7 }\n", old=True)
        output = self.build()
        self.assertEqual(self.compiled(output), {"mid", "app"})
        self.assertTrue({"base", "lonely", "donor", "peer"} <= self.fresh(output))
        self.assertEqual(self.run_binary("app"), "7")

    def test_cross_package_reader_and_nonmember_dependency(self):
        self.write("donor/src/shared.rs", "pub fn shared() -> u32 { 6 }\n", old=True)
        output = self.build()
        self.assertEqual(self.compiled(output), {"donor", "peer"})
        self.assertEqual(self.run_binary("peer"), "6")
        self.write("vendor/extra/src/lib.rs", "pub fn extra() -> u32 { 4 }\n", old=True)
        self.assertEqual(self.compiled(self.build()), {"extra", "lonely"})

    def test_global_inputs_invalidate_every_package(self):
        everything = {Path(name).name for name in SCOPED_CRATES}
        changes = (
            ("Cargo.toml", (self.source / "Cargo.toml").read_text() + "# comment\n"),
            ("lonely/Cargo.toml", (self.source / "lonely/Cargo.toml").read_text() + "# comment\n"),
            (".cargo/config.toml", "[term]\nverbose = false\n"),
        )
        for name, text in changes:
            with self.subTest(name=name):
                self.write(name, text, old=True)
                self.assertEqual(self.compiled(self.build()), everything)
        lock = self.source / "Cargo.lock"
        # Cargo keeps a supported older lockfile version, so this edit survives the build.
        self.write("Cargo.lock", lock.read_text().replace("version = 4", "version = 3"), old=True)
        self.assertIn("version = 3", lock.read_text())
        self.assertEqual(self.compiled(self.build()), everything)
        self.assertIn("version = 3", lock.read_text())

    def test_unread_files_outside_packages_keep_fingerprints_and_receipts(self):
        receipt = self.target / ".kuluu-provenance.json"
        recorded = receipt.read_bytes()
        for name, text in (("README.md", "changed\n"), ("docs/notes.md", "changed\n"), ("docs/new.json", "{}")):
            with self.subTest(name=name):
                self.write(name, text, old=True)
                output = self.build()
                self.assertEqual(self.cause, {"cause": "none"})
                self.assertEqual(self.compiled(output), set())
                self.assertEqual(receipt.read_bytes(), recorded)

    def test_read_files_outside_packages_invalidate_their_readers(self):
        self.write("docs/data.json", "[1, 2, 3]\n", old=True)
        self.assertIn("lonely", self.fresh(self.build(guarded=False)))
        output = self.build()
        self.assertEqual(self.cause["cause"], "package")
        self.assertEqual(self.compiled(output), {"lonely"})
        self.assertTrue({"base", "mid", "app", "extra", "donor", "peer"} <= self.fresh(output))

    def test_unread_edits_during_cargo_keep_the_receipt(self):
        receipt = self.target / ".kuluu-provenance.json"
        with provenance.source_session(self.arguments(), self.source):
            self.write("docs/notes.md", "edited during the build\n", old=True)
        self.assertTrue(receipt.exists())
        self.assertEqual(self.compiled(self.build()), set())
        self.assertEqual(self.cause, {"cause": "none"})
        with self.assertRaisesRegex(provenance.ProvenanceError, "Sources changed"):
            with provenance.source_session(self.arguments(), self.source):
                self.write("docs/data.json", "[4]\n", old=True)
        self.assertFalse(receipt.exists())

    def test_sources_changed_during_cargo_drop_the_receipt(self):
        receipt = self.target / ".kuluu-provenance.json"
        self.assertEqual(json.loads(receipt.read_text())["schema"], provenance.SCHEMA)
        with self.assertRaisesRegex(provenance.ProvenanceError, "Sources changed"):
            with provenance.source_session(self.arguments(), self.source):
                self.write("lonely/src/lib.rs", "pub fn lonely() -> u32 { 9 }\n", old=True)
        self.assertFalse(receipt.exists())
        self.assertEqual(self.compiled(self.build()), {Path(name).name for name in SCOPED_CRATES})


if __name__ == "__main__":
    unittest.main()
