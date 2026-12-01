"""Admission rules of the host capacity gate, without reading the live host."""
import unittest
from unittest.mock import patch

import host_capacity as capacity


def state(kuluu=0, reference=0, load1=1.0, available_mb=8000, actors=(), budget=4.0, cpus=8):
    units = kuluu * capacity.COST["kuluu"]["units"] + reference * capacity.COST["reference"]["units"]
    return {"cpus": cpus, "budget": budget, "load_limit": 1.5, "reserve_mb": 1536,
            "clients": {"kuluu": kuluu, "reference": reference}, "units": units,
            "load1": load1, "available_mb": available_mb, "actors": list(actors)}


class Admission(unittest.TestCase):
    def test_fits_within_budget(self):
        self.assertIsNone(capacity.refusal(state(kuluu=1, reference=1), "kuluu"))

    def test_units_over_budget_wait(self):
        self.assertIn("client units", capacity.refusal(state(kuluu=2, reference=3), "kuluu"))

    def test_actor_with_a_client_may_finish_its_pair(self):
        full = state(kuluu=3, reference=2, actors=("survey-1",))
        self.assertIsNone(capacity.refusal(full, "reference", "survey-1"))
        self.assertIsNotNone(capacity.refusal(full, "reference", "survey-2"))

    def test_load_and_memory_wait(self):
        self.assertIn("load", capacity.refusal(state(load1=13), "reference"))
        self.assertIn("memory", capacity.refusal(state(available_mb=1800), "kuluu"))

    def test_paired_slots(self):
        self.assertEqual(capacity.paired_slots(state()), 2)
        self.assertEqual(capacity.paired_slots(state(kuluu=1, reference=1)), 1)
        self.assertEqual(capacity.paired_slots(state(load1=20)), 0)
        self.assertEqual(capacity.paired_slots(state(available_mb=2500)), 1)

    def test_gate_can_be_skipped(self):
        with patch.object(capacity, "registry_directory") as directory:
            capacity.admit("kuluu", environment={"KULUU_CAPACITY": "off"}, stream=open("/dev/null", "w"))
            directory.assert_not_called()

    def test_timeout_exits_tempfail(self):
        with patch.object(capacity, "measure", return_value=state(kuluu=4)), \
                self.assertRaises(SystemExit) as exit_:
            capacity.admit("kuluu", wait=0, environment={}, stream=open("/dev/null", "w"))
        self.assertEqual(exit_.exception.code, capacity.EX_TEMPFAIL)


if __name__ == "__main__":
    unittest.main()
