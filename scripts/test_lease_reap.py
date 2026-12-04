import argparse
import contextlib
import io
import json
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lease  # noqa: E402
import lease_reap  # noqa: E402


class ReapTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.env = mock.patch.dict(os.environ, {"KULUU_LEASE_DIR": self.directory.name}, clear=False)
        self.env.start()
        self.ran = []

    def tearDown(self):
        self.env.stop()
        self.directory.cleanup()

    def lease(self, *argv):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            return lease.main(list(argv)), out.getvalue()

    def state(self):
        return json.loads(self.lease("list", "--json")[1])

    def reap(self, *argv, later=3600, running=None, run=None, alive=None, kill=None):
        parser = argparse.ArgumentParser()
        lease_reap.add_arguments(parser)
        args = parser.parse_args(argv)
        out = io.StringIO()

        def fake_run(command, **_):
            self.ran.append(command[2:])
            return SimpleNamespace(returncode=0, stdout="", stderr="")

        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = lease_reap.command(args, lease, run=run or fake_run, now=time.time() + later,
                                      running=running or {}, alive=alive or (lambda pid: False),
                                      kill=kill or (lambda pid, sig: None))
        return code, out.getvalue()

    def record_client(self, pid, actor, kind="kuluu"):
        directory = Path(self.directory.name) / "client-launches"
        directory.mkdir(exist_ok=True)
        (directory / f"{pid}.json").write_text(json.dumps({"pid": pid, "kind": kind, "at": time.time(), "actor": actor}))

    def test_acquire_renew_and_beat_record_a_heartbeat(self):
        self.lease("acquire", "a", "--owner", "w1")
        first = self.state()["a"]["beat"]
        self.assertAlmostEqual(first, self.state()["a"]["acquired"], delta=1)
        with mock.patch.object(lease.time, "time", return_value=first + 100):
            self.lease("renew", "a", "--owner", "w1")
            self.assertEqual(self.state()["a"]["beat"], first + 100)
        with mock.patch.object(lease.time, "time", return_value=first + 200):
            self.assertEqual(self.lease("beat", "--owner", "w1")[0], 0)
            self.assertEqual(self.state()["a"]["beat"], first + 200)

    def test_reap_needs_an_owner_selector(self):
        self.assertEqual(self.reap()[0], lease.EXIT_USAGE)

    def test_live_owner_is_left_alone_and_stale_owner_is_released(self):
        self.lease("acquire", "build:x", "--owner", "survey-a-w1", "--ttl", "30m")
        self.assertIn("no dead owners", self.reap("--owner", "survey-a-w1", later=60)[1])
        code, text = self.reap("--owner", "survey-a-w1", later=1500)
        self.assertEqual(code, 0)
        self.assertIn("released build:x", text)
        self.assertNotIn("build:x", self.state())

    def test_dry_run_changes_nothing(self):
        self.lease("acquire", "build:x", "--owner", "w1", "--ttl", "30m")
        code, text = self.reap("--owner", "w1", "--dry-run")
        self.assertIn("would release build:x", text)
        self.assertIn("build:x", self.state())
        self.assertEqual(self.ran, [])

    def test_prefix_selects_only_matching_workers(self):
        self.lease("acquire", "build:a", "--owner", "survey-a0a0-w7", "--ttl", "10h")
        self.lease("acquire", "build:b", "--owner", "survey-a0a0", "--ttl", "10h")
        self.lease("acquire", "build:c", "--owner", "survey-b1b1-w1", "--ttl", "10h")
        self.reap("--owner-prefix", "survey-a0a0-w", "--grace", "0s")
        self.assertEqual(sorted(self.state()), ["build:b", "build:c"])

    def test_long_ttl_lease_of_a_silent_worker_is_not_reaped_before_expiry(self):
        self.lease("acquire", "build:x", "--owner", "w1", "--ttl", "2h")
        self.assertIn("no dead owners", self.reap("--owner", "w1", later=1500)[1])
        self.assertIn("build:x", self.state())

    def test_waiting_queue_entry_is_alive_while_its_heartbeat_is_current(self):
        now = time.time()
        state = {"queue:server:lock:w1": {"owner": "w1", "ttl": 7200, "enqueued_at": now - 1800,
                                          "acquired": now - 1800, "expires": now + 60}}
        self.assertEqual(lease_reap.dead_owners(state, "w1", None, 1200, now), {})
        state["queue:server:lock:w1"]["expires"] = now - 5
        self.assertEqual(lease_reap.dead_owners(state, "w1", None, 1200, now), {"w1": ["queue:server:lock:w1"]})

    def test_grace_zero_reaps_a_fresh_lease(self):
        self.lease("acquire", "build:x", "--owner", "w1", "--ttl", "10h")
        self.reap("--owner", "w1", "--grace", "0s", later=0)
        self.assertNotIn("build:x", self.state())

    def test_servers_stop_through_synthetic_provider_with_the_owner(self):
        self.lease("acquire", "local-server:3", "--owner", "w1", "--ttl", "30m")
        self.lease("acquire", "local-server", "--owner", "w1", "--ttl", "30m")
        code, _ = self.reap("--owner", "w1")
        self.assertEqual(code, 0)
        self.assertIn(["local", "3", "lock", "release", "--owner", "w1"], self.ran)
        self.assertIn(["local", "0", "lock", "release", "--owner", "w1"], self.ran)

    def test_failed_server_stop_keeps_the_lease_and_exits_held(self):
        self.lease("acquire", "local-server:3", "--owner", "w1", "--ttl", "30m")

        def failing(command, **_):
            return SimpleNamespace(returncode=1, stdout="", stderr="docker down")

        code, text = self.reap("--owner", "w1", run=failing)
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("local-server:3", self.state())
        self.assertIn("docker down", text)

    def test_account_lease_stays_while_its_client_runs(self):
        self.lease("acquire", "account:k1", "--owner", "w1", "--ttl", "30m")
        self.lease("acquire", "build:x", "--owner", "w1", "--ttl", "30m")
        self.record_client(os.getpid(), "w1")
        code, text = self.reap("--owner", "w1", running={os.getpid(): "kuluu"}, alive=lambda pid: True)
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn(f"kuluu client pid {os.getpid()}: leave running", text)
        self.assertIn("/shutdown", text)
        self.assertEqual(sorted(self.state()), ["account:k1"])

    def test_terminate_clients_frees_the_account_after_exit(self):
        self.lease("acquire", "account:k1", "--owner", "w1", "--ttl", "30m")
        self.record_client(os.getpid(), "w1")
        sent = []
        code, _ = self.reap("--owner", "w1", "--terminate-clients", "--wait", "0",
                            running={os.getpid(): "kuluu"},
                            alive=lambda pid: not sent, kill=lambda pid, sig: sent.append((pid, sig)))
        self.assertEqual(code, 0)
        self.assertEqual([pid for pid, _ in sent], [os.getpid()])
        self.assertEqual(self.state(), {})

    def test_unproven_clients_are_never_signalled(self):
        self.lease("acquire", "account:k1", "--owner", "w1", "--ttl", "30m")
        self.record_client(os.getpid(), "someone-else")  # another actor's client
        self.record_client(os.getppid(), "w1", kind="reference")  # the PID now runs something else
        sent = []
        code, _ = self.reap("--owner", "w1", "--terminate-clients", "--wait", "0",
                            running={os.getpid(): "kuluu", os.getppid(): "kuluu"},
                            alive=lambda pid: True, kill=lambda pid, sig: sent.append(pid))
        self.assertEqual(sent, [])
        self.assertEqual(code, 0)

    def test_lease_from_another_host_is_only_reported(self):
        self.lease("acquire", "account:k1", "--owner", "w1", "--ttl", "30m")
        with mock.patch.object(lease.socket, "gethostname", return_value="other-host"):
            code, text = self.reap("--owner", "w1")
        self.assertEqual(code, lease.EXIT_HELD)
        self.assertIn("another host", text)
        self.assertIn("account:k1", self.state())

    def test_lease_main_dispatches_reap(self):
        self.lease("acquire", "build:x", "--owner", "w1", "--ttl", "30m")
        code, out = self.lease("reap", "--owner", "w1", "--dry-run", "--grace", "0s")
        self.assertEqual(code, 0)
        self.assertIn("would release build:x", out)


if __name__ == "__main__":
    unittest.main()
