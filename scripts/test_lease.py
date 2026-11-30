import contextlib
import io
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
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

    def test_build_pool_returns_a_holder_its_directory_and_reports_exhaustion(self):
        first = self.run_lease("acquire", "--pool", "build", "--owner", "one")[1].strip()
        second = self.run_lease("acquire", "--pool", "build", "--owner", "two")[1].strip()
        self.assertEqual((first, second), ("target/idx-pool-1", "target/idx-pool-2"))
        self.assertEqual(self.run_lease("acquire", "--pool", "build", "--owner", "two")[1].strip(), second)
        self.run_lease("acquire", "--pool", "build", "--owner", "three")
        code, _, err = self.run_lease("acquire", "--pool", "build", "--owner", "four")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("build:idx-pool-1: held by one", err)

    def test_list_leaves_the_registry_file_unchanged(self):
        self.run_lease("acquire", "a", "--owner", "one", "--ttl", "1s")
        path = Path(self.directory.name) / "leases.json"
        before = path.read_bytes()
        with mock.patch.object(lease.time, "time", return_value=lease.time.time() + 5):
            self.assertEqual(self.run_lease("list")[1].strip(), "no active leases")
        self.assertEqual(path.read_bytes(), before)

    def listening_port(self):
        server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        server.bind(("127.0.0.1", 0))
        server.listen()
        self.addCleanup(server.close)
        return server, server.getsockname()[1]

    def test_port_lease_waits_for_a_busy_port(self):
        server, port = self.listening_port()
        code, _, err = self.run_lease("acquire", f"reference-port:{port}", "--owner", "one")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("port still in use", err)
        server.close()
        self.assertEqual(self.run_lease("acquire", f"reference-port:{port}", "--owner", "one")[0], 0)

    def test_holder_renews_a_port_lease_while_its_process_runs(self):
        _, port = self.listening_port()
        with mock.patch.object(lease, "port_free", return_value=True):
            self.run_lease("acquire", f"reference-port:{port}", "--owner", "one")
        self.assertEqual(self.run_lease("acquire", f"reference-port:{port}", "--owner", "one")[0], 0)

    def test_non_port_resources_skip_the_probe(self):
        self.assertIsNone(lease.port_of("server-clock"))
        self.assertIsNone(lease.port_of("account:svref1111"))
        self.assertEqual(lease.port_of("reference-port:54391"), 54391)

    def test_clear_refuses_other_owners_and_non_reference_processes(self):
        _, port = self.listening_port()
        with mock.patch.object(lease, "port_free", return_value=True):
            self.run_lease("acquire", f"reference-port:{port}", "--owner", "one")
        code, _, err = self.run_lease("clear", f"reference-port:{port}", "--owner", "two", "--yes")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("held by one", err)
        code, _, err = self.run_lease("clear", f"reference-port:{port}", "--owner", "one", "--yes")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("non-reference process", err)

    def test_clear_rejects_other_resource_kinds(self):
        self.assertEqual(self.run_lease("clear", "server-clock", "--owner", "one")[0], 2)

    def test_reference_executable_shape(self):
        app = lease.ROOT / "build/reference-november/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI"
        self.assertTrue(lease.is_reference_executable(str(app)))
        self.assertFalse(lease.is_reference_executable("/usr/bin/python3"))

    def test_session_lease_ends_with_its_launcher_on_this_host(self):
        exited = subprocess.Popen(["true"])
        exited.wait()
        with mock.patch.dict(os.environ, {"KULUU_LEASE_PID": str(exited.pid)}):
            self.run_lease("acquire", "session:gone", "account:kept", "--owner", "one")
            self.run_lease("acquire", "account:kept", "--owner", "one")
        with mock.patch.dict(os.environ, {"KULUU_LEASE_PID": str(os.getpid())}):
            self.run_lease("acquire", "session:live", "--owner", "two")
        listed = self.run_lease("list")[1]
        self.assertNotIn("session:gone", listed)
        self.assertIn("session:live", listed)
        self.assertIn("account:kept", listed)  # only session leases follow their launcher

    def test_launcher_rule_ignores_other_hosts_and_reused_pids(self):
        dead = {"host": "elsewhere", "pid": 2 ** 22 + 1, "acquired": time.time()}
        self.assertFalse(lease.launcher_gone("session:x", dead, host="here"))
        reused = {"host": "here", "pid": os.getpid(), "acquired": lease.process_start(os.getpid()) - 3600}
        self.assertTrue(lease.launcher_gone("session:x", reused, host="here"))
        reused["acquired"] = time.time()
        self.assertFalse(lease.launcher_gone("session:x", reused, host="here"))

    def test_duration_parser(self):
        self.assertEqual(lease.seconds("30m"), 1800)
        with self.assertRaises(Exception):
            lease.seconds("soon")


if __name__ == "__main__":
    unittest.main()


class SharedStoreTest(unittest.TestCase):
    """Machine-local leases stay in leases.json; shared ones go to the shared store."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.path = Path(self.directory.name)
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

    def stores(self):
        """Return (machine-local names, mirrored names, shared names)."""
        local = json.loads((self.path / "leases.json").read_text())
        shared = json.loads((self.path / "shared-leases.json").read_text())["leases"]
        return ({n for n, l in local.items() if not l.get("mirror")},
                {n for n, l in local.items() if l.get("mirror")}, set(shared))

    def test_resources_split_by_kind(self):
        for resource in ["build:idx-pool-1", "reference-port:54300", "account:a", "server-clock", "session:x"]:
            self.assertEqual(self.run_lease("acquire", resource, "--owner", "one")[0], 0)
        local, mirrored, shared = self.stores()
        self.assertEqual(local, {"build:idx-pool-1", "reference-port:54300"})
        self.assertEqual(shared, {"account:a", "server-clock", "session:x"})
        self.assertEqual(mirrored, shared)

    def test_released_shared_lease_is_not_resurrected_from_its_mirror(self):
        self.run_lease("acquire", "account:a", "--owner", "one")
        self.run_lease("release", "account:a", "--owner", "one")
        self.assertEqual(self.stores(), (set(), set(), set()))
        # Another machine releasing it leaves a stale mirror here; it must not count as held.
        self.run_lease("acquire", "account:a", "--owner", "one")
        (self.path / "shared-leases.json").write_text(json.dumps({"version": 99, "leases": {}}))
        self.assertEqual(self.run_lease("acquire", "account:a", "--owner", "two")[0], 0)

    def test_legacy_local_shared_lease_moves_to_shared_store(self):
        held = {"owner": "old", "note": "", "acquired": 0, "expires": 4e9, "host": "h", "pid": 1}
        (self.path / "leases.json").write_text(json.dumps({"account:a": held}))
        self.assertEqual(self.run_lease("acquire", "account:a", "--owner", "new")[0], lease.EXIT_HELD)
        self.run_lease("acquire", "server-clock", "--owner", "new")
        local, _, shared = self.stores()
        self.assertEqual(local, set())
        self.assertEqual(shared, {"account:a", "server-clock"})

    def test_conflict_reruns_without_duplicate_output(self):
        original = lease.FileStore.save
        calls = []

        def save_once_conflicting(store, version, leases):
            calls.append(version)
            if len(calls) == 1:
                raise lease.Conflict
            return original(store, version, leases)

        with mock.patch.object(lease.FileStore, "save", save_once_conflicting):
            code, out, _ = self.run_lease("acquire", "account:a", "--owner", "one")
        self.assertEqual((code, out), (0, "account:a\n"))
        self.assertEqual(len(calls), 2)

    def test_unreachable_store_refuses_shared_but_allows_local(self):
        def unavailable(store):
            raise lease.Unavailable("down")

        with mock.patch.object(lease.FileStore, "load", unavailable):
            self.assertEqual(self.run_lease("acquire", "build:idx-pool-1", "--owner", "one")[0], 0)
            code, _, err = self.run_lease("acquire", "account:a", "--owner", "one")
        self.assertEqual(code, 4)
        self.assertIn("unavailable", err)
