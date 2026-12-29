"""Tests for the reference Trade driver's waits, with a stub control port."""
import unittest
from unittest import mock

import reference_trade


class SlowMenus(reference_trade.Control):
    """Opens the next menu only after `lag` further state reads."""

    def __init__(self, route, lag):
        super().__init__(0)
        self.top, self.route, self.lag, self.due, self.keys = "", route, lag, None, []

    def call(self, cmd, args=None):
        if cmd == "keys":
            self.keys.append(args["keys"][0])
            target = self.route.get((self.top, args["keys"][0]))
            if target is not None:
                self.due = [self.lag, target]
            return {}
        if cmd == "state":
            if self.due:
                if self.due[0] == 0:
                    self.top, self.due = self.due[1], None
                else:
                    self.due[0] -= 1
            return {"menu": self.top}
        return {"last": 0, "lines": []}


class OpenTrade(unittest.TestCase):
    def setUp(self):
        clock = iter(range(10**6))
        self.enterContext(mock.patch.object(reference_trade.time, "sleep"))
        self.enterContext(mock.patch.object(reference_trade.time, "monotonic", lambda: next(clock) * 0.2))

    def test_a_late_trade_window_gets_no_extra_key(self):
        c = SlowMenus({("", "numpad-"): "menuwind", ("menuwind", "enter"): "handover"}, lag=8)
        self.assertTrue(reference_trade.open_trade(c))
        self.assertEqual(c.keys, ["numpad-", "enter"])

    def test_a_window_that_never_opens_fails(self):
        c = SlowMenus({("", "numpad-"): "menuwind"}, lag=0)
        with self.assertRaises(SystemExit):
            reference_trade.open_trade(c, rows=2)


if __name__ == "__main__":
    unittest.main()
