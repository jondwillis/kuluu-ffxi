"""Verify the cargo.py wiring between the build, the cache measurement, and the build-times log."""

import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import build_slots as slots
import build_storage
import cargo
import storage_hygiene as hygiene


class CargoMain(unittest.TestCase):
    def test_relative_game_path_becomes_absolute(self):
        environment = {"FFXI_DAT_PATH": "build/game-installs/x"}
        with contextlib.redirect_stderr(io.StringIO()) as note:
            cargo.absolute_game_path(environment)
        self.assertEqual(environment["FFXI_DAT_PATH"], os.path.abspath("build/game-installs/x"))
        self.assertIn("made absolute", note.getvalue())
        fixed = {"FFXI_DAT_PATH": "/abs/x"}
        cargo.absolute_game_path(fixed)
        self.assertEqual(fixed, {"FFXI_DAT_PATH": "/abs/x"})
        cargo.absolute_game_path({})

    def test_a_test_run_without_a_game_path_reads_the_baseline_game(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "reference").mkdir()
            (root / "reference/baseline.json").write_text(json.dumps({"game": "build/game-installs/g"}))
            (root / "build/game-installs/g").mkdir(parents=True)
            environment = {}
            with contextlib.redirect_stderr(io.StringIO()) as note:
                cargo.baseline_test_game(environment, ["test", "-p", "x", "--lib"], root)
            self.assertEqual(environment["FFXI_DAT_PATH"], str((root / "build/game-installs/g").resolve()))
            self.assertIn("baseline game", note.getvalue())
            chosen = {"FFXI_DAT_PATH": "/abs/other"}
            cargo.baseline_test_game(chosen, ["test"], root)
            self.assertEqual(chosen, {"FFXI_DAT_PATH": "/abs/other"})
            built = {}
            cargo.baseline_test_game(built, ["build", "-p", "kuluu"], root)
            self.assertEqual(built, {})
            missing = {}
            (root / "build/game-installs/g").rmdir()
            cargo.baseline_test_game(missing, ["test"], root)
            self.assertEqual(missing, {})

    def test_extras_filled_after_the_build_reach_record_times(self):
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory, "cache")
            leases = Path(directory, "leases")
            cache.mkdir()
            leases.mkdir()
            root = str(Path(cargo.ROOT).resolve())

            def fake_cargo(command, **_):
                with open(cache / "events.jsonl", "a", encoding="utf-8") as log:
                    for result in ("local_hit", "miss"):
                        log.write(json.dumps({"root": root, "result": result, "compile_time_ms": 2000}) + "\n")
                return 0

            def cached(environment):
                child = dict(environment)
                child.update({"RUSTC_WRAPPER": "/opt/kache", "KACHE_CACHE_DIR": str(cache)})
                return child

            environment = {**os.environ, "KULUU_LEASE_DIR": str(leases), "KULUU_BUILD_SLOTS": "1"}
            with mock.patch.object(sys, "argv", ["cargo.py", "build"]), \
                    mock.patch.dict(os.environ, environment, clear=True), \
                    mock.patch.object(cargo, "managed_session", lambda *a, **k: contextlib.nullcontext()), \
                    mock.patch.object(cargo, "source_session", lambda *a, **k: contextlib.nullcontext()), \
                    mock.patch.object(cargo, "cache_environment", cached), \
                    mock.patch.object(cargo, "apply_daemon_size", lambda *a, **k: False), \
                    mock.patch.object(slots, "wait_for_load", lambda *a, **k: (0.0, True)), \
                    mock.patch.object(cargo.subprocess, "call", fake_cargo):
                self.assertEqual(cargo.main(), 0)
            entry = json.loads(Path(leases, slots.TIMES).read_text().splitlines()[-1])
            self.assertEqual((entry["cache_hits"], entry["cache_misses"]), (1, 1))
            self.assertEqual(entry["cache_hit_rate"], 0.5)
            self.assertIn("fresh_target", entry)


class OutputPin(unittest.TestCase):
    def test_a_test_run_pins_its_target_until_cargo_returns(self):
        with tempfile.TemporaryDirectory() as directory:
            leases = Path(directory, "leases")
            held = {}

            def fake_cargo(command, **_):
                held[command[1]] = hygiene.live_markers(leases / build_storage.RUNNING_TESTS)
                return 0

            environment = {**os.environ, "KULUU_LEASE_DIR": str(leases), "KULUU_BUILD_SLOTS": "1",
                           "CARGO_TARGET_DIR": str(Path(directory, "target"))}
            for command in ("test", "build"):
                with mock.patch.object(sys, "argv", ["cargo.py", command]), \
                        mock.patch.dict(os.environ, environment, clear=True), \
                        mock.patch.object(cargo, "managed_session", lambda *a, **k: contextlib.nullcontext()), \
                        mock.patch.object(cargo, "source_session", lambda *a, **k: contextlib.nullcontext()), \
                        mock.patch.object(cargo, "cache_environment", dict), \
                        mock.patch.object(cargo, "apply_daemon_size", lambda *a, **k: False), \
                        mock.patch.object(cargo, "build_statistics", lambda *a, **k: {}), \
                        mock.patch.object(cargo, "measurement", lambda *a, **k: {}), \
                        mock.patch.object(slots, "wait_for_load", lambda *a, **k: (0.0, True)), \
                        mock.patch.object(slots, "lower_priority", lambda level: level), \
                        mock.patch.object(cargo.subprocess, "call", fake_cargo), \
                        contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(cargo.main(), 0)
            self.assertEqual([target for _, target in held["test"]], [str(Path(directory, "target").resolve())])
            self.assertEqual(held["build"], [])
            self.assertEqual(list((leases / build_storage.RUNNING_TESTS).iterdir()), [])


class LibHint(unittest.TestCase):
    def test_a_filtered_package_test_without_a_target_kind_gets_the_hint(self):
        for options in (["test", "-p", "kuluu-render", "menu_help"],
                        ["test", "--features", "native-window", "-p", "kuluu", "chat", "--no-fail-fast"],
                        ["+nightly", "t", "-p", "ffxi-event", "magic"]):
            self.assertIn("--lib", cargo.lib_hint(options) or "", options)

    def test_scoped_unfiltered_and_other_commands_get_no_hint(self):
        for options in (["test", "-p", "kuluu-render", "--lib", "menu_help"],
                        ["test", "-p", "kuluu-render", "--test", "pins", "menu"],
                        ["test", "-p", "kuluu-render"],
                        ["test", "--workspace", "menu"],
                        ["test", "menu"],
                        ["check", "-p", "kuluu-render"],
                        ["build", "-p", "kuluu", "--features", "relay"]):
            self.assertIsNone(cargo.lib_hint(options), options)


if __name__ == "__main__":
    unittest.main()
