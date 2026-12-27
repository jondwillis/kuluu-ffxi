"""Fake-transport tests for the reference adapters in pair_state: config conversion and entity fields."""
import contextlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import pair_state as ps  # noqa: E402
import reference_readback as rb  # noqa: E402
import reference_recast as rr  # noqa: E402

PIN = next(iter(rb.PINS.values()))


def tag(text):
    return int.from_bytes(text.ljust(4).encode(), "little")


def config_call(raw, sig=None):
    seen = []

    def call(cmd, args):
        seen.append((cmd, args))
        _, w0, w1 = PIN["signature"]
        return {"sig": sig or [w0, w1], "options": {str(k): v for k, v in raw.items()}}
    call.seen = seen
    return call


class ConfigTest(unittest.TestCase):
    def test_reads_through_readback_template_with_every_option(self):
        call = config_call({})
        ps.ref_config(call, pin=PIN)
        cmd, args = call.seen[0]
        self.assertEqual(cmd, "lua")
        for n in ps.CONFIG_IDS:
            self.assertIn(str(n), args["code"])
        self.assertNotIn("write_", args["code"])

    def test_simple_rows_convert(self):
        out = ps.ref_config(config_call({0x13: 2, 0x3A: 2, 0x3E: 13, 0xBE: 0, 0xC0: 1, 0xC2: 0, 0xC3: 1}), pin=PIN)
        self.assertEqual(out, {"damage_display": 2, "clipping_plane": 13, "shadows": 0, "weapon_effect": 1,
                               "area_display": 1, "party_icon_display": 0, "timer_display": 1})
        self.assertEqual(ps.config_from_raw({0x3A: 0})["shadows"], 1)
        self.assertEqual(ps.config_from_raw({0x3A: 1})["shadows"], 2)

    def test_bits_of_0x99(self):
        self.assertEqual(ps.config_from_raw({0x99: 0}),
                         {"icon_type": 1, "furniture_camera_collision": 1, "target_expressions": 1})
        self.assertEqual(ps.config_from_raw({0x99: (1 << 2) | (1 << 7)}),
                         {"icon_type": 0, "furniture_camera_collision": 1, "target_expressions": 0})

    def test_effect_bits_of_0x92(self):
        out = ps.config_from_raw({0x92: 0b101 | 1 << 17})
        self.assertEqual([out[f"effects_{n}"] for n in (0, 1, 2, 3, 17)], [1, 0, 1, 0, 1])
        self.assertEqual(len([k for k in out if k.startswith("effects_")]), 18)

    def test_kuluu_effect_rows_read_under_the_reference_names(self):
        self.assertEqual(len(ps.KULUU_EFFECT_KEYS), ps.EFFECT_ROWS)
        options = {key: 0 for key in ps.KULUU_EFFECT_KEYS}
        for key in ("effect_all_effects_during_battle", "effect_you_to_monster", "effect_screen_shaking"):
            options[key] = 1
        out = ps.kuluu_config(lambda name: {"status": "ok", "options": options})
        reference = ps.config_from_raw({0x92: 1 | 1 << 2 | 1 << 17})
        for n in range(ps.EFFECT_ROWS):
            self.assertEqual(out[f"effects_{n}"], reference[f"effects_{n}"], n)
        self.assertEqual(out["effect_you_to_monster"], 1)

    def test_chat_filter_hold_then_server_bit_then_off(self):
        raw = {0x32: 1 | 1 << 3, 0x33: 1 << 19, 0x34: 1 << 0 | 1 << 2, 0x35: 2}
        out = ps.config_from_raw(raw)
        self.assertEqual(out["chat_filter_1"], ps.CHAT_HOLD)   # Say: Hold wins over B0
        self.assertEqual(out["chat_filter_2"], ps.CHAT_HOLD)   # Tell: Hold bit 2
        self.assertEqual(out["chat_filter_3"], ps.CHAT_OFF)    # Party: no server bit
        self.assertEqual(out["chat_filter_9"], ps.CHAT_ON)     # Emotes B3
        self.assertEqual(out["chat_filter_10"], ps.CHAT_OFF)   # Shout B1 clear
        self.assertEqual(out["chat_filter_6"], ps.CHAT_ON)     # Assist J C19
        self.assertEqual([out[f"chat_filter_{n}"] for n in (53, 54, 55)], [1, 1, 0])

    def test_kuluu_chat_leaves_out_hidden_lines(self):
        # A held battle-log entry stays in the history as hidden and prints again as a toast.
        reply = {"status": "ok", "lines": [
            {"seq": 28, "mode": 101, "text": "Surveythrn uses Full Circle.", "hidden": True},
            {"seq": 29, "mode": 101, "text": "Surveythrn uses Full Circle.", "hidden": False},
            {"seq": 30, "mode": 9, "text": "Surveythrr : hi"},
        ]}
        out = ps.kuluu_chat(lambda *args, **kwargs: reply)
        self.assertEqual(out, [{"mode": 101, "text": "Surveythrn uses Full Circle."},
                               {"mode": 9, "text": "Surveythrr : hi"}])

    def test_signature_mismatch_fails_closed(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_config(config_call({}, sig=[1, 2]), pin=PIN)


class EntityTest(unittest.TestCase):
    def read(self, extra):
        def call(cmd, args):
            if cmd == "entities":
                return [{"index": 5, "id": 1, "name": "N", "position": {"x": 0, "y": 0, "z": 0}}]
            return [dict(extra, index=5)]
        return ps.ref_entities(call)[0]

    def test_standard_model_uses_hair_word(self):
        e = self.read({"type": 2, "race": 0, "look": [0] * 8, "standard_model": 259})
        self.assertEqual(e["model"], {"race": None, "look": [259]})

    def test_tagged_models_strip_flags(self):
        for actor_type in (6, 7):
            with self.subTest(actor_type=actor_type):
                e = self.read({"type": actor_type, "npc_model": 0x9123})
                self.assertEqual(e["model"], {"race": None, "look": [0x123]})

    def test_pc_slot_words_lose_their_slot_tags(self):
        e = self.read({"type": 0, "race": 1, "look": [0, 8200, 12288, 16384, 20480, 24576, 28734, 32778]})
        self.assertEqual(e["model"], {"race": 1, "look": [0, 8, 0, 0, 0, 0, 62, 10]})
        e = self.read({"type": 0, "race": 1, "look": [4150, 0x3001]})
        self.assertEqual(e["model"]["look"], [54, 0x3001])

    def test_kuluu_entity_height_is_the_drawn_height_in_game_coordinates(self):
        entities = {"status": "ok", "entities": [{"id": 1, "pos": {"x": 1.0, "y": 2.0, "z": 0.0}},
                                                 {"id": 2, "pos": {"x": 3.0, "y": 4.0, "z": 0.0}}]}
        draws = {"status": "ok", "actors": [{"id": 1, "pos": {"x": 1.0, "y": -22.68, "z": -2.0}}]}
        rows = ps.kuluu_entities(lambda name, **kw: {"entities": entities, "model_draws": draws}[name])
        self.assertEqual([r["pos"] for r in rows], [{"x": 1.0, "y": 2.0, "z": 22.68},
                                                    {"x": 3.0, "y": 4.0, "z": None}])
        old = {"status": "unknown"}
        rows = ps.kuluu_entities(lambda name, **kw: {"entities": entities, "model_draws": old}[name])
        self.assertEqual(rows[0]["pos"]["z"], "not_modelled")

    def test_missing_or_uninitialised_model_stays_unknown(self):
        for extra in ({"type": 2}, {"type": 7}, {"type": 6, "npc_model": 0}):
            with self.subTest(extra=extra):
                self.assertEqual(self.read(extra)["model"], {"race": None, "look": [None]})

    def test_equipped_actors_keep_race_and_look(self):
        for actor_type in (0, 1, 8):
            with self.subTest(actor_type=actor_type):
                e = self.read({"type": actor_type, "race": 3, "look": [1, 2], "standard_model": 5})
                self.assertEqual(e["model"], {"race": 3, "look": [1, 2]})

    def test_anim_is_base_idle_and_set_has_ten_tags(self):
        tags = ["idl", "si1", "wlk", "run", "ci1", "idl", "idl", "idl", "wlk", "run"]
        e = self.read({"type": 0, "anim_set": [tag(t) for t in tags]})
        self.assertEqual(e["anim"], "idl")
        self.assertEqual(e["anim_set"], tags)


class EffectDrawsTest(unittest.TestCase):
    def test_kuluu_reader_sorts_elements_and_reports_seq(self):
        reply = {"status": "ok", "screen_copy_draw_seq": 4, "screen_copy_view_seq": 7, "view_seq": 9, "elements": [
            {"class": "screen-copy", "effect_id": "slow", "age_secs": 1.0},
            {"class": "particle", "effect_id": "wata", "age_frames": 3}]}
        out = ps.kuluu_effect_draws(lambda name: reply)
        self.assertEqual(out["screen_copy_draw_seq"], 4)
        self.assertEqual((out["screen_copy_view_seq"], out["view_seq"]), (7, 9))
        self.assertEqual([e["class"] for e in out["elements"]], ["particle", "screen-copy"])

    def test_unavailable_resources_raise(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.kuluu_effect_draws(lambda name: {"status": "resources_unavailable"})

    def test_reference_side_is_unavailable_and_path_selects_section(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_effect_draws(None)
        self.assertEqual(ps.sections_for(["effect_draws.elements[0].class"]), ["effect_draws"])


class SunScreenTest(unittest.TestCase):
    def test_kuluu_reader_flattens_pixel_position(self):
        reply = {"status": "ok", "hour": 16.5, "sun_altitude": 0.2, "sun_above_horizon": True,
                 "sun_direction": [0.1, 0.2, 0.9], "target_size_px": [1280, 720],
                 "screen_px": [700.5, 310.0], "box_px": [660.5, 287.5, 740.5, 332.5],
                 "in_front": True, "on_screen": True}
        out = ps.kuluu_sun_screen(lambda name: reply)
        self.assertEqual((out["x"], out["y"], out["on_screen"]), (700.5, 310.0, True))
        self.assertEqual(out["box_px"], [660.5, 287.5, 740.5, 332.5])

    def test_behind_the_eye_has_no_position(self):
        reply = {"status": "ok", "screen_px": None, "in_front": False, "on_screen": False}
        out = ps.kuluu_sun_screen(lambda name: reply)
        self.assertIsNone(out["x"])

    def test_kuluu_reader_adds_fractional_position(self):
        reply = {"status": "ok", "target_size_px": [2560, 1440], "screen_px": [1280.0, 360.0]}
        out = ps.kuluu_sun_screen(lambda name: reply)
        self.assertEqual((out["u"], out["v"]), (0.5, 0.25))

    def test_unavailable_raises_and_path_selects_section(self):
        with self.assertRaises(ps.SceneUnavailable):
            ps.kuluu_sun_screen(lambda name: {"status": "resources_unavailable"})
        self.assertEqual(ps.sections_for(["sun_screen.x"]), ["sun_screen"])

    def test_reference_reader_goes_through_the_readback_adapter(self):
        import reference_readback as rb
        from test_reference_readback import sun_reply
        pin = next(iter(rb.PINS.values()))
        calls = []

        def call(name, args):
            calls.append((name, args["code"]))
            return sun_reply([0, 0, 1])
        out = ps.ref_sun_screen(call, pin=pin)
        self.assertEqual((out["x"], out["y"], out["u"], out["on_screen"]), (640.0, 360.0, 0.5, True))
        self.assertEqual(calls[0][0], "lua")

    def test_reference_reader_fails_closed(self):
        import reference_readback as rb
        from test_reference_readback import sun_reply
        pin = next(iter(rb.PINS.values()))
        bad = sun_reply([0, 0, 1])
        bad["sig"][0] = 0
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_sun_screen(lambda name, args: bad, pin=pin)
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_sun_screen(lambda name, args: {"sig": []}, pin={"sun": None})


class UnityInfoTest(unittest.TestCase):
    def test_kuluu_reader_keeps_cursor_and_rows(self):
        rows = [{"label": "Current Unity", "value": "None", "current": False},
                {"label": "Inactive", "value": None, "current": True}]
        reply = {"query": "unity_info", "status": "ok", "cursor": 1, "cursor_label": "Inactive", "rows": rows}
        out = ps.kuluu_unity_info(lambda name: reply)
        self.assertEqual(out, {"cursor": 1, "cursor_label": "Inactive", "rows": rows})
        for status in ("no_page", "resources_unavailable"):
            with self.assertRaises(ps.SceneUnavailable):
                ps.kuluu_unity_info(lambda name: {"status": status})
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_unity_info(None)
        self.assertEqual(ps.sections_for(["unity_info.rows[label=Current Unity].value"]), ["unity_info"])


class ClockHoldTest(unittest.TestCase):
    def test_kuluu_reader_keeps_the_hold_fields(self):
        reply = {"status": "ok", "active": True, "origin": "cutscene", "hour": 18, "minute": 30,
                 "override_ticks": 3888000, "query": "clock_hold"}
        out = ps.kuluu_clock_hold(lambda name: reply)
        self.assertEqual(out, {k: reply[k] for k in ("active", "origin", "hour", "minute", "override_ticks")})
        with self.assertRaises(ps.SceneUnavailable):
            ps.kuluu_clock_hold(lambda name: {"status": "resources_unavailable"})
        self.assertEqual(ps.sections_for(["clock_hold.hour"]), ["clock_hold"])

    def test_reference_reader_reads_the_sync_flag_and_scene_clock(self):
        import reference_readback as rb
        pin = next(iter(rb.PINS.values()))
        _, w0, w1 = pin["signature"]

        def call_with(**fields):
            reply = {"sig": [w0, w1], "sync": 0, "scene": 3888000, "logical": 3888000, "override": -1}
            reply.update(fields)
            return lambda name, args: reply
        out = ps.ref_clock_hold(call_with(), pin=pin)
        self.assertEqual(out, {"active": True, "override_ticks": 3888000, "hour": 18, "minute": 0,
                               "env_override_ticks": -1})
        self.assertEqual(ps.ref_clock_hold(call_with(scene=7 * 216000 + 3600 * 30), pin=pin)["minute"], 30)
        free = ps.ref_clock_hold(call_with(sync=1), pin=pin)
        self.assertEqual((free["active"], free["hour"], free["override_ticks"]), (False, None, None))
        self.assertEqual(free["env_override_ticks"], -1)
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_clock_hold(call_with(sig=[0, 0]), pin=pin)
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_clock_hold(call_with(sync=2), pin=pin)
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_clock_hold(call_with(), pin={"signature": pin["signature"]})


class EventReadbackTest(unittest.TestCase):
    def test_paths_select_sections(self):
        self.assertEqual(ps.sections_for(["env.wind.a"]), ["env"])
        self.assertEqual(ps.sections_for(["actors[index=5].flags"]), ["actors"])

    def test_reference_env_goes_through_the_readback_adapter(self):
        import reference_readback as rb
        from test_reference_readback import tag_word, weather_reply, wind_reply
        calls = []
        weather_code = rb.build_weather_code(PIN)

        def call(name, args):
            calls.append((name, args["code"]))
            if args["code"] == weather_code:
                return weather_reply([[tag_word("fogd"), 0, 0, 1.0]])
            return wind_reply(a=7, b=9, flag=1, saved=(1, 2))
        out = ps.ref_env(call, pin=PIN)
        self.assertEqual((out["wind"]["a"], out["wind"]["b"]), (7, 9))
        self.assertTrue(out["wind"]["saved"]["active"])
        self.assertEqual((out["weather"]["tag"], out["weather"]["server"]["tag"]), ("fogd", "bliz"))
        self.assertEqual([c[0] for c in calls], ["lua", "lua"])

    def test_reference_actor_flags_go_through_the_readback_adapter(self):
        from test_reference_readback import flags_reply, slot
        out = ps.ref_actors(lambda name, args: flags_reply([slot(4, 0x200000)]), pin=PIN)
        self.assertEqual((out[0]["index"], out[0]["flags"], out[0]["event_bit"]), (4, 0x200000, True))
        self.assertTrue(out[0]["floor_snap_hold"])

    def test_reference_event_readers_fail_closed(self):
        import reference_readback as rb
        from test_reference_readback import flags_reply, weather_reply, wind_reply
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_env(lambda name, args: wind_reply(sig=[0] * 7), pin=PIN)
        weather_code = rb.build_weather_code(PIN)
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_env(lambda name, args: weather_reply(sig=[0] * 16) if args["code"] == weather_code
                       else wind_reply(), pin=PIN)
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_actors(lambda name, args: flags_reply([], sig=[0] * 4), pin=PIN)

    @staticmethod
    def kuluu_query(entities=(), wind=None, actors=(), weather=None):
        replies = {"entities": {"status": "ok", "entities": list(entities)},
                   "event_state": {"status": "ok",
                                   "wind": wind or {"active": False, "base": 4, "width": 10, "saved": None},
                                   "weather": weather or {"active": False, "weather": None, "fade_seconds": None,
                                                          "server": None, "server_offset": None},
                                   "actors": list(actors)}}
        return lambda name, **kw: replies[name]

    def test_kuluu_reads_the_rest_wind_and_not_modelled_weather(self):
        env = ps.kuluu_env(self.kuluu_query())
        wind, weather = env["wind"], env["weather"]
        self.assertEqual((wind["a"], wind["b"]), (4, 10))
        self.assertEqual(wind["saved"], {"active": False, "a": "not_modelled", "b": "not_modelled"})
        self.assertEqual((weather["tag"], weather["weight"], weather["objects"]), ("not_modelled",) * 3)
        self.assertIsNone(weather["weather"])
        self.assertEqual((weather["server"]["tag"], weather["server"]["pending"]), ("not_exposed",) * 2)

    def test_kuluu_weather_reads_the_event_weather_over_the_server_weather(self):
        server = {"active": False, "weather": None, "fade_seconds": None, "server": 12, "server_offset": 0}
        weather = ps.kuluu_env(self.kuluu_query(weather=server))["weather"]
        self.assertEqual((weather["weather"], weather["server"]["weather"], weather["server"]["offset"]), (12, 12, 0))
        event = dict(server, active=True, weather=2, fade_seconds=30)
        weather = ps.kuluu_env(self.kuluu_query(weather=event))["weather"]
        self.assertEqual((weather["weather"], weather["server"]["weather"]), (2, 12))

    def test_kuluu_weather_reads_the_sky_blend(self):
        objects = [{"tag": "clod", "weather": 2, "remaining": 4050, "duration": 5400, "weight": 0.25},
                   {"tag": "mist", "weather": 3, "remaining": 0, "duration": 0, "weight": 0.75}]
        blend = {"active": True, "weather": 2, "fade_seconds": 90, "server": 3, "server_offset": 0,
                 "tag": "clod", "weight": 0.25, "objects": objects}
        weather = ps.kuluu_env(self.kuluu_query(weather=blend))["weather"]
        self.assertEqual((weather["tag"], weather["weight"]), ("clod", 0.25))
        self.assertEqual(weather["objects"][0]["duration"], 5400)
        self.assertEqual(weather["server"]["pending"], "not_exposed")

    def test_kuluu_wind_reads_the_event_override(self):
        override = {"active": True, "base": 0, "width": 1, "saved": {"base": 4, "width": 10}}
        wind = ps.kuluu_wind(self.kuluu_query(wind=override))
        self.assertEqual((wind["a"], wind["b"]), (0, 1))
        self.assertEqual((wind["a_f"], wind["b_f"]), (0.0, 1.401298464324817e-45))
        self.assertEqual(wind["saved"], {"active": True, "a": 4, "b": 10})

    def test_kuluu_wind_from_an_older_build_reads_not_modelled_at_rest(self):
        wind = ps.kuluu_wind(self.kuluu_query(wind={"active": False, "base": None, "width": None}))
        self.assertEqual((wind["a"], wind["b"]), ("not_modelled", "not_modelled"))
        self.assertIs(wind["saved"]["active"], False)

    def test_kuluu_actor_pos_reads_the_rendered_transform_by_target_index(self):
        draws = {"status": "ok", "actors": [
            {"id": 17735693, "pos": {"x": -152.646, "y": -0.18, "z": 8.821}},
            {"id": 17735692, "pos": {"x": -169.905, "y": 4.98, "z": 23.151}},
            {"id": 14, "pos": None}]}
        rows = ps.kuluu_actor_pos(lambda name, **kw: {"model_draws": draws}[name])
        self.assertEqual([r["index"] for r in rows], [12, 13])
        self.assertEqual(rows[0]["pos"], {"x": -169.905, "north": -23.151, "height": 4.98})
        self.assertIn("actor_pos", ps.sections_for(["actor_pos[index=13].pos.height"]))

    def test_kuluu_actor_pos_keys_a_pc_by_its_act_index_not_its_character_id(self):
        # Character id 18 masks to 18, the target index of an NPC in the same zone.
        draws = {"status": "ok", "actors": [
            {"id": 0x0110_8012, "act_index": 18, "pos": {"x": -35.764, "y": 0.0, "z": 81.999}},
            {"id": 18, "act_index": 0x400, "pos": {"x": -50.76, "y": 0.0, "z": -22.82}}]}
        rows = ps.kuluu_actor_pos(lambda name, **kw: {"model_draws": draws}[name])
        self.assertEqual([r["index"] for r in rows], [18, 0x400])
        self.assertEqual(rows[0]["pos"], {"x": -35.764, "north": -81.999, "height": 0.0})

    def test_kuluu_actor_and_event_actor_rows_keep_a_pc_apart_from_an_npc(self):
        # Character id 18 masks to 18, the target index of an NPC in the same zone.
        pc, npc = {"id": 0x0110_8012, "act_index": 0x400}, {"id": 18, "act_index": 18}
        pc_old = {"id": 0x0110_8012}
        actors = [{"id": pc["id"], "blink_held": True}]
        rows = ps.kuluu_actors(self.kuluu_query(entities=[pc, npc], actors=actors))
        self.assertEqual([(r["index"], r["blink"]) for r in rows], [(18, 1), (0x400, 0)])
        replies = {"event_actors": {"status": "unknown"}, "entities": {"status": "ok", "entities": [pc, npc]}}
        rows = ps.kuluu_event_actors(lambda name, **kw: replies[name])
        self.assertEqual([(r["index"], r["server_id"]) for r in rows], [(18, 18), (0x400, pc["id"])])
        replies["entities"]["entities"] = [pc_old]
        self.assertEqual(ps.kuluu_event_actors(lambda name, **kw: replies[name])[0]["index"], 18)

    def test_kuluu_actors_read_the_modelled_flag_bits(self):
        entities = [{"id": 0x1000000 + 0x1A5}, {"id": 0x20}, {"id": 644}]
        actors = [{"id": 644, "floor_snap_hold": True, "words": {"0x120": 0x200000, "0x128": 0, "0x12c": 0}},
                  {"id": 0x1000000 + 0x1A5, "floor_snap_hold": False,
                   "words": {"0x120": 0, "0x128": 1, "0x12c": 0x30800}}]
        rows = ps.kuluu_actors(self.kuluu_query(entities=entities, actors=actors))
        self.assertEqual([r["index"] for r in rows], [0x20, 0x1A5, 644])
        self.assertEqual(rows[0]["words"], {"0x120": 0, "0x128": 0, "0x12c": 0, "0x148": 0})
        self.assertEqual((rows[0]["blink"], rows[0]["model_variant"]), (1, "not_modelled"))
        self.assertFalse(rows[0]["floor_snap_hold"])
        self.assertEqual(rows[1]["words"]["0x12c"], 0x30800)
        self.assertEqual(rows[1]["words"]["0x128"], 1)
        self.assertEqual(rows[2]["flags"], 0x200000)
        self.assertTrue(rows[2]["event_bit"] and rows[2]["floor_snap_hold"])

    def test_kuluu_actors_without_an_entry_take_the_rest_words(self):
        query = self.kuluu_query(entities=[{"id": 0x20}, {"id": 644}],
                                 actors=[{"id": 644, "words": {"0x120": 0, "0x128": 0, "0x12c": 0}}])
        rest = {"0x120": 0, "0x128": 1, "0x12c": 0, "0x148": 0}
        query("event_state")["rest_words"] = rest
        rows = ps.kuluu_actors(query)
        self.assertEqual(rows[0]["words"], rest)
        self.assertEqual(rows[1]["words"]["0x128"], 0)

    def test_kuluu_actors_read_blink_talk_state_and_model_variant(self):
        actors = [{"id": 465, "blink_held": True, "talking": True, "talk_word": 6, "model_variant": 0,
                   "words": {"0x120": 0, "0x128": 0, "0x12c": 0x80100, "0x148": 6}}]
        row = ps.kuluu_actors(self.kuluu_query(entities=[{"id": 465}], actors=actors))[0]
        self.assertEqual((row["blink"], row["talk"], row["model_variant"], row["event_model_variant"]),
                         (0, 6, 0, 0))

    def test_pair_drive_resolves_the_selector_paths_on_both_sides(self):
        import pair_drive as pd
        ref = {"actors": [{"index": 4, "flags": 0x200000, "event_bit": True}]}
        kul = {"actors": [{"index": 4, "flags": 0x200000, "event_bit": True}]}
        path = "actors[index=4].flags"
        self.assertEqual(pd.lookup(ref, path), 0x200000)
        self.assertEqual(pd.lookup(kul, path), 0x200000)
        env = {"env": ps.kuluu_env(self.kuluu_query())}
        self.assertEqual(pd.lookup(env, "env.wind.a"), 4)
        self.assertEqual(pd.lookup(env, "env.weather.server.pending"), "not_exposed")
        self.assertEqual(pd.lookup({"actors": [{"index": 4, "words": {"0x12c": 8}}]}, "actors[index=4].words.0x12c"), 8)


class EventAeSectionTest(unittest.TestCase):
    def test_path_selects_section(self):
        self.assertEqual(ps.sections_for(["event_actors[index=5].name_colour"]), ["event_actors"])

    def test_reference_goes_through_the_readback_adapter_and_fails_closed(self):
        from test_reference_readback import ae_reply, ae_slot
        out = ps.ref_event_actors(lambda name, args: ae_reply([ae_slot(4, colour=9, link=7)]), pin=PIN)
        self.assertEqual((out[0]["index"], out[0]["name_colour"], out[0]["link_index"]), (4, 9, 7))
        with self.assertRaises(ps.SceneUnavailable):
            ps.ref_event_actors(lambda name, args: ae_reply([], sig=[0] * 3), pin=PIN)

    def test_kuluu_rows_read_the_event_actors_query(self):
        actor = {"id": 0x1000000 + 0x1A5, "index": 0x1A5, "name_colour": 0, "name_colour_default": False,
                 "motion_tag": "kut4", "field_20c": 7, "drawn": True, "link_index": 0x20}
        rows = ps.kuluu_event_actors(lambda name, **kw: {"status": "ok", "actors": [actor]})
        self.assertEqual(rows, [{"index": 0x1A5, "server_id": 0x10001A5, **{f: actor[f] for f in ps.EVENT_AE_FIELDS}}])

    def test_kuluu_rows_without_the_query_read_not_modelled(self):
        replies = {"event_actors": {"status": "unsupported"},
                   "entities": {"status": "ok", "entities": [{"id": 0x1000000 + 0x1A5}, {"id": 0x20}]}}
        rows = ps.kuluu_event_actors(lambda name, **kw: replies[name])
        self.assertEqual([(r["index"], r["server_id"]) for r in rows], [(0x20, 0x20), (0x1A5, 0x10001A5)])
        self.assertTrue(all(r[f] == "not_modelled" for r in rows for f in ps.EVENT_AE_FIELDS))

    def test_pair_drive_resolves_the_paths_on_both_sides(self):
        import pair_drive as pd
        ref = {"event_actors": [{"index": 4, "name_colour": 23, "field_20c": 0, "link_index": None}]}
        kul = {"event_actors": [{"index": 4, "name_colour": "not_modelled", "link_index": "not_modelled"}]}
        self.assertEqual(pd.lookup(ref, "event_actors[index=4].name_colour"), 23)
        self.assertEqual(pd.lookup(kul, "event_actors[index=4].link_index"), "not_modelled")


class Bound:
    """A `Reference.call` stand-in: the default pin reads the port from the object behind the bound method."""

    port = 54377

    def call(self, cmd, args):
        raise AssertionError("no control call is expected before the pin lookup")


class DefaultPinTest(unittest.TestCase):
    """The pins come from the tree of the reference that listens on the control port."""

    def pins(self, commit):
        with tempfile.TemporaryDirectory() as tree:
            if commit:
                stamp = Path(tree) / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
                stamp.parent.mkdir(parents=True)
                stamp.write_text(json.dumps({"commit": commit}))
            running = lambda port, *args: tree if port == Bound.port else None
            with mock.patch.object(rb, "running_reference_root", running):
                yield ps._default_recast_pin, ps._default_pin

    def test_the_recast_pin_follows_the_port(self):
        commit, game = next(iter(rr.PINS))
        with contextlib.contextmanager(self.pins)(commit) as (recast_pin, _):
            self.assertIs(recast_pin(Bound().call), rr.lookup_pin(commit, game))

    def test_recasts_without_a_runtime_stamp_are_unavailable_not_a_traceback(self):
        with contextlib.contextmanager(self.pins)(None):
            with self.assertRaisesRegex(ps.SceneUnavailable, "no runtime stamp"):
                ps.ref_recasts(Bound().call)

    def test_the_readback_pin_follows_the_port(self):
        commit, game = next(iter(rb.PINS))
        with contextlib.contextmanager(self.pins)(commit) as (_, option_pin):
            self.assertIs(option_pin(Bound().call), rb.lookup_pin(commit, game))

    def test_readbacks_without_a_runtime_stamp_name_the_cause(self):
        with contextlib.contextmanager(self.pins)(None):
            for reader in (ps.ref_env, ps.ref_actors, ps.ref_clock_hold):
                with self.assertRaisesRegex(ps.SceneUnavailable, "no runtime stamp"):
                    reader(Bound().call)


if __name__ == "__main__":
    unittest.main()
