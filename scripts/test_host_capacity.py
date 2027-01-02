"""Admission rules of the host capacity gate, without reading the live host."""
import io
import json
import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

import host_capacity as capacity


def state(kuluu=0, reference=0, load1=1.0, pending_load=0.0, available_mb=8000, actors=None, cpus=8, idle_cores=None,
          reservations=None):
    return {"reservations": {actor: {"kinds": kinds, "unfilled": kinds, "expires": 1e12}
                             for actor, kinds in (reservations or {}).items()}, "cpus": cpus, "load_limit": 1.5, "idle_reserve": 2.0, "reserve_mb": 1536,
            "clients": {"kuluu": kuluu, "reference": reference}, "pending_load": pending_load,
            "load1": load1, "available_mb": available_mb, "actors": actors or {}, "idle_cores": idle_cores}


class Admission(unittest.TestCase):
    def test_client_count_alone_never_refuses(self):
        self.assertIsNone(capacity.refusal(state(kuluu=9, reference=9), "kuluu"))

    def test_load_over_the_limit_waits(self):
        self.assertIn("load", capacity.refusal(state(load1=13), "reference"))
        self.assertIsNone(capacity.refusal(state(load1=11.5), "reference"))
        self.assertIn("load", capacity.refusal(state(load1=11.5), "kuluu"))

    def test_idle_cores_decide_whatever_the_load_reads(self):
        self.assertEqual(capacity.decision(state(load1=40, idle_cores=3.5), "kuluu"), (None, "idle"))
        self.assertIn("only 2.5 cores are idle", capacity.refusal(state(load1=1, idle_cores=2.5), "kuluu"))
        self.assertIsNotNone(capacity.refusal(state(load1=14, idle_cores=3.5, pending_load=1.0), "kuluu"))
        self.assertEqual(capacity.paired_slots(state(load1=30, idle_cores=6.0)), 2)
        self.assertIn("6 cores idle", capacity.summary(state(load1=30, idle_cores=6.0)))
        self.assertIsNone(capacity.build_refusal(state(load1=30, idle_cores=3.5), niced=False))
        self.assertIn("less than 1 core", capacity.build_refusal(state(load1=1, idle_cores=2.5), niced=False))

    def test_without_counters_the_load_limit_decides(self):
        self.assertIn("no CPU counters", capacity.refusal(state(load1=14), "kuluu"))
        self.assertEqual(capacity.decision(state(load1=1), "kuluu"), (None, "load"))

    def test_recent_launches_count_before_the_load_shows_them(self):
        self.assertIsNone(capacity.refusal(state(load1=10), "kuluu"))
        self.assertIn("recent launches", capacity.refusal(state(load1=10, pending_load=1.6), "kuluu"))

    def test_pending_load_fades_as_the_average_catches_up(self):
        records = [{"kind": "kuluu", "at": 100.0}, {"kind": "reference", "at": 100.0}]
        self.assertAlmostEqual(capacity.pending_load(records, 100.0), 1.1)
        self.assertAlmostEqual(capacity.pending_load(records, 160.0), 1.1 / 2.718281828, places=3)
        self.assertLess(capacity.pending_load(records, 700.0), 0.001)

    def test_actor_with_one_client_may_finish_its_pair_only(self):
        busy = state(load1=30, actors={"survey-1": ["kuluu"], "survey-3": ["kuluu", "reference"]})
        self.assertEqual(capacity.decision(busy, "reference", "survey-1"), (None, "pair"))
        self.assertIsNotNone(capacity.refusal(busy, "kuluu", "survey-1"))
        self.assertIsNotNone(capacity.refusal(busy, "reference", "survey-2"))
        self.assertIsNotNone(capacity.refusal(busy, "kuluu", "survey-3"))
        self.assertIsNotNone(capacity.refusal(busy, "reference", ""))
        self.assertIn("memory", capacity.refusal(state(load1=30, available_mb=1700, actors={"survey-1": ["kuluu"]}),
                                                 "reference", "survey-1"))

    def test_memory_waits(self):
        self.assertIn("memory", capacity.refusal(state(available_mb=1800), "kuluu"))

    def test_headless_partner_costs_little_and_leaves_pairing_alone(self):
        tight = state(available_mb=1800, idle_cores=2.1)
        self.assertIsNotNone(capacity.refusal(tight, "kuluu"))
        self.assertIsNone(capacity.refusal(tight, "headless"))
        busy = state(load1=30, actors={"a": ["kuluu", "headless"], "b": ["headless"], "c": ["kuluu"]})
        self.assertEqual(capacity.decision(busy, "reference", "a"), (None, "pair"))
        self.assertIsNotNone(capacity.refusal(busy, "reference", "b"))
        self.assertIsNotNone(capacity.refusal(busy, "headless", "c"))

    def test_ps_tells_a_headless_partner_from_a_window(self):
        listing = ("  11 /x/target/debug/kuluu --server 127.0.0.1 play --character A --headless --mute\n"
                   "  12 /x/target/debug/kuluu --server 127.0.0.1 play --mute --character B\n")
        with patch.object(capacity.subprocess, "run") as run:
            run.return_value.stdout = listing
            self.assertEqual(capacity.running_clients(), {11: "headless", 12: "kuluu"})

    def test_headless_record_stays_readable_by_older_copies(self):
        with tempfile.TemporaryDirectory() as name:
            record = {"pid": os.getpid(), "kind": "headless", "at": 1.0, "actor": "a"}
            path = Path(name) / f"{os.getpid()}.json"
            path.write_text(json.dumps(capacity.stored(record)))
            self.assertEqual(json.loads(path.read_text())["kind"], "kuluu")
            self.assertEqual(capacity.registered_clients(Path(name)), {os.getpid(): record})

    def test_paired_slots(self):
        self.assertEqual(capacity.paired_slots(state()), 2)  # memory: (8000 - 1536) // 2600
        self.assertEqual(capacity.paired_slots(state(available_mb=40000)), 10)  # load: (12 - 1) // 1.1
        self.assertEqual(capacity.paired_slots(state(load1=10)), 1)
        self.assertEqual(capacity.paired_slots(state(load1=10, pending_load=1.05)), 0)
        self.assertEqual(capacity.paired_slots(state(load1=20)), 0)
        self.assertEqual(capacity.paired_slots(state(available_mb=4200)), 1)

    def test_hook_denies_only_client_workers_when_no_slot_is_free(self):
        client = {"description": "[standard] trial", "prompt": "Launch with scripts/run-client.py"}
        reader = {"description": "[light] sweep", "prompt": "Read the census gaps."}
        full = state(load1=20)
        self.assertEqual(capacity.hook_decision(client, state())[0], False)
        self.assertEqual(capacity.hook_decision(reader, full)[0], False)
        deny, text = capacity.hook_decision(client, full)
        self.assertTrue(deny)
        self.assertIn("queue-ok", text)
        queued = dict(client, description="[standard] trial queue-ok")
        self.assertEqual(capacity.hook_decision(queued, full)[0], False)

    def test_summary_names_load_and_memory_only(self):
        text = capacity.summary(state(kuluu=2, reference=1, pending_load=0.8))
        self.assertIn("2 Kuluu + 1 reference clients; load 1.0 plus 0.8 from recent launches", text)
        self.assertNotIn("units", text)

    def test_build_at_normal_priority_waits_for_a_core_of_room(self):
        self.assertIsNone(capacity.build_refusal(state(load1=10), niced=False))
        self.assertIn("less than 1 core", capacity.build_refusal(state(load1=11.5), niced=False))
        self.assertIsNone(capacity.build_refusal(state(load1=14, idle_cores=3.5), niced=False))

    def test_niced_build_starts_on_a_loaded_host(self):
        self.assertIsNone(capacity.build_refusal(state(load1=40, idle_cores=0.0)))
        with patch.object(capacity, "measure", return_value=state(load1=40)):
            self.assertTrue(capacity.wait_for_build(wait=0, environment={}, stream=io.StringIO())[1])

    def test_niced_work_counts_as_room_for_clients(self):
        busy = state(load1=10, idle_cores=1.0)
        self.assertIsNotNone(capacity.refusal(busy, "kuluu"))
        self.assertIsNone(capacity.refusal(dict(busy, yielding_cores=6.0), "kuluu"))
        self.assertEqual(capacity.paired_slots(dict(busy, yielding_cores=6.0, available_mb=40000)), 4)
        self.assertIn("plus 6 that niced builds yield", capacity.summary(dict(busy, yielding_cores=6.0)))

    def test_quiet_hold_stops_other_actors_builds_only(self):
        quiet = dict(state(), quiet={"w1": 1e12})
        self.assertIn("w1", capacity.build_refusal(quiet, "w2"))
        self.assertIn("w1", capacity.build_refusal(quiet, "w2", niced=False))
        self.assertIsNone(capacity.build_refusal(quiet, "w1"))
        self.assertIn("Quiet: w1", capacity.summary(quiet))

    def test_loaded_build_runs_with_one_job_after_the_wait(self):
        with patch.object(capacity, "measure", return_value=state(load1=14)):
            loaded, admitted = capacity.wait_for_build(wait=0, environment={}, stream=io.StringIO(), niced=False)
        self.assertFalse(admitted)
        self.assertEqual(loaded["load1"], 14)
        self.assertEqual(capacity.wait_for_build(environment={"KULUU_CAPACITY": "off"}), (None, True))

    def test_a_build_outwaits_a_quiet_hold(self):
        held = dict(state(), quiet={"w1": 1e12})
        clock = iter([0.0, 1000.0, 1000.0, 1010.0])
        with patch.object(capacity, "measure", side_effect=[held, state()]), \
                patch.object(capacity.time, "monotonic", side_effect=lambda: next(clock)), \
                patch.object(capacity.time, "sleep"):
            _, admitted = capacity.wait_for_build(wait=900, environment={"BEADS_ACTOR": "w2"}, stream=io.StringIO())
        self.assertTrue(admitted)

    def test_admission_records_its_rule(self):
        with tempfile.TemporaryDirectory() as temporary, \
                patch.object(capacity, "registry_directory", return_value=Path(temporary)), \
                patch.object(capacity, "measure", return_value=state(load1=14, idle_cores=4.0)):
            stream = io.StringIO()
            capacity.admit("kuluu", environment={"BEADS_ACTOR": "survey-1"}, stream=stream)
            entry = json.loads((Path(temporary) / capacity.ADMISSIONS).read_text())
        self.assertEqual((entry["rule"], entry["actor"], entry["load1"]), ("idle", "survey-1", 14))
        self.assertIn("admitted by the idle rule", stream.getvalue())

    def test_gate_can_be_skipped(self):
        with patch.object(capacity, "registry_directory") as directory:
            capacity.admit("kuluu", environment={"KULUU_CAPACITY": "off"}, stream=open("/dev/null", "w"))
            directory.assert_not_called()

    def test_timeout_exits_tempfail(self):
        with patch.object(capacity, "measure", return_value=state(load1=14)), \
                self.assertRaises(SystemExit) as exit_:
            capacity.admit("kuluu", wait=0, environment={}, stream=open("/dev/null", "w"))
        self.assertEqual(exit_.exception.code, capacity.EX_TEMPFAIL)


class Reservations(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.directory = Path(self.temporary.name)
        self.addCleanup(self.temporary.cleanup)
        self.host = {"load1": 1.0, "available_mb": 8000}
        self.running = {}
        for name, value in (
                ("running_clients", lambda: self.running),
                # The live host's niced builds would otherwise add yielded cores and admit launches the test expects refused.
                ("yielding_cores", lambda: 0.0),
                ("idle_cores", lambda cpus, directory: (self.host.get("idle", 8.0), {})),
                ("available_memory_mb", lambda: self.host["available_mb"])):
            patcher = patch.object(capacity, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        patcher = patch.dict(capacity.os.environ, {"KULUU_IDLE_RESERVE": "2"})
        patcher.start()
        self.addCleanup(patcher.stop)
        patcher = patch.object(capacity.os, "cpu_count", return_value=8)
        patcher.start()
        self.addCleanup(patcher.stop)
        patcher = patch.object(capacity.os, "getloadavg", lambda: (self.host["load1"], 0, 0))
        patcher.start()
        self.addCleanup(patcher.stop)
        patcher = patch.object(capacity, "registry_directory", return_value=self.directory)
        patcher.start()
        self.addCleanup(patcher.stop)

    def reserve(self, actor, kinds=("kuluu", "reference"), ttl=600.0):
        return capacity.reserve(actor, list(kinds), ttl, directory=self.directory, stream=io.StringIO())

    def test_reservation_counts_as_busy_for_everyone_else(self):
        self.host["idle"] = 4.9  # 4.9 - reserve 2 = 2.9 cores: two pairs of 1.1 fit, three do not
        self.assertEqual(self.reserve("w1"), 0)
        self.assertEqual(self.reserve("w2"), 0)
        self.assertEqual(self.reserve("w3"), capacity.EX_TEMPFAIL)
        state_now = capacity.measure(self.directory)
        self.assertEqual(capacity.paired_slots(state_now), 0)
        self.assertIsNotNone(capacity.refusal(state_now, "kuluu", "w3"))
        self.assertIsNotNone(capacity.refusal(state_now, "kuluu", ""))
        self.assertIsNone(capacity.build_refusal(state(idle_cores=6.0), niced=False))
        self.assertIsNotNone(capacity.build_refusal(state_now, niced=False))
        self.assertIsNone(capacity.build_refusal(state_now))

    def test_quiet_hold_expires_and_ends_with_release(self):
        capacity.quiet("w1", 600, directory=self.directory, stream=io.StringIO())
        self.assertEqual(list(capacity.measure(self.directory)["quiet"]), ["w1"])
        self.assertEqual(capacity.read_quiet(self.directory, time.time() + 601), {})
        capacity.quiet("w1", 1e6, directory=self.directory, stream=io.StringIO())
        self.assertLessEqual(capacity.read_quiet(self.directory, time.time())["w1"],
                             time.time() + capacity.QUIET_MAX_S)
        capacity.quiet("w1", 0, end=True, directory=self.directory, stream=io.StringIO())
        self.assertEqual(capacity.measure(self.directory)["quiet"], {})
        capacity.quiet("w1", 600, directory=self.directory, stream=io.StringIO())
        capacity.release("w1", directory=self.directory, stream=io.StringIO())
        self.assertEqual(capacity.measure(self.directory)["quiet"], {})
        with self.assertRaises(ValueError):
            capacity.quiet("", 600, directory=self.directory, stream=io.StringIO())

    def test_idle_reservation_is_reaped_after_the_grace_and_logged(self):
        self.host["idle"] = 8.0
        self.assertEqual(self.reserve("w1"), 0)
        self.assertEqual(self.reserve("w2"), 0)
        logged, now = [], time.time()
        reap = lambda at: capacity.reap_idle_reservations(
            directory=self.directory, now=at, record=lambda *fields: logged.append(fields))
        self.assertEqual(reap(now + 600), [])
        (self.directory / "4242.json").write_text(json.dumps(
            {"pid": os.getpid(), "kind": "kuluu", "at": now, "actor": "w2"}))
        self.running = {os.getpid(): "kuluu"}
        self.assertEqual(reap(now + 1000), ["w1"])
        self.assertEqual(list(capacity.measure(self.directory)["reservations"]), ["w2"])
        self.assertEqual([entry[0] for entry in logged], ["w1"])

    def test_quiet_window_survives_the_reap_of_an_idle_reservation(self):
        self.host["idle"] = 8.0
        self.assertEqual(self.reserve("w1"), 0)
        capacity.quiet("w1", 600, directory=self.directory, stream=io.StringIO())
        released = capacity.reap_idle_reservations(directory=self.directory, now=time.time() + 1000,
                                                   record=lambda *f: None)
        self.assertEqual(released, ["w1"])
        self.assertEqual(list(capacity.measure(self.directory)["quiet"]), ["w1"])

    def test_an_actor_that_is_building_keeps_its_reservation(self):
        self.host["idle"] = 8.0
        self.assertEqual(self.reserve("w1"), 0)
        self.assertEqual(self.reserve("w2"), 0)
        reap = lambda: capacity.reap_idle_reservations(directory=self.directory, now=time.time() + 1000,
                                                       record=lambda *f: None)
        with capacity.building("w1", directory=self.directory):
            self.assertEqual(reap(), ["w2"])
            self.assertEqual(list(capacity.measure(self.directory)["reservations"]), ["w1"])
        self.assertEqual(reap(), ["w1"])

    def test_a_building_record_of_an_exited_process_does_not_protect_a_reservation(self):
        self.host["idle"] = 8.0
        self.assertEqual(self.reserve("w1"), 0)
        (self.directory / f"1{capacity.BUILDING_SUFFIX}").write_text(json.dumps({"actor": "w1", "pid": 2 ** 22 + 7}))
        released = capacity.reap_idle_reservations(directory=self.directory, now=time.time() + 1000,
                                                   record=lambda *f: None)
        self.assertEqual(released, ["w1"])

    def test_a_recent_launch_keeps_the_reservation_between_scenario_groups(self):
        self.host["idle"] = 8.0
        self.assertEqual(self.reserve("w1"), 0)
        now = time.time()
        (self.directory / capacity.ADMISSIONS).write_text(json.dumps({"actor": "w1", "at": now + 500}) + "\n")
        self.assertEqual(capacity.reap_idle_reservations(directory=self.directory, now=now + 1000,
                                                         record=lambda *f: None), [])

    def test_failed_reserve_leaves_nothing_behind(self):
        self.host["idle"] = 3.0
        self.assertEqual(self.reserve("w1"), capacity.EX_TEMPFAIL)
        self.assertEqual(capacity.measure(self.directory)["reservations"], {})

    def test_reserving_actor_is_admitted_at_once_and_nothing_counts_twice(self):
        self.host["idle"] = 3.3
        self.assertEqual(self.reserve("w1"), 0)
        busy = capacity.measure(self.directory)
        self.assertEqual(capacity.decision(busy, "kuluu", "w1"), (None, "reserved"))
        self.assertEqual(capacity.decision(busy, "reference", "w1"), (None, "reserved"))
        self.assertIsNotNone(capacity.refusal(busy, "reference", "w2"))
        (self.directory / "4242.json").write_text(json.dumps(
            {"pid": os.getpid(), "kind": "kuluu", "at": time.time(), "actor": "w1"}))
        converted = capacity.measure(self.directory)
        self.assertEqual(converted["reservations"]["w1"]["unfilled"], ["reference"])
        self.assertEqual(capacity.reserved_for(converted), (capacity.COST["reference"]["cpu"],
                                                            capacity.COST["reference"]["memory_mb"]))
        self.assertIsNotNone(capacity.refusal(converted, "kuluu", "w1"))
        self.assertIn("Reserved: w1 holds reference", capacity.summary(converted))

    def test_admit_uses_the_reservation_and_logs_it(self):
        self.host["idle"] = 3.5
        self.reserve("w1")
        stream = io.StringIO()
        capacity.admit("kuluu", wait=0, environment={"BEADS_ACTOR": "w1"}, stream=stream)
        self.assertIn("admitted by the reserved rule", stream.getvalue())
        entry = json.loads((self.directory / capacity.ADMISSIONS).read_text())
        self.assertEqual((entry["rule"], entry["actor"]), ("reserved", "w1"))
        with self.assertRaises(SystemExit) as refused:
            capacity.admit("kuluu", wait=0, environment={"BEADS_ACTOR": "w2"}, stream=io.StringIO())
        self.assertEqual(refused.exception.code, capacity.EX_TEMPFAIL)

    def test_adopt_moves_the_admission_record_to_the_child_client(self):
        capacity.admit("kuluu", wait=0, environment={"BEADS_ACTOR": "w1"}, stream=io.StringIO())
        self.assertTrue((self.directory / f"{os.getpid()}.json").exists())
        capacity.adopt(4242, "kuluu", environment={"BEADS_ACTOR": "w1"})
        self.assertFalse((self.directory / f"{os.getpid()}.json").exists())
        entry = json.loads((self.directory / "4242.json").read_text())
        self.assertEqual((entry["pid"], entry["kind"], entry["actor"]), (4242, "kuluu", "w1"))

    def test_reservation_survives_client_exit_until_release_or_ttl(self):
        self.host["idle"] = 4.0
        self.reserve("w1")
        (self.directory / "w1.json").write_text("{}")
        self.assertEqual(capacity.measure(self.directory)["reservations"]["w1"]["unfilled"], ["kuluu", "reference"])
        self.assertTrue(capacity.release("w1", directory=self.directory, stream=io.StringIO()))
        self.assertEqual(capacity.measure(self.directory)["reservations"], {})
        self.assertFalse(capacity.release("w1", directory=self.directory, stream=io.StringIO()))

    def test_expired_reservation_is_dropped_and_frees_the_room(self):
        self.host["idle"] = 4.0
        self.reserve("w1", ttl=0.01)
        time.sleep(0.05)
        expired = capacity.measure(self.directory)
        self.assertEqual(expired["reservations"], {})
        self.assertIsNone(capacity.refusal(expired, "kuluu", "w2"))
        self.assertEqual(len(list(self.directory.glob("*.reservation"))), 1)
        capacity.measure(self.directory, prune=True)
        self.assertEqual(list(self.directory.glob("*.reservation")), [])

    def test_renewal_does_not_double_count_and_memory_is_held(self):
        self.host["idle"] = 10.0
        self.assertEqual(self.reserve("w1"), 0)
        self.assertEqual(self.reserve("w1"), 0)
        self.host["available_mb"] = 2700
        self.assertEqual(self.reserve("w2", ("reference",)), capacity.EX_TEMPFAIL)
        held = capacity.measure(self.directory)
        self.assertIn("memory", capacity.refusal(dict(held, idle_cores=20.0), "reference", "w2"))

    def test_bad_input(self):
        with self.assertRaises(ValueError):
            self.reserve("../x")
        self.assertEqual(capacity.parse_ttl("90m"), 5400)
        self.assertEqual(capacity.parse_ttl("2h"), 7200)
        with self.assertRaises(ValueError):
            capacity.parse_ttl("soon")

    def test_hook_lets_a_reserved_worker_through_at_zero_slots(self):
        full = state(load1=20, reservations={"survey-w12": ["kuluu", "reference"]})
        brief = {"description": "[standard] trial", "prompt": "BEADS_ACTOR=survey-w12 run-client.py"}
        self.assertEqual(capacity.hook_decision(brief, full)[0], False)
        self.assertIn("holds a reservation", capacity.hook_decision(brief, full)[1])
        sentence = dict(brief, prompt="Actor: survey-w12. Launch run-client.py")
        self.assertIn("holds a reservation", capacity.hook_decision(sentence, full)[1])
        self.assertTrue(capacity.hook_decision(dict(brief, prompt="BEADS_ACTOR=other run-client.py"), full)[0])
        short = state(load1=20, reservations={"survey-w1": ["kuluu"]})
        self.assertTrue(capacity.hook_decision(brief, short)[0])

    def test_holder_build_ignores_its_own_reservation(self):
        held = state(load1=10, reservations={"w1": ["kuluu", "reference"]})
        self.assertIsNotNone(capacity.build_refusal(held, niced=False))
        self.assertIsNone(capacity.build_refusal(held, "w1", niced=False))
        with patch.object(capacity, "measure", return_value=held):
            _, admitted = capacity.wait_for_build(wait=0, environment={"BEADS_ACTOR": "w1"}, stream=io.StringIO(),
                                                  niced=False)
        self.assertTrue(admitted)


class CommandLine(unittest.TestCase):
    def test_reserve_kuluu_flag_is_refused(self):
        argv = ["host_capacity.py", "reserve", "--actor", "w1", "--kuluu"]
        with patch("sys.argv", argv), patch("sys.stderr", new_callable=io.StringIO) as err, \
                patch.object(capacity, "reserve") as reserve, self.assertRaises(SystemExit) as exit_:
            capacity.main()
        self.assertEqual(exit_.exception.code, 2)
        self.assertIn("--kuluu", err.getvalue())
        reserve.assert_not_called()


class IdleSamples(unittest.TestCase):
    """Snapshots are (idle, total) ticks on 10 CPUs, so a 0.6 idle share is 6 cores."""

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.directory = Path(self.temporary.name)
        self.now = 1000.0
        self.slept = 0.0

    def tearDown(self):
        self.temporary.cleanup()

    def sample(self, readings):
        readings = iter(readings)

        def sleep(seconds):
            self.slept += seconds
            self.now += seconds
        return capacity.idle_cores(10, self.directory, snapshot=lambda: next(readings),
                                   clock=lambda: self.now, sleep=sleep)

    def test_empty_history_takes_two_fresh_samples(self):
        self.assertEqual(self.sample([(0, 0), (60, 100), (110, 200)]), (5.0, {"short": 5.0}))
        self.assertEqual(self.slept, 4.0)

    def test_recent_snapshots_stand_in_for_fresh_samples(self):
        self.sample([(0, 0), (60, 100), (120, 200)])
        self.now += 3.0
        self.assertEqual(self.sample([(180, 300)]), (6.0, {"short": 6.0}))
        self.assertEqual(self.slept, 4.0)

    def test_the_last_minute_can_lower_the_reading(self):
        self.sample([(0, 0), (20, 100), (40, 200)])
        self.now += 30.0
        idle, detail = self.sample([(140, 1000), (230, 1100), (320, 1200)])
        self.assertEqual(detail, {"short": 9.0, "minute": 2.7})
        self.assertEqual(idle, 2.7)

    def test_counter_reset_is_ignored_and_no_counters_give_none(self):
        self.sample([(500, 1000), (560, 1100), (620, 1200)])
        self.now += 3.0
        self.assertEqual(self.sample([(0, 0), (70, 100), (140, 200)])[0], 7.0)
        self.assertEqual(capacity.idle_cores(10, self.directory, snapshot=lambda: None), (None, {}))


class WatchTest(unittest.TestCase):
    def run_watch(self, states, slots=1, timeout=100.0, stream_changes=False):
        samples, now, out = iter(states), [0.0], io.StringIO()
        def sleep(seconds):
            now[0] += seconds
        code = capacity.watch(slots, timeout=timeout, poll=10.0, stream_changes=stream_changes, out=out,
                              clock=lambda: now[0], sleep=sleep, probe=lambda: next(samples))
        return code, out.getvalue().splitlines(), now[0]

    def test_returns_once_slots_free(self):
        busy, free = state(idle_cores=0.0), state(idle_cores=6.0)
        code, lines, elapsed = self.run_watch([busy, busy, free])
        self.assertEqual((code, len(lines), elapsed), (0, 1, 20.0))
        self.assertIn("Room for 2", lines[0])

    def test_stream_prints_each_change(self):
        busy, free = state(idle_cores=0.0), state(idle_cores=6.0)
        code, lines, _ = self.run_watch([busy, busy, free], stream_changes=True)
        self.assertEqual((code, len(lines)), (0, 2))

    def test_timeout_exits_tempfail(self):
        code, lines, _ = self.run_watch([state(idle_cores=0.0)] * 20, timeout=25.0)
        self.assertEqual(code, capacity.EX_TEMPFAIL)
        self.assertTrue(lines[-1].startswith("Timeout:"))

    def test_watch_with_claim_keeps_waiting_after_a_refused_reserve(self):
        free = state(idle_cores=4.0)
        claims = iter([75, 0])
        now = [0.0]
        out = io.StringIO()
        code = capacity.watch(1, timeout=100.0, poll=10.0, out=out, clock=lambda: now[0],
                              sleep=lambda s: now.__setitem__(0, now[0] + s), probe=lambda: free,
                              claim=lambda: next(claims))
        self.assertEqual(code, 0)
        self.assertEqual(now[0], 10.0)

    def test_watch_rechecks_the_reserve_predicate_before_exit_zero(self):
        free, busy = state(idle_cores=6.0), state(idle_cores=0.0)
        samples, now = iter([free, busy, free, free]), [0.0]
        code = capacity.watch(1, timeout=100.0, poll=10.0, out=io.StringIO(), clock=lambda: now[0],
                              sleep=lambda s: now.__setitem__(0, now[0] + s), probe=lambda: next(samples),
                              actor="a-w1", kinds=["kuluu", "reference"])
        self.assertEqual((code, now[0]), (0, 10.0))

    def test_reserve_refusal_matches_what_watch_needs(self):
        self.assertIsNone(capacity.reserve_refusal(state(idle_cores=6.0), "a-w1", ["kuluu", "reference"]))
        self.assertIn("idle", capacity.reserve_refusal(state(idle_cores=0.0), "a-w1", ["kuluu", "reference"]))
        self.assertIn("memory", capacity.reserve_refusal(state(idle_cores=6.0, available_mb=1600), "a-w1", ["kuluu"]))


if __name__ == "__main__":
    unittest.main()
