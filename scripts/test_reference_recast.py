"""Fake-transport tests for reference_recast and the pair_state recasts readers."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import pair_state as ps  # noqa: E402
import reference_recast as rr  # noqa: E402
from reference_readback import ReadbackError  # noqa: E402
from test_reference_packet_tap import serve  # noqa: E402

PIN = next(iter(rr.PINS.values()))
COMMIT, GAME = next(iter(rr.PINS))
SIG = [word for _, word in PIN["signature"]]


def reply(spells=(), abilities=(), sig=None, **extra):
    return dict({"sig": sig or SIG, "spells": list(spells), "abilities": list(abilities)}, **extra)


class Template(unittest.TestCase):
    def test_reads_only_and_names_both_tables(self):
        code = rr.build_code(PIN)
        self.assertIn(str(PIN["spell_table"]), code)
        self.assertIn(str(PIN["ability_table"]), code)
        self.assertNotIn("@", code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_pin_and_signature_fail_closed(self):
        with self.assertRaises(ReadbackError):
            rr.lookup_pin("0" * 40, GAME)
        with self.assertRaises(ReadbackError):
            rr.recasts_of(reply(sig=[1, 2, 3, 4]), PIN)
        with self.assertRaises(ReadbackError):
            rr.recasts_of(reply(sig=SIG[:2]), PIN)

    def test_error_and_bad_reply_raise(self):
        with self.assertRaises(ReadbackError):
            rr.recasts_of(reply(error="bad address"), PIN)
        with self.assertRaises(ReadbackError):
            rr.recasts_of({"ok": True}, PIN)


class Normalise(unittest.TestCase):
    def test_ticks_round_up_to_seconds_and_sort_by_id(self):
        out = rr.recasts_of(reply(
            spells=[{"id": 57, "ticks": 601}, {"id": 4, "ticks": 60}],
            abilities=[{"slot": 3, "id": 8, "ticks": 1}],
        ), PIN)
        self.assertEqual(out["spells"], [{"id": 4, "remaining_seconds": 1}, {"id": 57, "remaining_seconds": 11}])
        self.assertEqual(out["abilities"], [{"id": 8, "remaining_seconds": 1}])

    def test_shared_group_keeps_the_longer_timer(self):
        out = rr.recasts_of(reply(abilities=[{"slot": 1, "id": 5, "ticks": 60}, {"slot": 2, "id": 5, "ticks": 300}]), PIN)
        self.assertEqual(out["abilities"], [{"id": 5, "remaining_seconds": 5}])

    def test_empty_lua_tables_are_no_timers(self):
        out = rr.recasts_of({"sig": SIG, "spells": {}, "abilities": {}}, PIN)
        self.assertEqual(out, {"spells": [], "abilities": []})


class OverControlPort(unittest.TestCase):
    def test_read_recasts_sends_one_lua_action(self):
        port, seen = serve(lambda code: json.dumps(reply(spells=[{"id": 1, "ticks": 120}])))
        out = rr.read_recasts(rr.Control(port), PIN)
        self.assertEqual(out["spells"], [{"id": 1, "remaining_seconds": 2}])
        self.assertEqual(len(seen), 1)


class PairStateReaders(unittest.TestCase):
    def test_reference_reader_uses_one_lua_call(self):
        seen = []

        def call(cmd, args):
            seen.append(cmd)
            return reply(spells=[{"id": 9, "ticks": 90}])
        out = ps.ref_recasts(call, pin=PIN)
        self.assertEqual(out["spells"], [{"id": 9, "remaining_seconds": 2}])
        self.assertEqual(seen, ["lua"])

    def test_reference_signature_mismatch_is_unavailable(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_recasts(lambda cmd, args: reply(sig=[0, 0, 0, 0]), pin=PIN)

    def test_kuluu_reader_normalises_and_sorts(self):
        def query(name, **fields):
            self.assertEqual(name, "recasts")
            return {"status": "ok",
                    "spells": {"status": "ok", "entries": [{"id": 7, "remaining_seconds": 3}, {"id": 2, "remaining_seconds": 9}]},
                    "abilities": {"status": "ok", "entries": [{"id": 6, "remaining_seconds": 30}]}}
        out = ps.kuluu_recasts(query)
        self.assertEqual([e["id"] for e in out["spells"]], [2, 7])
        self.assertEqual(out["abilities"], [{"id": 6, "remaining_seconds": 30}])

    def test_kuluu_scene_unavailable_raises(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.kuluu_recasts(lambda name, **f: {"status": "scene_unavailable"})

    def test_kuluu_table_not_ready_is_empty_not_failure(self):
        out = ps.kuluu_recasts(lambda name, **f: {"status": "ok", "spells": {"status": "unavailable", "entries": []},
                                                   "abilities": {"status": "not_received", "entries": []}})
        self.assertEqual(out, {"spells": [], "abilities": []})

    def test_section_is_registered_on_both_sides(self):
        self.assertIn("recasts", ps.SECTIONS)
        self.assertIn("recasts", ps.REF_READERS)
        self.assertIn("recasts", ps.KULUU_READERS)
        self.assertEqual(ps.sections_for(["recasts.spells[0].remaining_seconds"]), ["recasts"])


if __name__ == "__main__":
    unittest.main()
