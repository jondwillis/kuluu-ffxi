#!/usr/bin/env python3
import unittest

import zone_ready as zr


class Clock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


IN_230 = {"zone_id": 230, "input_mode": "world", "session": {"status": "in_zone"}}


class WaitTest(unittest.TestCase):
    def run_wait(self, fixed, arrives=None, reference=False, state=lambda: IN_230, **kw):
        clock = Clock()
        log = lambda: zr.ARRIVED if arrives is not None and clock() >= arrives else ""
        return zr.wait(230, 0.0, fixed, state=state, read_log=log, reference=reference, clock=clock,
                       sleep=clock.sleep, **kw)

    def test_kuluu_alone_returns_a_margin_after_the_arrival(self):
        self.assertEqual(self.run_wait(22, arrives=7), 7 + zr.ARRIVED_MARGIN)

    def test_the_reference_floor_holds_after_an_early_arrival(self):
        self.assertEqual(self.run_wait(22, arrives=7, reference=True), zr.REFERENCE_FLOOR)

    def test_a_shorter_fixed_wait_is_never_lengthened(self):
        self.assertEqual(self.run_wait(18, arrives=7, reference=True), 18)

    def test_no_arrival_line_takes_the_whole_fixed_wait(self):
        self.assertEqual(self.run_wait(22), 22)

    def test_a_stale_zone_state_alone_proves_nothing(self):
        self.assertEqual(self.run_wait(12, state=lambda: IN_230), 12)

    def test_a_client_outside_the_zone_times_out(self):
        with self.assertRaises(TimeoutError):
            self.run_wait(5, arrives=1, state=lambda: {**IN_230, "zone_id": 100}, timeout=10)

    def test_a_loading_client_is_waited_for_past_the_fixed_wait(self):
        clock = Clock()
        state = lambda: IN_230 if clock() >= 9 else {**IN_230, "input_mode": None}
        self.assertEqual(zr.wait(230, 0.0, 5, state=state, clock=clock, sleep=clock.sleep), 9)

    def test_the_reference_alone_takes_the_fixed_wait(self):
        clock = Clock()
        self.assertEqual(zr.wait(230, 0.0, 22, reference=True, clock=clock, sleep=clock.sleep), 22)


class WaitUntilTest(unittest.TestCase):
    def test_returns_as_soon_as_ready_or_at_the_cap(self):
        clock = Clock()
        self.assertTrue(zr.wait_until(lambda: clock() >= 1, 12, clock=clock, sleep=clock.sleep))
        self.assertEqual(clock(), 1)
        self.assertFalse(zr.wait_until(lambda: False, 2, clock=clock, sleep=clock.sleep))
        self.assertEqual(clock(), 3)


if __name__ == "__main__":
    unittest.main()
