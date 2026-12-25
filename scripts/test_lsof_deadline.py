"""The lsof and share-mount deadline, and what each caller does without an answer. `lsof` here never returns."""
import argparse
import contextlib
import io
import os
import re
import signal
import sys
import tempfile
import time
import unittest
import warnings
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import artifact_store
import backlog_hygiene
import claim_reap
import lease
import lsof_deadline
import reference_readback
import stop_client
import world_state_guard

NEVER = [sys.executable, "-c", "import time\ntime.sleep(60)"]
APP = "/opt/t/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI"


class NeverReturns(unittest.TestCase):
    """Every `lsof` call runs a child that never returns, with each caller's deadline cut to 0.2 s."""

    def setUp(self):
        real = lsof_deadline._bounded
        for patch in (mock.patch.object(lsof_deadline, "COMMAND", NEVER),
                      mock.patch.object(lsof_deadline, "_bounded", lambda argv, wait: real(argv, min(wait, 0.2))),
                      mock.patch.dict(lsof_deadline._answers, clear=True)):
            patch.start()
            self.addCleanup(patch.stop)
        warned = warnings.catch_warnings()
        warned.__enter__()
        self.addCleanup(warned.__exit__, None, None, None)
        warnings.simplefilter("ignore", ResourceWarning)  # the abandoned child is never reaped by design
        began = time.monotonic()
        self.addCleanup(lambda: self.assertLess(time.monotonic() - began, 10))
        self.quiet = io.StringIO()
        silenced = contextlib.redirect_stderr(self.quiet)
        silenced.__enter__()
        self.addCleanup(silenced.__exit__, None, None, None)

    def temp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        return temp.name


class Callers(NeverReturns):
    def recorded(self, pid):
        return mock.patch.object(stop_client, "recorded_client", lambda port, *a, **k: pid)

    def test_the_helper_gives_up_at_the_deadline(self):
        with self.assertRaises(lsof_deadline.NoAnswer):
            lsof_deadline.lsof("-t")

    def test_stop_client_uses_the_launch_record(self):
        self.assertEqual(stop_client.listener(9538, record=lambda port: 41), 41)
        with self.assertRaises(stop_client.LookupSlow):
            stop_client.listener(9538, record=lambda port: None)

    def test_lease_names_the_recorded_client_or_refuses_to_signal(self):
        with self.recorded(41), mock.patch.object(stop_client, "executable", lambda pid: APP):
            self.assertEqual(lease.listeners(9538), [(41, APP)])
        with self.recorded(None):
            self.assertIn("unknown process", lease.busy_port_holder(9538))
            real, signalled = os.kill, []

            def kill(pid, sig):  # the helper's own SIGKILL of its stuck child goes through
                signalled.append(sig) if sig == signal.SIGTERM else real(pid, sig)
            with mock.patch.object(os, "kill", kill), \
                    mock.patch.object(lease, "lease_dir", lambda: Path(self.temp())):
                code = lease.clear(argparse.Namespace(resource="reference-port:9538", owner="me", force=False,
                                                      yes=True, kill=False, wait=0.0))
            self.assertEqual(signalled, [])
            self.assertEqual(code, lease.EXIT_HELD)
            self.assertIn("lsof gave no answer", self.quiet.getvalue())

    def test_world_state_guard_reads_the_record_and_refuses_without_one(self):
        with self.recorded(41):
            server = lambda port: world_state_guard.server_of(port, command=lambda pid: "kuluu --auth-port 59431 play")
            world_state_guard.check("!addtime 1", 9538, server=server)
        with self.recorded(None), self.assertRaisesRegex(world_state_guard.WorldStateRefused, "unknown server"):
            world_state_guard.check("!addtime 1", 9538)

    def test_reference_readback_uses_the_record(self):
        calls = []

        def run(argv):
            calls.append(argv[0])
            if argv[0] == "lsof":
                return reference_readback._run_text(argv)
            return f"4242 {APP} --game g\n" if argv[:2] == ["ps", "-axo"] else ""
        self.assertEqual(reference_readback.running_reference_root(5555, run, record=lambda port: 4242), "/opt/t")
        self.assertEqual(calls.count("lsof"), 1)
        self.assertIsNone(reference_readback.running_reference_root(5555, run, record=lambda port: None))
        self.assertEqual(reference_readback.listening_pid(5555, record=lambda port: 7), 7)

    def test_claim_reap_counts_every_worktree_as_busy(self):
        self.assertIsNone(claim_reap.busy_directories())
        tree = self.temp()

        def runner(cmd, cwd=None):
            out = f"worktree {tree}\nHEAD abc\n" if cmd[1:3] == ["worktree", "list"] else "0\n"
            return argparse.Namespace(stdout=out if cmd[1] in ("worktree", "rev-list") else "", returncode=0)
        self.assertEqual([row["busy"] for row in claim_reap.inspect_worktrees("/nowhere", runner, None)], [True])

    def test_backlog_hygiene_reports_merged_worktrees_as_unknown(self):
        with mock.patch.object(backlog_hygiene, "run", lambda *cmd, **kw: ""):
            self.assertIsNone(backlog_hygiene.merged_worktrees())

    def test_artifact_store_refuses_without_open_handles(self):
        with self.assertRaisesRegex(RuntimeError, "could not establish open handles"):
            artifact_store.open_handles(self.temp())


class HungShare(NeverReturns):
    """The share at `self.mount` never answers, and `artifacts/case` links into it."""

    def setUp(self):
        super().setUp()
        root = Path(self.temp()).resolve()
        self.mount = root / "share"
        self.artifacts = root / "artifacts"
        self.artifacts.mkdir()
        (self.artifacts / "case").symlink_to(self.mount / "store/case")
        tier = {"name": "kuluu", "mount": str(self.mount), "root": str(self.mount / "store")}
        for patch in (mock.patch.object(lsof_deadline, "PROBE", NEVER),
                      mock.patch.object(artifact_store, "ARTIFACTS", self.artifacts),
                      mock.patch.object(artifact_store, "DEFAULT_TIERS", [tier]),
                      mock.patch.object(artifact_store, "mounted", side_effect=AssertionError("touched the share"))):
            patch.start()
            self.addCleanup(patch.stop)
        self.tier = tier

    def test_the_tier_is_unavailable_and_nothing_walks_it(self):
        config = artifact_store.load_config()
        self.assertIn("does not answer", artifact_store.tier_available(self.tier, config))
        for call in (artifact_store.shared_root, lambda: artifact_store.init_tier("kuluu")):
            with self.assertRaisesRegex(RuntimeError, "does not answer"):
                call()
        self.assertFalse(artifact_store.shared_has("case"))
        self.assertIn("does not answer", artifact_store.hung_mount(self.artifacts / "case/frame.png"))
        self.assertIsNone(artifact_store.hung_mount(self.artifacts / "local/frame.png"))


class NoDirectCalls(unittest.TestCase):
    def test_only_the_helper_starts_lsof(self):
        direct = re.compile(r"""(subprocess\.\w+|Popen)\(\s*\[\s*['"]lsof['"]""")
        scripts = Path(__file__).resolve().parent
        found = [path.name for path in scripts.rglob("*.py")
                 if path.name not in ("lsof_deadline.py", Path(__file__).name) and direct.search(path.read_text())]
        self.assertEqual(found, [])


if __name__ == "__main__":
    unittest.main()
