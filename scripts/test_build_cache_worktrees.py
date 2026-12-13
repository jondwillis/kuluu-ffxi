"""Verify that the build environment and cache measurement do not depend on the worktree path."""

import json
import tempfile
import unittest
from pathlib import Path

import build_cache as cache
import build_slots as slots

# Values that legitimately name the worktree.
ALLOWED = {"CARGO_TARGET_DIR", "PWD", "OLDPWD", "BEADS_ACTOR"}


def child_environment(root):
    base = {"HOME": "/home/agent", "PATH": "/bin", "PWD": root, "CARGO_TARGET_DIR": f"{root}/target",
            "KULUU_BUILD_SLOTS": "0"}
    with slots.session(["build"], base) as environment:
        return cache.environment(environment, executable="/opt/kache")


class WorktreeEnvironment(unittest.TestCase):
    def test_environment_matches_across_worktree_paths(self):
        first, second = "/work/tree-one", "/other/place/tree-two"
        one, two = child_environment(first), child_environment(second)
        strip = lambda env: {k: v for k, v in env.items() if k not in ALLOWED}
        self.assertEqual(strip(one), strip(two))
        for root, env in ((first, one), (second, two)):
            leaked = [k for k, v in env.items() if k not in ALLOWED and root in str(v)]
            self.assertEqual(leaked, [])


class Measurement(unittest.TestCase):
    def write_events(self, directory, events):
        with open(Path(directory, "events.jsonl"), "a", encoding="utf-8") as log:
            for event in events:
                log.write(json.dumps(event) + "\n")

    def test_counts_only_this_builds_events_for_this_worktree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = str(Path(directory).resolve())
            environment = {"KACHE_CACHE_DIR": directory, "RUSTC_WRAPPER": "/opt/kache"}
            self.write_events(directory, [{"root": root, "result": "miss", "compile_time_ms": 9000}])
            mark = cache.events_mark(environment)
            self.write_events(directory, [
                {"root": root, "result": "local_hit"}, {"root": root, "result": "local_hit"},
                {"root": root, "result": "miss", "compile_time_ms": 4000},
                {"root": root, "result": "passthrough"}, {"root": "/elsewhere", "result": "miss"}])
            statistics = cache.build_statistics(environment, root, mark)
            self.assertEqual(statistics, {"hits": 2, "misses": 1, "miss_compile_s": 4.0})

    def test_absent_cache_measures_nothing(self):
        self.assertIsNone(cache.build_statistics({"HOME": "/x"}, "/x", 0))
        self.assertEqual(cache.measurement(None, True), {})

    def test_fresh_worktree_with_low_hit_rate_gets_one_line(self):
        low = cache.measurement({"hits": 5, "misses": 95, "miss_compile_s": 700.0}, True)
        self.assertEqual(low["cache_hit_rate"], 0.05)
        self.assertIn("build cache: fresh worktree restored 5 of 100", cache.low_hit_notice(low))
        warm = cache.measurement({"hits": 5, "misses": 95, "miss_compile_s": 700.0}, False)
        self.assertIsNone(cache.low_hit_notice(warm))
        served = cache.measurement({"hits": 90, "misses": 10, "miss_compile_s": 5.0}, True)
        self.assertIsNone(cache.low_hit_notice(served))
        small = cache.measurement({"hits": 0, "misses": 3, "miss_compile_s": 5.0}, True)
        self.assertIsNone(cache.low_hit_notice(small))

    def test_empty_or_missing_target_is_fresh(self):
        with tempfile.TemporaryDirectory() as directory:
            self.assertTrue(cache.target_is_fresh(directory))
            self.assertTrue(cache.target_is_fresh(Path(directory, "absent")))
            Path(directory, ".rustc_info.json").write_text("{}")
            Path(directory, "debug", "build").mkdir(parents=True)
            self.assertTrue(cache.target_is_fresh(directory))
            Path(directory, "debug", "build", "bevy").mkdir()
            self.assertFalse(cache.target_is_fresh(directory))

    def test_cache_fields_reach_the_build_times_log(self):
        with tempfile.TemporaryDirectory() as directory:
            slots.record_times(Path(directory), ["build"], {}, 1.0, 2.0, extras={"cache_hit_rate": 0.1})
            entry = json.loads(Path(directory, slots.TIMES).read_text())
            self.assertEqual(entry["cache_hit_rate"], 0.1)

    def test_limit_holds_the_working_set(self):
        self.assertEqual(cache.MAX_SIZE, "64GiB")


if __name__ == "__main__":
    unittest.main()
