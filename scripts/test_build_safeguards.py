"""Check failure paths that a successful local Cargo run cannot exercise."""

import contextlib
import importlib.util
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


def load(name):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Contracts(unittest.TestCase):
    def setUp(self):
        self.module = load("check-contracts")
        self.module.CONTRACTS = [(["fixture"], [], ["tests::required"])]

    def test_similar_name_cannot_replace_missing_contract(self):
        result = subprocess.CompletedProcess([], 0, stdout="tests::required_extra: test\n")
        with patch.object(self.module.subprocess, "run", return_value=result) as run:
            with self.assertRaisesRegex(SystemExit, "Missing mandatory contracts"):
                self.module.main()
        self.assertEqual(run.call_count, 1)
        self.assertEqual(run.call_args.args[0][:5], [sys.executable,
                         str(self.module.ROOT / "scripts/cargo.py"), "test", "--lib", "--locked"])

    def test_ignored_contract_is_selected_exactly_and_failure_propagates(self):
        listing = subprocess.CompletedProcess([], 0, stdout="tests::required: test\n")
        failure = subprocess.CalledProcessError(101, ["cargo", "test"])
        with patch.object(self.module.subprocess, "run", side_effect=[listing, failure]) as run:
            with self.assertRaises(subprocess.CalledProcessError):
                self.module.main()
        self.assertEqual(run.call_args.args[0][-4:], ["tests::required", "--", "--exact", "--include-ignored"])

    def test_listing_failure_cannot_pass(self):
        with patch.object(self.module.subprocess, "run", side_effect=subprocess.CalledProcessError(101, ["cargo"])):
            with self.assertRaises(subprocess.CalledProcessError):
                self.module.main()

    def test_feature_selection_and_exact_contract_arguments_are_preserved(self):
        features = ["--no-default-features", "--features", "native-window"]
        self.module.CONTRACTS = [(["fixture", "second"], features, ["tests::required"])]
        listing = subprocess.CompletedProcess([], 0, stdout="tests::required: test\n")
        with patch.object(self.module.subprocess, "run", return_value=listing) as run:
            self.module.main()
        prefix = [sys.executable, str(self.module.ROOT / "scripts/cargo.py"), "test", "--lib", "--locked",
                  "-p", "fixture", "-p", "second", *features]
        self.assertEqual(run.call_args_list[0].args[0], prefix + ["--", "--list"])
        self.assertEqual(run.call_args_list[1].args[0], prefix + ["tests::required", "--", "--exact", "--include-ignored"])


class Installs(unittest.TestCase):
    def setUp(self):
        self.module = load("check-installs")
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "game root"
        self.root.mkdir()
        (self.root / "VTABLE.DAT").touch()
        (self.root / "ROM").mkdir()

    def test_registry_and_explicit_symlink_are_deduplicated(self):
        link = Path(self.temp.name) / "alias"
        link.symlink_to(self.root, target_is_directory=True)
        listing = subprocess.CompletedProcess([], 0, stdout=str(self.root) + "\n")
        with patch.object(self.module.subprocess, "run", return_value=listing) as run:
            self.assertEqual(self.module.install_roots([str(link)]), [self.root.resolve()])
        self.assertEqual(run.call_args.args[0], [sys.executable, str(self.module.ROOT / "scripts/cargo.py"),
                         "run", "--quiet", "--locked", "-p", "ffxi-dat", "--example", "dat-installs", "--", "--roots"])

    def test_invalid_explicit_root_cannot_silently_skip(self):
        (self.root / "VTABLE.DAT").unlink()
        listing = subprocess.CompletedProcess([], 0, stdout="")
        with patch.object(self.module.subprocess, "run", return_value=listing):
            with self.assertRaisesRegex(SystemExit, "Invalid FFXI install"):
                self.module.install_roots([str(self.root)])

    def test_registry_failure_cannot_be_reported_as_missing_assets(self):
        with patch.object(self.module.subprocess, "run", side_effect=subprocess.CalledProcessError(101, ["cargo"])):
            with self.assertRaises(subprocess.CalledProcessError):
                self.module.install_roots([])

    def test_missing_assets_skip_or_fail_as_requested(self):
        with patch.object(self.module, "install_roots", return_value=[]), patch.dict(os.environ, {}, clear=True):
            with patch("sys.argv", ["check-installs"]), contextlib.redirect_stdout(io.StringIO()) as output:
                self.module.main()
            self.assertIn("Skipping", output.getvalue())
            with patch("sys.argv", ["check-installs", "--require-install"]):
                with self.assertRaisesRegex(SystemExit, "no registered installs"):
                    self.module.main()

    def test_per_install_environment_and_early_failure(self):
        environment = {"FFXI_DAT_PATH": str(self.root), "FFXI_DAT_OVERLAYS": "overlay"}
        with patch.dict(os.environ, environment, clear=True), patch("sys.argv", ["check-installs"]):
            with patch.object(self.module, "install_roots", return_value=[self.root]) as roots:
                with patch.object(self.module.subprocess, "run", side_effect=subprocess.CalledProcessError(101, ["cargo"])) as run:
                    with self.assertRaises(subprocess.CalledProcessError):
                        self.module.main()
        roots.assert_called_once_with([str(self.root)])
        self.assertEqual(run.call_count, 1)
        self.assertEqual(run.call_args.kwargs["env"]["FFXI_DAT_PATH"], str(self.root))
        self.assertNotIn("FFXI_DAT_OVERLAYS", run.call_args.kwargs["env"])

    def test_all_suites_run_for_each_root(self):
        second = Path(self.temp.name) / "second"
        calls = []

        def record(command, **kwargs):
            calls.append((command, dict(kwargs["env"])))

        with patch.dict(os.environ, {}, clear=True), patch("sys.argv", ["check-installs"]):
            with patch.object(self.module, "install_roots", return_value=[self.root, second]):
                with patch.object(self.module.subprocess, "run", side_effect=record):
                    self.module.main()
        self.assertEqual([env["FFXI_DAT_PATH"] for _, env in calls], [str(self.root)] * 3 + [str(second)] * 3)
        for command, _ in calls:
            self.assertEqual(command[:4], [sys.executable, str(self.module.ROOT / "scripts/cargo.py"), "test", "--locked"])
            self.assertEqual(command[-2:], ["--", "--nocapture"])
        self.assertEqual(calls[0][0][5], "ffxi-dat")
        self.assertIn("install_conformance", calls[1][0])
        self.assertIn("fishing_pose_clips", calls[2][0])


if __name__ == "__main__":
    unittest.main()
