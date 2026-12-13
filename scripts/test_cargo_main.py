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
import cargo


class CargoMain(unittest.TestCase):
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


if __name__ == "__main__":
    unittest.main()
