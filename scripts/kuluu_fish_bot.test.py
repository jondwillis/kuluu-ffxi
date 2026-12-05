"""Offline tests for the Kuluu fishing bot; no client access."""
import json
import runpy
import unittest
from pathlib import Path

Bot = runpy.run_path(str(Path(__file__).with_name("kuluu_fish_bot.py")))["Bot"]
REC = Path(__file__).resolve().parents[1] / "build/survey-131d-w16/kfights.jsonl"


def ev(t, **kw):
    return {"type": t, **kw}


def prog(hp, left=None, golden=False):
    return ev("fishing_progress", fish_hp=hp, arrow=None if left is None else {"left": left, "golden": golden})


class BotTests(unittest.TestCase):
    def run_stream(self, stream):
        t = [0.0]
        bot = Bot(lambda k: None, clock=lambda: t[0])
        res = None
        for e in stream:
            t[0] += 0.3
            res = bot.feed(e)
            if res is not None:
                break
        return bot, res

    def test_arrows_enter_and_result(self):
        bot, res = self.run_stream([
            ev("self_server_status", status=56), prog(2000),
            ev("self_server_status", status=57), prog(2000), prog(1990, True), prog(1980, True),
            prog(1970, False), prog(1960, False), prog(1950, True), prog(0), prog(0),
            ev("self_server_status", status=60)])
        self.assertEqual(bot.sent, ["numpad4", "numpad6", "numpad4", "enter"])
        self.assertEqual(res, 60)

    def test_ignores_progress_before_fight(self):
        bot, res = self.run_stream([prog(1000, True), ev("self_server_status", status=56), ev("self_server_status", status=0)])
        self.assertEqual(bot.sent, [])
        self.assertIsNone(res)

    def test_enter_repeats_after_gap(self):
        bot, _ = self.run_stream([ev("self_server_status", status=57)] + [prog(0)] * 12)
        self.assertEqual(bot.sent.count("enter"), 3)

    @unittest.skipUnless(REC.exists(), "recorded stream absent")
    def test_recorded_fights(self):
        for line in REC.read_text().splitlines():
            events = [json.loads(e[1]) for e in json.loads(line)["events"]]
            bot, res = self.run_stream(events)
            if any(e.get("status") == 57 for e in events):
                self.assertIsNotNone(res)
                self.assertTrue(set(bot.sent) <= {"numpad4", "numpad6", "enter"})


if __name__ == "__main__":
    unittest.main()
