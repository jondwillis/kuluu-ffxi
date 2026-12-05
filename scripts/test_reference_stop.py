"""Check the bounded stop and the disconnect reset with mocks only."""

import signal
import unittest

from reference_stop import reset_disconnecting_sql, stop_reference


class Fake:
    def __init__(self, dies_after=None, dies_on_term=False):
        self.now = 0.0
        self.sent = 0
        self.signals = []
        self.dies_after = dies_after
        self.dies_on_term = dies_on_term
        self.dead = False

    def clock(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds

    def alive(self, _pid):
        if self.dies_after is not None and self.sent and self.now >= self.dies_after:
            self.dead = True
        return not self.dead

    def send(self):
        self.sent += 1

    def kill(self, pid, sig):
        self.signals.append((pid, sig))
        if self.dies_on_term:
            self.dead = True

    def run(self, pid=4242):
        return stop_reference(pid, self.send, wait=30, term_wait=5, alive=self.alive,
                              kill=self.kill, clock=self.clock, sleep=self.sleep)


class Stop(unittest.TestCase):
    def test_clean_exit_sends_no_signal(self):
        fake = Fake(dies_after=3)
        self.assertEqual(fake.run(), "exited")
        self.assertEqual((fake.sent, fake.signals), (1, []))

    def test_hang_gets_sigterm_to_exact_pid_after_deadline(self):
        fake = Fake(dies_on_term=True)
        self.assertEqual(fake.run(), "terminated")
        self.assertEqual(fake.signals, [(4242, signal.SIGTERM)])
        self.assertGreaterEqual(fake.now, 30)

    def test_survivor_is_reported_stuck_without_sigkill(self):
        fake = Fake()
        self.assertEqual(fake.run(), "stuck")
        self.assertEqual(fake.signals, [(4242, signal.SIGTERM)])

    def test_dead_process_needs_nothing(self):
        fake = Fake()
        fake.dead = True
        self.assertEqual(fake.run(), "exited")
        self.assertEqual(fake.sent, 0)

    def test_refuses_unsafe_pids(self):
        for pid in (0, 1, -5, True, "7"):
            with self.assertRaises(ValueError):
                Fake().run(pid)


class Reset(unittest.TestCase):
    def test_single_character_update(self):
        sql = reset_disconnecting_sql(7)
        self.assertEqual(sql[0], "UPDATE char_flags SET disconnecting=0 WHERE charid=7;")
        self.assertFalse(any(word in " ".join(sql) for word in ("DELETE", "INSERT", "REPLACE")))

    def test_rejects_bad_ids(self):
        for value in (0, -1, True, "7", None):
            with self.assertRaises(ValueError):
                reset_disconnecting_sql(value)


if __name__ == "__main__":
    unittest.main()
