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

    def test_release_all_keeps_the_local_server_and_session_leases(self):
        for name in ("a", "local-server:1", "session:one"):
            self.run_lease("acquire", name, "--owner", "one")
        code, out, err = self.run_lease("release", "--all", "--owner", "one")
        self.assertEqual(code, 0)
        self.assertIn("released a", out)
        self.assertIn("kept local-server:1", err)
        self.assertEqual(self.run_lease("acquire", "local-server:1", "--owner", "two")[0], lease.EXIT_HELD)
        code, out, _ = self.run_lease("release", "--all", "--include-shared", "--owner", "one")
        self.assertIn("released local-server:1", out)
        self.assertEqual(self.run_lease("acquire", "local-server:1", "--owner", "two")[0], 0)

    def test_expired_lease_is_free(self):
        self.run_lease("acquire", "a", "--owner", "one", "--ttl", "1s")
        with mock.patch.object(lease.time, "time", return_value=lease.time.time() + 5):
            self.assertEqual(self.run_lease("acquire", "a", "--owner", "two")[0], 0)

    def temp_registry(self, present):
        root = Path(self.directory.name) / "evidence"
        root.mkdir(exist_ok=True)
        accounts = []
        for name, side, pair in [("r1", "reference", "k1"), ("k1", "kuluu", "r1"),
                                 ("r2", "reference", "k2"), ("k2", "kuluu", "r2")]:
            accounts.append({"account": name, "credentials": f"{name}.json", "side": side, "pair": pair})
            if name in present:
                (root / f"{name}.json").write_text("{}")
        registry = Path(self.directory.name) / "registry.json"
        registry.write_text(json.dumps({"credentials_root": str(root), "accounts": accounts}))
        stack = contextlib.ExitStack()
        stack.enter_context(mock.patch.object(lease, "REGISTRY", registry))
        stack.enter_context(mock.patch.object(lease, "ROOT", Path("/")))
        self.addCleanup(stack.close)

    def test_pair_pool_skips_pairs_without_credential_files(self):
        self.temp_registry({"r2", "k2"})
        code, out, _ = self.run_lease("acquire", "--pool", "pair", "--owner", "one")
        self.assertEqual(code, 0)
        self.assertEqual([a["account"] for a in json.loads(out)], ["r2", "k2"])

    def test_pair_pool_needs_both_credential_files(self):
        self.temp_registry({"r1", "r2", "k2"})
        code, out, _ = self.run_lease("acquire", "--pool", "pair", "--owner", "one")
        self.assertEqual([a["account"] for a in json.loads(out)], ["r2", "k2"])

    def reserve(self, *names):
        data = json.loads(lease.REGISTRY.read_text())
        for account in data["accounts"]:
            if account["account"] in names:
                account["reserved"] = "fixture"
        lease.REGISTRY.write_text(json.dumps(data))

    def test_reserved_accounts_stay_out_of_every_pool(self):
        self.temp_registry({"r1", "k1", "r2", "k2"})
        self.reserve("r1", "k1")
        code, out, _ = self.run_lease("acquire", "--pool", "pair", "--owner", "one")
        self.assertEqual([a["account"] for a in json.loads(out)], ["r2", "k2"])
        self.assertEqual(self.run_lease("acquire", "--pool", "kuluu", "--owner", "two")[0], lease.EXIT_HELD)

    def test_account_lease_takes_a_reserved_account_once(self):
        self.temp_registry({"k1", "k2"})
        self.reserve("k1")
        code, out, _ = self.run_lease("acquire", "--account", "k1", "--owner", "seller", "--note", "tbel.17")
        self.assertEqual(code, 0)
        self.assertEqual([a["account"] for a in json.loads(out)], ["k1"])
        self.assertEqual(self.run_lease("acquire", "--account", "k1", "--owner", "other")[0], lease.EXIT_HELD)
        self.assertEqual(self.run_lease("acquire", "--account", "k1", "--owner", "seller")[0], 0)
        self.assertEqual(self.run_lease("acquire", "--pool", "pair", "--owner", "x")[0], lease.EXIT_HELD)

    def test_account_lease_rejects_unknown_and_missing_credentials(self):
        self.temp_registry({"k1"})
        self.assertEqual(self.run_lease("acquire", "--account", "nope", "--owner", "a")[0], lease.EXIT_USAGE)
        code, out, err = self.run_lease("acquire", "--account", "k2", "--owner", "a")
        self.assertEqual((code, out), (lease.EXIT_HELD, ""))
        self.assertIn("missing", err)
        self.assertIn("k2.json", err)

    def test_pool_reports_missing_credentials_on_exhaustion(self):
        self.temp_registry(set())
        for pool in ("pair", "kuluu"):
            code, out, err = self.run_lease("acquire", "--pool", pool, "--owner", "one")
            self.assertEqual(code, lease.EXIT_HELD)
            self.assertEqual(out, "")
            self.assertIn("credential files missing", err)

    def test_pair_pool_is_atomic_and_prefers_registered_pairs(self):
        self.temp_registry({"r1", "k1", "r2", "k2"})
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

    def test_reference_executable_accepts_the_main_checkout_from_a_worktree(self):
        main = Path("/tmp/kuluu-main-checkout").resolve()
        app = main / "build/reference-x/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI"
        with mock.patch.object(lease, "ROOT", Path("/tmp/kuluu-worktree")), \
                mock.patch.object(lease, "main_checkout", return_value=main):
            self.assertTrue(lease.is_reference_executable(str(app)))
            self.assertFalse(lease.is_reference_executable("/tmp/other/Final Fantasy XI.app/x"))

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


class BuildAliasTest(unittest.TestCase):
    """One build folder under its pool name and its absolute path, in a temporary lease store."""

    setUp, tearDown, run_lease = LeaseTest.setUp, LeaseTest.tearDown, LeaseTest.run_lease

    def names(self):
        return "build:idx-pool-1", f"build:{lease.main_checkout(lease.ROOT)}/target/idx-pool-1"

    def held(self):
        return json.loads(self.run_lease("list", "--json")[1])

    def store(self, **leases):
        """Write leases as an older lease.py left them: literal names, no matching."""
        record = {"note": "", "acquired": time.time(), "expires": time.time() + 600, "ttl": 600, "host": "h", "pid": 1}
        (Path(self.directory.name) / "leases.json").write_text(
            json.dumps({name: {**record, "owner": owner} for name, owner in leases.items()}))

    def test_each_form_finds_the_holder_of_the_other(self):
        short, full = self.names()
        for first, second in ((short, full), (full, short)):
            self.assertEqual(self.run_lease("acquire", first, "--owner", "one")[0], 0)
            code, _, err = self.run_lease("acquire", second, "--owner", "two")
            self.assertEqual(code, lease.EXIT_HELD)
            self.assertIn(f"{first}: held by one", err)
            self.assertEqual(self.run_lease("renew", second, "--owner", "two")[0], lease.EXIT_HELD)
            self.assertEqual(self.run_lease("release", second, "--owner", "two")[0], lease.EXIT_HELD)
            self.assertEqual(self.run_lease("release", second, "--owner", "one")[1].strip(), f"released {first}")
            self.assertEqual(self.held(), {})

    def test_one_owner_keeps_one_lease_under_either_form(self):
        short, full = self.names()
        self.run_lease("acquire", full, "--owner", "one")
        code, out, _ = self.run_lease("acquire", short, "--owner", "one")
        self.assertEqual((code, out.strip()), (0, short))
        self.assertEqual(list(self.held()), [full])
        self.assertEqual(self.run_lease("renew", short, "--owner", "one")[1].strip(), f"renewed {full}")

    def test_pool_skips_a_directory_held_by_path_and_returns_it_to_its_holder(self):
        _, full = self.names()
        self.run_lease("acquire", full, "--owner", "one")
        self.assertEqual(self.run_lease("acquire", "--pool", "build", "--owner", "two")[1].strip(), "target/idx-pool-2")
        self.assertEqual(self.run_lease("acquire", "--pool", "build", "--owner", "one")[1].strip(), "target/idx-pool-1")
        self.assertEqual(sorted(self.held()), sorted([full, "build:idx-pool-2"]))

    def test_leases_held_under_two_names_stay_with_their_owners(self):
        short, full = self.names()
        self.store(**{short: "one", full: "two"})
        for owner, name in (("one", short), ("two", full)):
            code, _, err = self.run_lease("acquire", name, "--owner", owner)
            self.assertEqual(code, 0)
            self.assertIn("same folder", err)
            self.assertEqual(self.run_lease("renew", name, "--owner", owner)[1].strip(), f"renewed {name}")
        self.assertEqual(self.run_lease("acquire", short, "--owner", "three")[0], lease.EXIT_HELD)
        self.assertEqual(self.run_lease("release", full, "--owner", "one")[1].strip(), f"released {short}")
        self.assertEqual(list(self.held()), [full])
        self.assertEqual(self.run_lease("release", "--all", "--owner", "two")[1].strip(), f"released {full}")

    def test_a_worktree_target_and_another_name_stay_apart(self):
        short, full = self.names()
        self.run_lease("acquire", short, "--owner", "one")
        other = f"build:{lease.main_checkout(lease.ROOT)}/.claude/worktrees/w/target/idx-pool-1"
        for name in (other, "build:idx-pool-2", "build:target"):
            self.assertEqual(self.run_lease("acquire", name, "--owner", "two")[0], 0, name)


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
        for resource in ["build:idx-pool-1", "reference-port:54300", "local-server", "account:a", "weather", "session:x"]:
            # The host may run a real reference on the port.
            with mock.patch.object(lease, "port_free", return_value=True):
                self.assertEqual(self.run_lease("acquire", resource, "--owner", "one")[0], 0)
        local, mirrored, shared = self.stores()
        self.assertEqual(local, {"build:idx-pool-1", "reference-port:54300", "local-server"})
        self.assertEqual(shared, {"account:a", "weather", "session:x"})
        self.assertEqual(mirrored, shared)

    def test_renew_saves_a_shared_lease(self):
        self.run_lease("acquire", "weather", "--owner", "one", "--ttl", "1m")
        self.assertEqual(self.run_lease("renew", "weather", "--owner", "one", "--ttl", "3h")[0], 0)
        shared = json.loads((self.path / "shared-leases.json").read_text())["leases"]
        self.assertGreater(shared["weather"]["expires"], lease.time.time() + 2 * 3600)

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
        self.run_lease("acquire", "weather", "--owner", "new")
        local, _, shared = self.stores()
        self.assertEqual(local, set())
        self.assertEqual(shared, {"account:a", "weather"})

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


class LockQueueTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.env = mock.patch.dict(os.environ, {"KULUU_LEASE_DIR": self.directory.name}, clear=False)
        self.env.start()
        self.procs = []

    def tearDown(self):
        for proc in self.procs:
            if proc.poll() is None:
                proc.kill()
            proc.wait()
            proc.stdout.close()
        self.env.stop()
        self.directory.cleanup()

    def run_lease(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = lease.main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def waiter(self, owner, ttl="60s", timeout="60s"):
        proc = subprocess.Popen(
            [sys.executable, str(Path(lease.__file__)), "acquire", "server:lock", "--owner", owner,
             "--ttl", ttl, "--wait", "--wait-timeout", timeout, "--poll", "0.1"],
            stdout=subprocess.PIPE, text=True)
        self.procs.append(proc)
        return proc

    def until(self, condition, limit=10):
        end = time.monotonic() + limit
        while time.monotonic() < end:
            if condition():
                return
            time.sleep(0.05)
        self.fail("condition not reached")

    def queued(self):
        return self.run_lease("queue")[1]

    def enqueue(self, owner, ttl=60, heartbeat=30):
        with lease.locked_state(lease.lease_dir()) as state:
            lease.enqueue(state, owner, ttl, "", heartbeat)

    def test_fifo_order_with_three_owners(self):
        self.assertEqual(self.run_lease("acquire", "server:lock", "--owner", "a")[0], 0)
        second = self.waiter("b")
        self.until(lambda: "queue 1: b" in self.queued())
        third = self.waiter("c")
        self.until(lambda: "queue 2: c" in self.queued())
        self.assertIsNone(second.poll())
        self.run_lease("release", "server:lock", "--owner", "a")
        self.assertEqual(second.wait(10), 0)
        self.assertIsNone(third.poll())
        self.assertIn("held by b", self.run_lease("list")[1])
        self.run_lease("release", "server:lock", "--owner", "b")
        self.assertEqual(third.wait(10), 0)
        self.assertIn("held by c", self.run_lease("list")[1])
        self.assertEqual(self.queued().strip(), "server:lock queue is empty")

    def test_position_and_eta(self):
        self.run_lease("acquire", "server:lock", "--owner", "a", "--ttl", "100s")
        self.enqueue("b", ttl=40)
        self.enqueue("c", ttl=20)
        out = self.run_lease("queue", "--owner", "c")[1]
        self.assertIn("position 2 of 2", out)
        eta = int(out.split("ETA up to ")[1].split("s")[0])
        self.assertTrue(130 <= eta <= 140, out)
        self.assertEqual(self.run_lease("queue", "--owner", "nobody")[0], 1)
        self.assertIn("server:lock queue 1: b", self.run_lease("list")[1])

    def test_waiter_prints_position_and_eta(self):
        self.run_lease("acquire", "server:lock", "--owner", "a", "--ttl", "100s")
        proc = self.waiter("b")
        self.assertRegex(proc.stdout.readline(), r"server:lock: position 1 of 1, ETA up to (9\d|100)s")

    def test_wait_timeout_leaves_the_queue(self):
        self.run_lease("acquire", "server:lock", "--owner", "a")
        code, _, err = self.run_lease("acquire", "server:lock", "--owner", "b", "--wait",
                                      "--wait-timeout", "1s", "--poll", "0.2")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("not granted within 1s", err)
        self.assertEqual(self.queued().strip(), "server:lock queue is empty")

    def test_acquire_without_wait_reports_holder_and_queue_length(self):
        self.run_lease("acquire", "server:lock", "--owner", "a")
        self.enqueue("b")
        code, _, err = self.run_lease("acquire", "server:lock", "--owner", "c")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("held by a", err)
        self.assertIn("queue length: 1", err)
        # A free lock still belongs to the owner at the head of the queue.
        self.run_lease("release", "server:lock", "--owner", "a")
        self.assertEqual(self.run_lease("acquire", "server:lock", "--owner", "c")[0], lease.EXIT_HELD)
        self.assertEqual(self.run_lease("acquire", "server:lock", "--owner", "b")[0], 0)

    def test_stale_entries_are_pruned(self):
        dead = subprocess.Popen([sys.executable, "-c", "pass"])
        dead.wait()
        self.enqueue("gone")
        self.enqueue("late", heartbeat=1)
        self.enqueue("live")
        with lease.locked_state(lease.lease_dir()) as state:
            key = lease.queue_key("gone")
            state[key] = {**state[key], "pid": dead.pid}
        with mock.patch.object(lease.time, "time", return_value=lease.time.time() + 5):
            queue = self.queued()
        self.assertNotIn("gone", queue)
        self.assertNotIn("late", queue)
        self.assertIn("queue 1: live", queue)

    def test_release_and_clear_dequeue(self):
        self.run_lease("acquire", "server:lock", "--owner", "a")
        self.enqueue("b")
        self.enqueue("c")
        self.assertIn("dequeued b", self.run_lease("release", "server:lock", "--owner", "b")[1])
        self.assertIn("cleared c", self.run_lease("clear", "server:lock", "--owner", "c")[1])
        self.assertEqual(self.queued().strip(), "server:lock queue is empty")
        self.assertIn("held by a", self.run_lease("list")[1])

    def test_enqueue_is_idempotent_and_keeps_position(self):
        self.enqueue("b")
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            first = state[lease.queue_key("b")]["enqueued_at"]
        self.enqueue("b")
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            self.assertEqual(state[lease.queue_key("b")]["enqueued_at"], first)
            self.assertEqual(len(lease.queue_of(state)), 1)

    def test_server_clock_is_retired_and_survey_alias_maps_to_the_lock(self):
        code, _, err = self.run_lease("acquire", "server-clock", "--owner", "a")
        self.assertEqual(code, 2)
        self.assertIn("server:lock", err)
        self.assertEqual(self.run_lease("acquire", "xi-survey-server", "--owner", "a")[1].strip(), "server:lock")
        code, _, err = self.run_lease("acquire", "xi-survey-server", "--owner", "b")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("server:lock: held by a", err)
        self.assertEqual(self.run_lease("release", "xi-survey-server", "--owner", "a")[0], 0)
        self.assertEqual(self.run_lease("acquire", "server:lock", "--owner", "b")[0], 0)

    def test_holder_extends_its_lease_with_others_queued(self):
        self.run_lease("acquire", "server:lock", "--owner", "a", "--ttl", "100s")
        self.enqueue("b")
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            before = state["server:lock"]["expires"]
        time.sleep(0.05)
        code, out, _ = self.run_lease("acquire", "server:lock", "--owner", "a", "--ttl", "200s")
        self.assertEqual((code, out.strip()), (0, "server:lock"))
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            self.assertGreater(state["server:lock"]["expires"], before + 50)
            self.assertEqual(state["server:lock"]["owner"], "a")

    def test_fresh_heartbeat_is_not_rewritten(self):
        self.enqueue("b", heartbeat=30)
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            first = dict(state[lease.queue_key("b")])
        self.enqueue("b", heartbeat=30)
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            self.assertEqual(state[lease.queue_key("b")], first)
        with lease.locked_state(lease.lease_dir()) as state:
            state[lease.queue_key("b")]["expires"] -= 20
        self.enqueue("b", heartbeat=30)
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            self.assertGreater(state[lease.queue_key("b")]["expires"], first["expires"] - 5)

    def test_wait_retries_a_held_result_without_a_status(self):
        calls = []

        def fake_run(args, attempts=6):
            calls.append(args)
            if len(calls) == 1:
                return lease.EXIT_HELD  # kept changing: no status set
            args.status = "granted"
            return 0

        args = lease.argparse.Namespace(wait_timeout=10, poll=0.01, owner="a")
        with mock.patch.object(lease, "run", fake_run):
            self.assertEqual(lease.wait_for_lock(args), 0)
        self.assertEqual(len(calls), 2)

    def test_interrupt_after_grant_releases_the_lease(self):
        def fake_run(args, attempts=6):
            if getattr(args, "handler", None) is lease.leave_queue:
                return real_run(args)
            args.status = "granted"
            raise KeyboardInterrupt

        real_run = lease.run
        self.run_lease("acquire", "server:lock", "--owner", "a")
        args = lease.argparse.Namespace(wait_timeout=10, poll=0.01, owner="a")
        with mock.patch.object(lease, "run", fake_run):
            self.assertEqual(lease.wait_for_lock(args), lease.EXIT_HELD)
        self.assertEqual(self.run_lease("list")[1].strip(), "no active leases")

    def test_interrupt_before_grant_keeps_another_owners_lease(self):
        real_run = lease.run
        self.run_lease("acquire", "server:lock", "--owner", "a")

        def fake_run(args, attempts=6):
            if getattr(args, "handler", None) is lease.leave_queue:
                return real_run(args)
            args.status = "waiting"
            raise KeyboardInterrupt

        args = lease.argparse.Namespace(wait_timeout=10, poll=0.01, owner="b")
        with mock.patch.object(lease, "run", fake_run):
            lease.wait_for_lock(args)
        self.assertIn("held by a", self.run_lease("list")[1])

    def test_state_without_a_queue_is_an_empty_queue(self):
        self.assertEqual(self.queued().strip(), "server:lock queue is empty")
