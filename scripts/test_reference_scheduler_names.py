import sys, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_scheduler_names as sn


def poll(*names):
    return {"names": list(names), "clock": "0.0"}


class NameTrackerTest(unittest.TestCase):
    def test_start_and_end(self):
        t = sn.NameTracker()
        e = t.update(poll(("a1", "idle")), 1.0)
        self.assertTrue(e[0]["present_at_start"])
        e = t.update(poll(("a1", "idle"), ("b2", "into")), 2.0)
        self.assertEqual([(x["event"], x["routine"], x["present_at_start"]) for x in e], [("start", "into", False)])
        e = t.update(poll(("a1", "idle")), 3.5)
        self.assertEqual((e[0]["event"], e[0]["routine"], e[0]["seconds"]), ("end", "into", 1.5))

    def test_ignore(self):
        t = sn.NameTracker(["idle"])
        self.assertEqual(t.update(poll(("a1", "idle")), 1.0), [])


if __name__ == "__main__":
    unittest.main()
