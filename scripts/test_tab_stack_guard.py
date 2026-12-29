import os
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import pair_drive as pd  # noqa: E402
import reference_text  # noqa: E402
import tab_stack_guard as guard  # noqa: E402


def row(ident, x, y=-50.2, z=368.0):
    return {"id": ident, "name": f"a{ident}", "position": {"x": x, "y": y, "z": z}}


STACKED = [row(1, -432.0), row(2, -432.0), row(3, -432.0)]
APART = [row(1, -432.0), row(2, -432.0), row(3, -431.0)]


class FakeCall:
    def __init__(self, rows, player=True):
        self.rows, self.player, self.sent = rows, player, []

    def __call__(self, cmd, args=None):
        self.sent.append(cmd)
        if cmd == "state":
            return {"player": {"id": 1}} if self.player else {"menu": ""}
        return self.rows if cmd == "entities" else {"ok": True}


class GuardTest(unittest.TestCase):
    def test_refuses_each_cycle_key_on_a_stacked_pair(self):
        for name in ("tab", "shift+tab", "numpad0"):
            with self.assertRaisesRegex(guard.StackedActors, r"a2 \(2\) and a3 \(3\)"):
                guard.check(FakeCall(STACKED), ["enter", name])

    def test_own_character_does_not_count(self):
        guard.check(FakeCall(APART), ["tab"])

    def test_other_keys_send_no_probe(self):
        call = FakeCall(STACKED)
        guard.check(call, ["enter", "escape", "s"])
        self.assertEqual(call.sent, [])

    def test_out_of_zone_and_override_pass(self):
        guard.check(FakeCall(STACKED, player=False), ["tab"])
        with mock.patch.dict(os.environ, {guard.OVERRIDE: "1"}):
            guard.check(FakeCall(STACKED), ["tab"])


class DriverTest(unittest.TestCase):
    def test_pair_drive_does_not_send_the_key(self):
        ref, call = pd.Reference(1), FakeCall(STACKED)
        ref.call = call
        with self.assertRaises(pd.DriveError):
            ref.keys(["tab"])
        self.assertNotIn("keys", call.sent)
        call.rows = APART
        ref.keys(["tab"])
        self.assertIn("keys", call.sent)

    def test_reference_text_does_not_push_the_key(self):
        control = mock.Mock()
        control.request = FakeCall(STACKED)
        with mock.patch.object(reference_text, "Control", return_value=control):
            with self.assertRaises(reference_text.TextError):
                reference_text.run(1, "keys", reference_text.key_items(["tab"]))
        control.lua.assert_not_called()


if __name__ == "__main__":
    unittest.main()
