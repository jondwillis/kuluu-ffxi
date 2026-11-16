"""Verify the optional compiler cache selection."""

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


if __name__ == "__main__":
    unittest.main()
