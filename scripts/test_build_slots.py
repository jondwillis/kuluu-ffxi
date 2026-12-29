"""Verify the bound on concurrent Cargo compilations."""

import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

import build_slots as slots
import storage_hygiene as hygiene

import lease


class RenewLeasesDuringBuild(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        for target in (patch.dict("os.environ", {"KULUU_LEASE_DIR": self.temp.name}),
                       patch.object(slots, "LEASE_RENEW_PERIOD", 0.05),
                       patch("host_capacity.building", side_effect=lambda actor: __import__("contextlib").nullcontext())):
            target.start()
            self.addCleanup(target.stop)

    def put(self, name, owner, expires, ttl=1800):
        with lease.locked_state(lease.lease_dir()) as state:
            state[name] = {"owner": owner, "note": "", "acquired": 0, "expires": expires, "beat": 0,
                           "ttl": ttl, "host": "h", "pid": 1}

    def expiry(self, name):
        with lease.locked_state(lease.lease_dir(), write=False) as state:
            return state[name]["expires"] if name in state else None

    def test_renews_own_leases_while_building_and_stops_after(self):
        soon = time.time() + 60
        self.put("account:a", "w1", soon)
        self.put("account:b", "w2", soon)
        with slots.mark_building({"BEADS_ACTOR": "w1"}):
            time.sleep(0.4)
            self.assertGreater(self.expiry("account:a"), time.time() + 1000)
        self.assertEqual(self.expiry("account:b"), soon)
        self.put("account:a", "w1", soon)
        time.sleep(0.2)
        self.assertEqual(self.expiry("account:a"), soon)

    def test_does_not_revive_expired_or_taken_leases(self):
        self.put("account:a", "w1", time.time() - 5)
        self.put("account:c", "w2", time.time() + 60)
        with slots.mark_building({"BEADS_ACTOR": "w1"}):
            time.sleep(0.3)
        self.assertIsNone(self.expiry("account:a"))
        self.assertLess(self.expiry("account:c"), time.time() + 100)

    def test_failures_and_missing_actor_do_not_break_the_build(self):
        with patch.object(lease, "renew_owned", side_effect=RuntimeError("boom")):
            with slots.mark_building({"BEADS_ACTOR": "w1"}):
                time.sleep(0.2)
        with slots.mark_building({}):
            pass


class BuildSlots(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name) / "leases"
        # A real priority change would persist for the rest of the test process.
        patcher = patch.object(slots, "lower_priority", side_effect=lambda level: level)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_other_slots_idle_only_when_this_build_holds_the_one_busy_slot(self):
        with slots.build_slot(self.directory, 2):
            with slots.other_slots_idle(self.directory, 2) as idle:
                self.assertTrue(idle)
            with slots.build_slot(self.directory, 2):
                with slots.other_slots_idle(self.directory, 2) as idle:
                    self.assertFalse(idle)

    def test_holders_fill_distinct_slots_and_the_next_waits_for_a_release(self):
        stream = io.StringIO()
        acquired = threading.Event()
        with slots.build_slot(self.directory, 2), slots.build_slot(self.directory, 2) as second:
            self.assertIsNone(second)

            def waiter():
                with slots.build_slot(self.directory, 2, poll=0.01, stream=stream):
                    acquired.set()
            thread = threading.Thread(target=waiter)
            thread.start()
            self.assertFalse(acquired.wait(0.2))
        thread.join(5)
        self.assertTrue(acquired.is_set())
        self.assertIn("build slots: all 2 busy", stream.getvalue())

    def test_a_freed_slot_goes_to_the_longest_waiter(self):
        order, threads = [], []
        queue = self.directory / f"{slots.BUILD_LANE}-queue"

        def waiter(label, poll, stream):
            with slots.build_slot(self.directory, 1, poll=poll, stream=stream):
                order.append(label)

        streams = [io.StringIO() for _ in range(3)]
        with slots.build_slot(self.directory, 1):
            # The first waiter polls slowest, so an unordered queue would hand the slot to a later one.
            for index, poll in enumerate((0.3, 0.02, 0.01)):
                thread = threading.Thread(target=waiter, args=(index, poll, streams[index]))
                thread.start()
                threads.append(thread)
                deadline = time.monotonic() + 5
                while len(hygiene.live_markers(queue)) <= index and time.monotonic() < deadline:
                    time.sleep(0.005)
        for thread in threads:
            thread.join(5)
        self.assertEqual(order, [0, 1, 2])
        self.assertIn("2 queued ahead, the longest waiting", streams[2].getvalue())
        self.assertEqual(hygiene.live_markers(queue), [])

    def test_a_killed_waiter_leaves_the_queue(self):
        code = ("import sys, pathlib; sys.path.insert(0, sys.argv[1]); import build_slots\n"
                "with build_slots.build_slot(pathlib.Path(sys.argv[2]), 1, poll=0.01):\n"
                "    pass\n")
        with slots.build_slot(self.directory, 1):
            process = subprocess.Popen([sys.executable, "-c", code, str(Path(__file__).parent), str(self.directory)],
                                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            self.addCleanup(process.stderr.close)
            self.addCleanup(process.kill)
            self.assertIn("all 1 busy", process.stderr.readline())
            process.kill()
            process.wait(5)
        with slots.build_slot(self.directory, 1, poll=0.01, stream=io.StringIO()):
            pass

    def test_waiting_repeats_its_notice_for_output_watchdogs(self):
        stream = io.StringIO()
        release = threading.Event()

        def holder():
            with slots.build_slot(self.directory, 1):
                release.wait(5)
        thread = threading.Thread(target=holder)
        thread.start()
        while not (self.directory / "build-slot-0.lock").exists():
            pass
        threading.Timer(0.3, release.set).start()
        with slots.build_slot(self.directory, 1, poll=0.01, notice=0.05, stream=stream):
            pass
        thread.join(5)
        self.assertGreater(stream.getvalue().count("build slots:"), 1)

    def test_first_queue_line_forecasts_the_wait_from_recent_queued_builds(self):
        self.directory.mkdir(parents=True, exist_ok=True)
        log = self.directory / slots.TIMES
        entries = [{"slot_wait_s": 0.0}, {"slot_wait_s": 100.0}, {"slot_wait_s": 300.0}, {"slot_wait_s": 900.0},
                   {"slot_wait_s": 50.0, "lane": "light"}]
        log.write_text("".join(json.dumps(entry) + "\n" for entry in entries), encoding="utf-8")
        text = slots.queue_forecast(self.directory, slots.BUILD_LANE)
        self.assertIn("median 300 s and at most 900 s", text)
        self.assertIn("median 50 s", slots.queue_forecast(self.directory, slots.LIGHT_LANE))
        log.unlink()
        self.assertEqual(slots.queue_forecast(self.directory, slots.BUILD_LANE), "")

    def test_slot_is_released_when_its_process_is_killed(self):
        code = ("import sys, time, pathlib; sys.path.insert(0, sys.argv[1]); import build_slots\n"
                "with build_slots.build_slot(pathlib.Path(sys.argv[2]), 1):\n"
                "    print('held', flush=True); time.sleep(60)\n")
        process = subprocess.Popen([sys.executable, "-c", code, str(Path(__file__).parent), str(self.directory)],
                                   stdout=subprocess.PIPE, text=True)
        self.addCleanup(process.stdout.close)
        self.assertEqual(process.stdout.readline().strip(), "held")
        with self.assertRaises(hygiene.Busy), hygiene.exclusive(self.directory / "build-slot-0.lock"):
            pass
        process.kill()
        process.wait(5)
        with slots.build_slot(self.directory, 1, poll=0.01, stream=io.StringIO()):
            pass

    def test_target_directory_prefers_the_option_over_the_environment(self):
        environment = {"CARGO_TARGET_DIR": "/e"}
        self.assertEqual(slots.target_directory(["build", "--target-dir", "/o"], environment), "/o")
        self.assertEqual(slots.target_directory(["build", "--target-dir=/o"], environment), "/o")
        self.assertEqual(slots.target_directory(["build"], environment), "/e")

    def test_nice_level_and_priority(self):
        self.assertEqual(slots.nice_level({}), slots.DEFAULT_NICE)
        self.assertEqual(slots.nice_level({"KULUU_BUILD_NICE": "0"}), 0)
        with self.assertRaises(ValueError):
            slots.nice_level({"KULUU_BUILD_NICE": "21"})
        patch.stopall()
        with patch.object(slots.os, "getpriority", return_value=0), patch.object(slots.os, "setpriority") as lower:
            self.assertEqual(slots.lower_priority(10), 10)
            lower.assert_called_once_with(slots.os.PRIO_PROCESS, 0, 10)
        with patch.object(slots.os, "getpriority", return_value=15), patch.object(slots.os, "setpriority") as lower:
            self.assertEqual(slots.lower_priority(10), 15)
            lower.assert_not_called()

    def test_niced_session_uses_cores_that_clients_hold(self):
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory), \
                patch.object(slots.os, "cpu_count", return_value=10), \
                patch.object(slots, "wait_for_load", return_value=(4.0, True)):
            with slots.session(["build"], {"KULUU_BUILD_SLOTS": "2"}) as environment:
                self.assertEqual(environment["CARGO_BUILD_JOBS"], "5")
            with slots.session(["build"], {"KULUU_BUILD_SLOTS": "2", "KULUU_BUILD_NICE": "0"}) as environment:
                self.assertEqual(environment["CARGO_BUILD_JOBS"], "3")

    def test_jobs_leave_cores_to_running_clients(self):
        self.assertEqual(slots.jobs(2, cpus=8, reserved=3.0), 2)
        self.assertEqual(slots.jobs(2, cpus=8, reserved=9.0), 1)

    def test_session_divides_processors_and_preserves_explicit_job_counts(self):
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory), \
                patch.object(slots.os, "cpu_count", return_value=10), \
                patch.object(slots, "wait_for_load", return_value=(0.0, True)):
            with slots.session(["build", "-p", "kuluu"], {"KULUU_BUILD_SLOTS": "2"}) as environment:
                self.assertEqual(environment["CARGO_BUILD_JOBS"], "5")
                self.assertEqual(environment["RUST_TEST_THREADS"], "5")
                self.assertTrue((self.directory / "build-slot-0.lock").exists())
            for options, environment in ((["test", "-j", "3"], {}), (["check", "--jobs=3"], {}),
                                         (["check"], {"CARGO_BUILD_JOBS": "7"})):
                with slots.session(options, environment) as child:
                    self.assertEqual(child.get("CARGO_BUILD_JOBS"), environment.get("CARGO_BUILD_JOBS"))

    def test_check_and_clippy_take_a_light_slot_while_builds_fill_theirs(self):
        self.assertTrue(slots.is_light(["check", "-p", "kuluu"]))
        self.assertTrue(slots.is_light(["clippy", "--all-targets"]))
        self.assertFalse(slots.is_light(["test", "-p", "kuluu", "check"]))
        self.assertFalse(slots.is_light(["fmt"]))
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory), \
                patch.object(slots.os, "cpu_count", return_value=12), \
                patch.object(slots, "wait_for_load", return_value=(0.0, True)):
            with slots.build_slot(self.directory, 1):
                with slots.session(["check", "-p", "kuluu"], {"KULUU_BUILD_SLOTS": "1"}) as environment:
                    self.assertEqual(environment["CARGO_BUILD_JOBS"], "6")
                    with slots.other_slots_idle(self.directory, 1, slots.DEFAULT_LIGHT_SLOTS) as idle:
                        self.assertFalse(idle)
        entry = json.loads((self.directory / slots.TIMES).read_text().splitlines()[-1])
        self.assertEqual((entry["command"], entry["lane"]), ("check -p kuluu", "light"))

    def test_light_slots_are_bounded_and_zero_sends_checks_to_the_build_lane(self):
        self.assertEqual(slots.light_slot_count({}), slots.DEFAULT_LIGHT_SLOTS)
        with self.assertRaises(ValueError):
            slots.light_slot_count({"KULUU_CHECK_SLOTS": "-1"})
        held = threading.Event()
        release = threading.Event()

        class Notices(io.StringIO):
            def write(self, text):
                release.set()
                return super().write(text)

        stream = Notices()

        def holder():
            with slots.build_slot(self.directory, 1, lane=slots.LIGHT_LANE):
                held.set()
                release.wait(5)

        thread = threading.Thread(target=holder)
        thread.start()
        held.wait(5)
        with slots.build_slot(self.directory, 1, poll=0.01, stream=stream, lane=slots.LIGHT_LANE):
            pass
        thread.join()
        self.assertIn("check slots: all 1 busy", stream.getvalue())
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory), \
                patch.object(slots, "wait_for_load", return_value=(0.0, True)):
            with slots.session(["check"], {"KULUU_BUILD_SLOTS": "1", "KULUU_CHECK_SLOTS": "0"}):
                with slots.other_slots_idle(self.directory, 1) as idle:
                    self.assertTrue(idle)
        entry = json.loads((self.directory / slots.TIMES).read_text().splitlines()[-1])
        self.assertNotIn("lane", entry)

    def test_session_builds_with_one_job_when_the_host_stays_loaded(self):
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory), \
                patch.object(slots, "wait_for_load", return_value=(2.0, False)):
            with slots.session(["test"], {"KULUU_BUILD_SLOTS": "2", "RUST_TEST_THREADS": "3"}) as environment:
                self.assertEqual(environment["CARGO_BUILD_JOBS"], "1")
                self.assertEqual(environment["RUST_TEST_THREADS"], "3")

    def test_session_logs_its_wait_and_run_time_and_the_report_totals_them(self):
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory), \
                patch.object(slots, "wait_for_load", return_value=(0.0, True)):
            with slots.session(["test", "-p", "kuluu"], {"BEADS_ACTOR": "implement-1", "CARGO_TARGET_DIR": "t"}):
                pass
            with self.assertRaises(RuntimeError), slots.session(["build"], {}):
                raise RuntimeError("cargo failed")
        entries = [json.loads(line) for line in (self.directory / slots.TIMES).read_text().splitlines()]
        self.assertEqual([(e["actor"], e["target"], e["command"]) for e in entries],
                         [("implement-1", str(Path("t").absolute()), "test -p kuluu"),
                          ("", str(slots.storage.ROOT / "target"), "build")])
        self.assertTrue(all(e["waited_s"] >= 0 and e["ran_s"] >= 0 for e in entries))
        self.assertTrue(all(e["load_wait_s"] + e["slot_wait_s"] == e["waited_s"] or
                            abs(e["load_wait_s"] + e["slot_wait_s"] - e["waited_s"]) <= 0.1 for e in entries))
        self.assertEqual({(e["nice"], e["worktree"]) for e in entries}, {(10, str(slots.storage.ROOT))})
        with (self.directory / slots.TIMES).open("a") as log:
            log.write("not json\n")
        stream = io.StringIO()
        slots.report(self.directory, stream)
        self.assertIn("implement-1", stream.getvalue())
        self.assertIn("(no actor)", stream.getvalue())

    def test_disabled_and_noncompiling_commands_take_no_slot(self):
        with patch.object(slots.storage, "build_lease_directory", return_value=self.directory):
            with slots.session(["build"], {"KULUU_BUILD_SLOTS": "0"}) as environment:
                self.assertNotIn("CARGO_BUILD_JOBS", environment)
            for options in (["metadata"], ["run", "--bin", "kuluu"], ["fmt"]):
                with slots.session(options, {}):
                    pass
        self.assertFalse(self.directory.exists())

    def test_jobs_never_fall_below_one(self):
        self.assertEqual(slots.jobs(4, cpus=2), 1)
        with self.assertRaises(ValueError):
            slots.slot_count({"KULUU_BUILD_SLOTS": "-1"})

    def test_a_host_that_is_not_posix_builds_without_slots(self):
        self.assertEqual(slots.slot_count({}, platform="posix"), slots.DEFAULT_SLOTS)
        self.assertEqual(slots.slot_count({"KULUU_BUILD_SLOTS": "3"}, platform="posix"), 3)
        self.assertEqual(slots.slot_count({}, platform="nt"), 0)
        self.assertEqual(slots.slot_count({"KULUU_BUILD_SLOTS": "3"}, platform="nt"), 0)


if __name__ == "__main__":
    unittest.main()
