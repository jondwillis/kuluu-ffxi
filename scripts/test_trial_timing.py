import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import trial_timing as tt  # noqa: E402


_TIMING_SAVED = {}
_TIMING_TMP = None


def setUpModule():
    """Keep every test out of the real trial timing log."""
    global _TIMING_TMP
    _TIMING_TMP = tempfile.TemporaryDirectory()
    for name in ("KULUU_TRIAL_TIMING_DIR", "KULUU_TRIAL_TIMING"):
        _TIMING_SAVED[name] = os.environ.pop(name, None)
    os.environ["KULUU_TRIAL_TIMING_DIR"] = _TIMING_TMP.name


def tearDownModule():
    for name, value in _TIMING_SAVED.items():
        if value is None:
            os.environ.pop(name, None)
        else:
            os.environ[name] = value
    _TIMING_TMP.cleanup()


class T(unittest.TestCase):
    def test_roundtrip(self):
        d=tempfile.mkdtemp(); env={"KULUU_TRIAL_TIMING_DIR":d}
        tt.record("admit",3,env,kind="kuluu"); tt.record("admit",5,env); tt.record("step",1,env,verb="wait")
        t=tt.summarise(tt.load(d)); self.assertEqual(t[0]["group"],"admit"); self.assertEqual(t[0]["total"],8.0)
        self.assertEqual(tt.summarise(tt.load(d),"verb")[1]["group"],"step:wait")
    def test_off(self):
        d=tempfile.mkdtemp(); tt.record("x",1,{"KULUU_TRIAL_TIMING_DIR":d,"KULUU_TRIAL_TIMING":"off"}); self.assertEqual(os.listdir(d),[])

    def test_default_log_is_the_main_checkout_even_from_a_worktree(self):
        main = tt.main_checkout()
        self.assertEqual(tt.log_dir({}), main / "build" / "trial-timing")
        self.assertNotIn(".claude/worktrees", str(tt.log_dir({})))
        self.assertEqual(tt.log_dir({"KULUU_TRIAL_TIMING_DIR": "/x"}), Path("/x"))

    def test_migrate_strays_is_crash_safe_and_counts_rows(self):
        root = Path(tempfile.mkdtemp()); out = Path(tempfile.mkdtemp())
        a = root / "wt-a" / "build" / "trial-timing"; a.mkdir(parents=True)
        (a / "2026-01-01.jsonl").write_text('{"at":1}\n\n{"at":2}\n')
        b = root / "wt-b" / "build" / "trial-timing"; b.mkdir(parents=True)
        (b / "2026-01-02.jsonl.migrating").write_text('{"at":3}\n')  # left by a crash
        self.assertEqual(tt.migrate_strays(out, root), 3)
        self.assertEqual(tt.migrate_strays(out, root), 0)
        self.assertTrue((a / "2026-01-01.jsonl.migrated").exists())
        self.assertTrue((b / "2026-01-02.jsonl.migrated").exists())
        self.assertEqual(len(tt.load(out)), 3)

    def test_main_checkout_is_cached(self):
        self.assertIs(tt.main_checkout(), tt.main_checkout())
        self.assertGreaterEqual(tt.main_checkout.cache_info().hits, 1)

if __name__ == "__main__":
    unittest.main()
