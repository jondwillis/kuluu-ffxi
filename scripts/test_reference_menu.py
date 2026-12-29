"""Fake-transport tests for reference_menu and the pair_state reference menu_stack reader."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import pair_state as ps  # noqa: E402
import reference_menu as rm  # noqa: E402
from reference_readback import ReadbackError  # noqa: E402
from test_reference_packet_tap import serve  # noqa: E402

PIN = next(iter(rm.PINS.values()))
COMMIT, GAME = next(iter(rm.PINS))
SIG = list(PIN["signature"][1:])


def window(name, cursor=1, length=4, flags=0, state=0, title=None, **extra):
    w = {"addr": 0x1000, "name": f"menu    {name}".ljust(16), "flags": flags, "state": state, "closing": 0,
         "hold": 0, "focus_ok": 0, "layer": 2, "cursor": cursor, "length": length}
    if title is not None:
        w["title"] = title
    w.update(extra)
    return w


def reply(*windows, sig=None):
    return {"sig": sig or SIG, "focus": 0x1000, "windows": list(windows)}


class Template(unittest.TestCase):
    def test_reads_only_and_names_the_manager(self):
        code = rm.build_code(PIN)
        self.assertIn(str(PIN["manager"]), code)
        self.assertIn("read_int16", code)
        self.assertNotIn("@", code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_pin_and_signature_fail_closed(self):
        with self.assertRaises(ReadbackError):
            rm.lookup_pin("0" * 40, GAME)
        with self.assertRaises(ReadbackError):
            rm.menu_levels(reply(sig=[1, 2]), PIN)

    def test_walk_error_and_bad_reply_raise(self):
        with self.assertRaises(ReadbackError):
            rm.menu_levels(dict(reply(), error="bad address"), PIN)
        with self.assertRaises(ReadbackError):
            rm.menu_levels({"ok": True, "pushed": 1}, PIN)


class Levels(unittest.TestCase):
    def test_hud_hidden_and_closing_windows_are_not_levels(self):
        levels = rm.menu_levels(reply(
            window("logwindo", flags=1),
            window("menuwind", cursor=3, length=12, title="Equipment"),
            window("helpwind", flags=1),
            window("mgcmenu", closing=1),
            window("fep", flags=1, focus_ok=1),
            window("shopmain", state=0xE),
        ), PIN)
        self.assertEqual([lv["title"] for lv in levels], ["menuwind", "fep"])
        self.assertEqual(levels[0], {"title": "menuwind", "row": 2, "label": "Equipment", "length": 12})

    def test_hidden_parents_under_a_live_child_are_lower_levels(self):
        lst = {"selected": 2, "top": 0, "total": 9, "base": 1}
        levels = rm.menu_levels(reply(
            window("logwindo", flags=1),
            window("menuwind", state=0xE, cursor=2, length=15, title="Magic List"),
            window("mgcmenu", state=0xE, cursor=1, length=4),
            window("mgcsortw", cursor=1, length=3, addr=0x2000),
            window("magic", cursor=3, length=8, list=lst, addr=0x3000),
            window("shopmain", state=0xE, addr=0x4000),
            window("helpwind", flags=1),
        ) | {"focus": 0x3000}, PIN)
        self.assertEqual([lv["title"] for lv in levels], ["menuwind", "mgcmenu", "magic"])
        self.assertEqual(levels[-1]["row"], 2)

    def test_focused_overlay_is_the_top_level(self):
        levels = rm.menu_levels(reply(
            window("menuwind", state=0xE), window("mgcsortw", addr=0x2000),
        ) | {"focus": 0x2000}, PIN)
        self.assertEqual([lv["title"] for lv in levels], ["menuwind", "mgcsortw"])

    def test_unfocused_ability_sort_overlay_is_not_a_level(self):
        # Observed live 2026-12-28 (kuluu-next-i2wnk): abisortw is shown beside the ability list
        # while the list holds focus.
        levels = rm.menu_levels(reply(
            window("menuwind", state=0xE, cursor=5, length=15, title="Abilities", addr=0x1000),
            window("abimenu", state=0xE, cursor=2, length=7, addr=0x1100),
            window("abisortw", cursor=1, length=1, title="Manual Sort", addr=0x1200),
            window("ability", cursor=1, length=12, addr=0x1300),
        ) | {"focus": 0x1300}, PIN)
        self.assertEqual([lv["title"] for lv in levels], ["menuwind", "abimenu", "ability"])
        focused = rm.menu_levels(reply(
            window("menuwind", state=0xE, addr=0x1000),
            window("abimenu", state=0xE, addr=0x1100),
            window("abisortw", cursor=1, length=1, title="Manual Sort", addr=0x1200),
        ) | {"focus": 0x1200}, PIN)
        self.assertEqual([lv["title"] for lv in focused], ["menuwind", "abimenu", "abisortw"])

    def test_idle_hidden_windows_alone_give_no_levels(self):
        self.assertEqual(rm.menu_levels(reply(window("menuwind", state=0xE)), PIN), [])

    def test_cursor_outside_the_rows_reads_no_row(self):
        level = rm.menu_levels(reply(window("dead", cursor=0, length=0)), PIN)[0]
        self.assertEqual((level["row"], level["length"]), (None, None))

    def test_dynamic_list_row_is_absolute_when_the_cursor_relation_holds(self):
        lst = {"selected": 14, "top": 10, "total": 40, "base": 1}
        level = rm.menu_levels(reply(window("magic", cursor=5, length=8, list=lst)), PIN)[0]
        self.assertEqual(level["row"], 14)

    def test_handler_without_the_relation_keeps_the_window_row(self):
        lst = {"selected": 900, "top": 3, "total": 2, "base": 7}
        level = rm.menu_levels(reply(window("menuwind", cursor=2, list=lst)), PIN)[0]
        self.assertEqual(level["row"], 1)

    def test_item_list_row_adds_the_scroll_top_and_needs_the_page_end_relation(self):
        scrolled = window("inventor", cursor=3, length=10, items={"stop": 28, "top": 18})
        stale = window("inventor", cursor=3, length=10, items={"stop": 2, "top": 18})
        self.assertEqual(rm.level_of(scrolled)["row"], 20)
        self.assertEqual(rm.level_of(stale)["row"], 2)

    def test_link_menu_reads_title_row_and_length_over_the_full_log(self):
        # Observed live 2026-12-08 (kuluu-next-0v2r.5): window charlnk above fulllog, cursor 1 on 9 rows.
        full = window("fulllog", cursor=1, length=1, flags=131074)
        link = window("charlnk", cursor=4, length=9, flags=524290)
        levels = rm.menu_levels(reply(full, link), PIN)
        self.assertEqual([lv["title"] for lv in levels], ["fulllog", "charlnk"])
        self.assertEqual((levels[1]["row"], levels[1]["length"]), (1, 9))

    def test_link_menu_rows_read_in_drawn_order(self):
        # Cursor value 3 is the drawn Target row (index 5); value 6 is Warn Player (index 6).
        for cursor, drawn in ((1, 0), (4, 1), (5, 2), (9, 3), (2, 4), (3, 5), (6, 6), (8, 7), (7, 8)):
            link = window("charlnk", cursor=cursor, length=9, flags=524290)
            self.assertEqual(rm.menu_levels(reply(link), PIN)[0]["row"], drawn)

    def test_empty_lua_table_is_no_window(self):
        self.assertEqual(rm.menu_levels({"sig": SIG, "windows": {}}, PIN), [])


class OverControlPort(unittest.TestCase):
    def test_read_menu_sends_one_lua_action(self):
        port, seen = serve(lambda code: json.dumps(reply(window("menuwind", cursor=1, title="Magic"))))
        out = rm.read_menu(rm.Control(port), PIN)
        self.assertEqual(out["levels"][0]["label"], "Magic")
        self.assertEqual(len(seen), 1)


class PairStateReader(unittest.TestCase):
    def call_with(self, payload):
        seen = []

        def call(cmd, args):
            seen.append(cmd)
            return payload if cmd == "lua" else {"menu": "menuwind"}
        call.seen = seen
        return call

    def test_stack_bottom_to_top_with_rows(self):
        call = self.call_with(reply(window("menuwind", cursor=2, title="Items"), window("inventor", cursor=1, length=30)))
        stack = ps.ref_menu_stack(call, pin=PIN)
        self.assertEqual(stack["depth"], 2)
        self.assertEqual(stack["top"], {"title": "inventor", "row": 0, "label": None, "length": 30})
        self.assertEqual(ps.cursor_of(stack), {"title": "inventor", "row": 0, "label": None})
        self.assertEqual(call.seen, ["lua"])

    def test_signature_mismatch_is_unavailable(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_menu_stack(self.call_with(reply(sig=[0, 0])), pin=PIN)


SYNTH = dict(PIN, editor=dict(PIN["editor"], window=None, bar_divisor=None, focus=(0x10, 1), focus_names={0: "R", 1: "G", 2: "B", 3: "OK", 4: "Cancel"},
                              bars=((0x20, 2), (0x22, 2), (0x24, 4))))


def probe_reply(words, name="conftxtc", sig=None):
    return {"sig": sig or SIG, "windows": [{"name": f"menu    {name}".ljust(16), "addr": 0x2000, "words": words}]}


class EditorProbe(unittest.TestCase):
    def test_probe_template_reads_only(self):
        code = rm.build_probe(PIN)
        self.assertNotIn("@", code)
        self.assertIn("conftxtc", code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_reads_focus_and_levels_from_synthetic_memory(self):
        words = [0] * 16
        words[4] = 0x0002  # focus byte at 0x10 reads 2 (B)
        words[8] = 63 | (12 << 16)  # R at 0x20, G at 0x22
        words[9] = 5  # B as a 32-bit field at 0x24
        self.assertEqual(rm.editor_reading(probe_reply(words), SYNTH), {"focus": "B", "rgb": [63, 12, 5]})

    def test_recorded_pin_reads_cursor_focus_and_handler_bytes(self):
        words = [0] * 64
        words[19] = 4  # cursor 4 is OK
        reply = probe_reply(words, name="textcol3")
        reply["windows"][0]["handler"] = [0] * 15 + [0x00809884]
        self.assertEqual(rm.editor_reading(reply, PIN), {"focus": "OK", "rgb": [0x84 // 4, 0x98 // 4, 0x80 // 4]})
        words[19] = 1
        reply["windows"][0]["handler"][15] = 0x0000FCFC
        self.assertEqual(rm.editor_reading(reply, PIN), {"focus": "R", "rgb": [63, 63, 0]})
        del reply["windows"][0]["handler"]
        with self.assertRaises(ReadbackError):
            rm.editor_reading(reply, PIN)

    def test_unrecorded_layout_fails_closed(self):
        bare = dict(PIN, editor=dict(PIN["editor"], focus=None, bars=None))
        with self.assertRaises(ReadbackError):
            rm.editor_reading(probe_reply([0] * 16), bare)

    def test_no_editor_window_and_bad_signature_and_bad_focus(self):
        with self.assertRaises(ReadbackError):
            rm.editor_reading(probe_reply([0] * 16, name="inventor"), SYNTH)
        with self.assertRaises(ReadbackError):
            rm.editor_reading(probe_reply([0] * 16, sig=[0, 0]), SYNTH)
        words = [0] * 16
        words[4] = 9
        with self.assertRaises(ReadbackError):
            rm.editor_reading(probe_reply(words), SYNTH)

    def test_field_outside_dump_is_refused(self):
        with self.assertRaises(ReadbackError):
            rm._field([0, 0], 0x40, 2)

    def test_pair_state_wraps_failures(self):
        call = lambda cmd, args: probe_reply([0] * 16)  # noqa: E731
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_color_editor(call, pin=dict(PIN, editor=dict(PIN["editor"], focus=None, bars=None)))
        words = [0] * 16
        got = ps.ref_color_editor(lambda cmd, args: probe_reply(words), pin=SYNTH)
        self.assertEqual(got["focus"], "R")


if __name__ == "__main__":
    unittest.main()
