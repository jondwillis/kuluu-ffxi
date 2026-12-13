import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import trial_timing as tt  # noqa: E402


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

if __name__ == "__main__":
    unittest.main()
