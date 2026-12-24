"""Verify the optional compiler cache selection."""

import contextlib
import io
import types
import unittest

import build_cache as cache


class BuildCache(unittest.TestCase):
    def test_installed_cache_wraps_rustc_with_storage_features_off(self):
        child = cache.environment({"HOME": "/home/agent", "PATH": "/bin"}, executable="/opt/kache")
        self.assertEqual(child["RUSTC_WRAPPER"], "/opt/kache")
        self.assertEqual(child["KACHE_CACHE_EXECUTABLES"], "false")
        self.assertEqual(child["KACHE_LOCAL_ONLY"], "1")
        for key in ("KACHE_AUTO_CLEAN_UNUSED_UNITS_DAYS", "KACHE_AUTO_CLEAN_ORPHANED_TARGETS",
                    "KACHE_AUTO_CLEAN_IDLE_TARGETS_DAYS", "KACHE_SEPARATE_CHECK_TARGETS"):
            self.assertEqual(child[key], "0")
        self.assertEqual(child["KACHE_AUTO_RECOVER_TARGETS"], "false")
        self.assertEqual(child["KACHE_CLEAN_INCREMENTAL"], "false")
        self.assertEqual(child["KACHE_INCREMENTAL_CRATES"], "kuluu")

    def test_only_the_listed_crate_keeps_incremental_state_unless_the_environment_says_otherwise(self):
        child = cache.environment({"HOME": "/home/agent", "PATH": "/bin"}, executable="/opt/kache")
        self.assertEqual(child["KACHE_ADAPTIVE_INCREMENTAL"], "false")
        loop = cache.environment({"HOME": "/home/agent", "KACHE_ADAPTIVE_INCREMENTAL": "true"}, executable="/opt/kache")
        self.assertEqual(loop["KACHE_ADAPTIVE_INCREMENTAL"], "true")

    def test_cache_directory_follows_the_platform(self):
        self.assertEqual(str(cache.cache_directory({"HOME": "/home/agent"}, "darwin")),
                         "/home/agent/Library/Caches/kuluu-kache")
        self.assertEqual(str(cache.cache_directory({"HOME": "/home/agent"}, "linux")),
                         "/home/agent/.cache/kuluu-kache")
        self.assertEqual(str(cache.cache_directory({"HOME": "/home/agent", "XDG_CACHE_HOME": "/var/cache"}, "linux")),
                         "/var/cache/kuluu-kache")

    def test_preset_values_take_precedence(self):
        base = {"HOME": "/home/agent", "KACHE_CACHE_DIR": "/elsewhere", "KACHE_MAX_SIZE": "5GiB"}
        child = cache.environment(base, executable="/opt/kache")
        self.assertEqual(child["KACHE_CACHE_DIR"], "/elsewhere")
        self.assertEqual(child["KACHE_MAX_SIZE"], "5GiB")

    def test_absent_disabled_or_replaced_wrapper_leaves_the_environment_unchanged(self):
        missing = {"HOME": "/home/agent", "PATH": "/nonexistent"}
        self.assertEqual(cache.environment(missing), missing)
        disabled = {"HOME": "/home/agent", "KULUU_BUILD_CACHE": "0"}
        self.assertEqual(cache.environment(disabled, executable="/opt/kache"), disabled)
        other = {"HOME": "/home/agent", "RUSTC_WRAPPER": "sccache"}
        self.assertEqual(cache.environment(other, executable="/opt/kache"), other)

    def test_daemon_restarts_only_when_its_size_differs_and_no_other_build_runs(self):
        env = {"RUSTC_WRAPPER": "/opt/kache", "KACHE_MAX_SIZE": "64GiB", "KACHE_CACHE_DIR": "/c"}
        result = types.SimpleNamespace(returncode=0)

        def attempt(running, idle, wrapped=True):
            calls = []
            seen = None if running is None else {"KACHE_MAX_SIZE": running}
            out = io.StringIO()
            restarted = cache.apply_daemon_size(
                env if wrapped else {"KACHE_MAX_SIZE": "64GiB"}, contextlib.nullcontext(idle),
                settings=lambda _: seen, run=lambda command, **_: calls.append(command) or result, stream=out)
            return restarted, calls, out.getvalue()

        restarted, calls, _ = attempt("20GiB", True)
        self.assertTrue(restarted)
        self.assertEqual(calls, [["/opt/kache", "daemon", "restart"]])
        restarted, calls, line = attempt("20GiB", False)
        self.assertFalse(restarted)
        self.assertEqual(calls, [])
        self.assertEqual(len(line.splitlines()), 1)
        for args in (("64gib", True), (None, True), ("20GiB", True, False)):
            restarted, calls, line = attempt(*args)
            self.assertEqual((restarted, calls, line), (False, [], ""))

    def test_daemon_settings_read_the_process_environment_for_this_cache(self):
        def run(command, **_):
            if command[:2] == ["ps", "-axo"]:
                return types.SimpleNamespace(stdout="12 /bin/kache-engine daemon run\n13 /bin/zsh -c x\n")
            return types.SimpleNamespace(stdout="/bin/kache-engine daemon run KACHE_MAX_SIZE=20GiB KACHE_CACHE_DIR=/c HOME=/h")
        self.assertEqual(cache.daemon_settings({"KACHE_CACHE_DIR": "/c"}, run=run),
                         {"KACHE_MAX_SIZE": "20GiB", "KACHE_CACHE_DIR": "/c"})
        self.assertIsNone(cache.daemon_settings({"KACHE_CACHE_DIR": "/other"}, run=run))


if __name__ == "__main__":
    unittest.main()
