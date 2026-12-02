"""Admission rules of the host capacity gate, without reading the live host."""
import unittest
from unittest.mock import patch

import host_capacity as capacity


def state(kuluu=0, reference=0, load1=1.0, pending_load=0.0, available_mb=8000, actors=(), cpus=8, idle_cores=None):
    return {"cpus": cpus, "load_limit": 1.5, "idle_reserve": 2.0, "reserve_mb": 1536,
            "clients": {"kuluu": kuluu, "reference": reference}, "pending_load": pending_load,
            "load1": load1, "available_mb": available_mb, "actors": list(actors), "idle_cores": idle_cores}


class Admission(unittest.TestCase):
    def test_client_count_alone_never_refuses(self):
        self.assertIsNone(capacity.refusal(state(kuluu=9, reference=9), "kuluu"))

    def test_load_over_the_limit_waits(self):
        self.assertIn("load", capacity.refusal(state(load1=13), "reference"))
        self.assertIsNone(capacity.refusal(state(load1=11.5), "reference"))
        self.assertIn("load", capacity.refusal(state(load1=11.5), "kuluu"))

    def test_idle_cpus_admit_a_launch_that_a_high_load_reading_would_refuse(self):
        self.assertIn("no CPU sample", capacity.refusal(state(load1=40), "kuluu"))
        self.assertIsNone(capacity.refusal(state(load1=40, idle_cores=3.5), "kuluu"))
        self.assertIn("only 2.5 cores are idle", capacity.refusal(state(load1=40, idle_cores=2.5), "kuluu"))
        self.assertIsNotNone(capacity.refusal(state(load1=40, idle_cores=3.5, pending_load=1.0), "kuluu"))
        self.assertEqual(capacity.paired_slots(state(load1=40, idle_cores=4.2)), 2)
        self.assertIn("4.2 cores idle by sample", capacity.summary(state(load1=40, idle_cores=4.2)))

    def test_the_idle_share_comes_from_the_last_top_report(self):
        report = "CPU usage: 5.0% user, 5.0% sys, 90.0% idle\nx\nCPU usage: 33.2% user, 31.3% sys, 35.5% idle\n"
        with patch.object(capacity.sys, "platform", "darwin"), \
                patch.object(capacity.subprocess, "run") as run:
            run.return_value.stdout = report
            self.assertAlmostEqual(capacity.idle_cores(10), 3.55)
            run.return_value.stdout = "no report"
            self.assertIsNone(capacity.idle_cores(10))

    def test_recent_launches_count_before_the_load_shows_them(self):
        self.assertIsNone(capacity.refusal(state(load1=10), "kuluu"))
        self.assertIn("recent launches", capacity.refusal(state(load1=10, pending_load=1.6), "kuluu"))

    def test_pending_load_fades_as_the_average_catches_up(self):
        records = [{"kind": "kuluu", "at": 100.0}, {"kind": "reference", "at": 100.0}]
        self.assertAlmostEqual(capacity.pending_load(records, 100.0), 1.05)
        self.assertAlmostEqual(capacity.pending_load(records, 160.0), 1.05 / 2.718281828, places=3)
        self.assertLess(capacity.pending_load(records, 700.0), 0.001)

    def test_actor_with_a_client_may_finish_its_pair(self):
        busy = state(load1=13, actors=("survey-1",))
        self.assertIsNone(capacity.refusal(busy, "reference", "survey-1"))
        self.assertIsNotNone(capacity.refusal(busy, "reference", "survey-2"))
        self.assertIn("memory", capacity.refusal(state(available_mb=1700, actors=("survey-1",)), "reference", "survey-1"))

    def test_memory_waits(self):
        self.assertIn("memory", capacity.refusal(state(available_mb=1800), "kuluu"))

    def test_paired_slots(self):
        self.assertEqual(capacity.paired_slots(state()), 7)
        self.assertEqual(capacity.paired_slots(state(load1=10)), 1)
        self.assertEqual(capacity.paired_slots(state(load1=10, pending_load=1.05)), 0)
        self.assertEqual(capacity.paired_slots(state(load1=20)), 0)
        self.assertEqual(capacity.paired_slots(state(available_mb=2500)), 1)

    def test_summary_names_load_and_memory_only(self):
        text = capacity.summary(state(kuluu=2, reference=1, pending_load=0.8))
        self.assertIn("2 Kuluu + 1 reference clients; load 1.0 plus 0.8 from recent launches", text)
        self.assertNotIn("units", text)

    def test_gate_can_be_skipped(self):
        with patch.object(capacity, "registry_directory") as directory:
            capacity.admit("kuluu", environment={"KULUU_CAPACITY": "off"}, stream=open("/dev/null", "w"))
            directory.assert_not_called()

    def test_timeout_exits_tempfail(self):
        with patch.object(capacity, "measure", return_value=state(load1=14)), \
                self.assertRaises(SystemExit) as exit_:
            capacity.admit("kuluu", wait=0, environment={}, stream=open("/dev/null", "w"))
        self.assertEqual(exit_.exception.code, capacity.EX_TEMPFAIL)


if __name__ == "__main__":
    unittest.main()
