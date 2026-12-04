"""Admission rules of the host capacity gate, without reading the live host."""
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import host_capacity as capacity


def state(kuluu=0, reference=0, load1=1.0, pending_load=0.0, available_mb=8000, actors=None, cpus=8, idle_cores=None):
    return {"cpus": cpus, "load_limit": 1.5, "idle_reserve": 2.0, "reserve_mb": 1536,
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
        self.assertIsNone(capacity.build_refusal(state(load1=30, idle_cores=3.5)))
        self.assertIn("less than 1 core", capacity.build_refusal(state(load1=1, idle_cores=2.5)))

    def test_without_counters_the_load_limit_decides(self):
        self.assertIn("no CPU counters", capacity.refusal(state(load1=14), "kuluu"))
        self.assertEqual(capacity.decision(state(load1=1), "kuluu"), (None, "load"))

    def test_recent_launches_count_before_the_load_shows_them(self):
        self.assertIsNone(capacity.refusal(state(load1=10), "kuluu"))
        self.assertIn("recent launches", capacity.refusal(state(load1=10, pending_load=1.6), "kuluu"))

    def test_pending_load_fades_as_the_average_catches_up(self):
        records = [{"kind": "kuluu", "at": 100.0}, {"kind": "reference", "at": 100.0}]
        self.assertAlmostEqual(capacity.pending_load(records, 100.0), 1.55)
        self.assertAlmostEqual(capacity.pending_load(records, 160.0), 1.55 / 2.718281828, places=3)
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

    def test_paired_slots(self):
        self.assertEqual(capacity.paired_slots(state()), 7)
        self.assertEqual(capacity.paired_slots(state(load1=10)), 1)
        self.assertEqual(capacity.paired_slots(state(load1=10, pending_load=1.05)), 0)
        self.assertEqual(capacity.paired_slots(state(load1=20)), 0)
        self.assertEqual(capacity.paired_slots(state(available_mb=2500)), 1)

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

    def test_build_waits_for_a_core_of_room(self):
        self.assertIsNone(capacity.build_refusal(state(load1=10)))
        self.assertIn("less than 1 core", capacity.build_refusal(state(load1=11.5)))
        self.assertIsNone(capacity.build_refusal(state(load1=14, idle_cores=3.5)))

    def test_loaded_build_runs_with_one_job_after_the_wait(self):
        with patch.object(capacity, "measure", return_value=state(load1=14)):
            loaded, admitted = capacity.wait_for_build(wait=0, environment={}, stream=io.StringIO())
        self.assertFalse(admitted)
        self.assertEqual(loaded["load1"], 14)
        self.assertEqual(capacity.wait_for_build(environment={"KULUU_CAPACITY": "off"}), (None, True))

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


if __name__ == "__main__":
    unittest.main()
