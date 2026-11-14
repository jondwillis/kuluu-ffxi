import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lease  # noqa: E402


class LeaseTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.env = mock.patch.dict(os.environ, {"KULUU_LEASE_DIR": self.directory.name}, clear=False)
        self.env.start()

    def tearDown(self):
        self.env.stop()
        self.directory.cleanup()

    def run_lease(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = lease.main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def test_first_free_candidate_and_conflict(self):
        self.assertEqual(self.run_lease("acquire", "a", "b", "--owner", "one")[1].strip(), "a")
        self.assertEqual(self.run_lease("acquire", "a", "b", "--owner", "two")[1].strip(), "b")
        code, _, err = self.run_lease("acquire", "a", "b", "--owner", "three")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("held by one", err)

    def test_reacquire_by_same_owner_and_release_rules(self):
        self.run_lease("acquire", "a", "--owner", "one")
        self.assertEqual(self.run_lease("acquire", "a", "--owner", "one")[0], 0)
        self.assertEqual(self.run_lease("release", "a", "--owner", "two")[0], lease.EXIT_HELD)
        self.assertEqual(self.run_lease("release", "a", "--owner", "two", "--force")[0], 0)
        self.assertEqual(self.run_lease("acquire", "a", "--owner", "two")[0], 0)

    def test_expired_lease_is_free(self):
        self.run_lease("acquire", "a", "--owner", "one", "--ttl", "1s")
        with mock.patch.object(lease.time, "time", return_value=lease.time.time() + 5):
            self.assertEqual(self.run_lease("acquire", "a", "--owner", "two")[0], 0)

    def test_pair_pool_is_atomic_and_prefers_registered_pairs(self):
        code, out, _ = self.run_lease("acquire", "--pool", "pair", "--owner", "one")
        self.assertEqual(code, 0)
        first = json.loads(out)
        self.assertEqual([a["side"] for a in first], ["reference", "kuluu"])
        code, out, _ = self.run_lease("acquire", "--pool", "pair", "--owner", "two")
        second = json.loads(out)
        self.assertFalse({a["account"] for a in first} & {a["account"] for a in second})

    def test_duration_parser(self):
        self.assertEqual(lease.seconds("30m"), 1800)
        with self.assertRaises(Exception):
            lease.seconds("soon")


if __name__ == "__main__":
    unittest.main()
