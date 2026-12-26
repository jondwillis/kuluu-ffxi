import json, math, sys, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_readback as rb
from test_reference_packet_tap import serve

PIN = next(iter(rb.PINS.values()))
COMMIT, GAME = next(iter(rb.PINS))


class Readback(unittest.TestCase):
    def test_template_reads_only(self):
        code = rb.build_code(PIN, [0x3C, 0x3E])
        self.assertIn("read_int32", code)
        self.assertIn(str(PIN["model_counter"]), code)
        for word in ("write_", "alloc", "ffi.cast"):
            self.assertNotIn(word, code)

    def test_guard_refuses_writes(self):
        for text in ("xi.memory.write_uint32(1, 2)", "m.alloc(4)", "ffi.cast('int*', 0)"):
            with self.assertRaises(rb.ReadbackError):
                rb.guard(text)

    def test_option_range(self):
        with self.assertRaises(rb.ReadbackError):
            rb.build_code(PIN, ["1; os.exit()"])
        with self.assertRaises(rb.ReadbackError):
            rb.build_code(PIN, [-1])

    def test_pin_mismatch_refused(self):
        with self.assertRaises(rb.ReadbackError):
            rb.lookup_pin("0" * 40, GAME)
        with self.assertRaises(rb.ReadbackError):
            rb.lookup_pin(COMMIT, "other_build")

    def test_signature_mismatch_refused(self):
        with self.assertRaises(rb.ReadbackError):
            rb.check_signature(PIN, [1, 2])

    def test_readback_over_control_port(self):
        _, w0, w1 = PIN["signature"]
        reply = {"sig": [w0, w1], "options": {"60": 50, "62": 25}, "counter": 7, "limit": 25}
        port, seen = serve(lambda code: json.dumps(reply))
        out = rb.readback(rb.Control(port), PIN, [0x3C, 0x3E])
        self.assertEqual(out["options"], {"0x3c": 50, "0x3e": 25})
        self.assertEqual(out["models"], {"counter": 7, "limit": 25})
        self.assertEqual(len(seen), 1)

    def test_readback_fails_on_wrong_code_bytes(self):
        reply = {"sig": [0, 0], "options": {}, "counter": 0, "limit": 0}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(rb.ReadbackError):
            rb.readback(rb.Control(port), PIN, [])


def perspective_lh(m11, m22, near=0.1, far=65535.0):
    """A D3D left-handed perspective matrix, row-major, row-vector convention."""
    q = far / (far - near)
    return [m11, 0, 0, 0, 0, m22, 0, 0, 0, 0, q, 1, 0, 0, -near * q, 0]


IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]


def sun_reply(to_sun_view, view=IDENTITY, eye=(0.0, 0.0, 0.0), m11=1.0815, m22=1.8229, size=(1280, 720)):
    """A SUN_TEMPLATE reply whose view rotation is the identity unless given."""
    sun = PIN["sun"]
    n = sum(c * c for c in to_sun_view) ** 0.5
    s = [c / n for c in to_sun_view]
    return {"sig": [w for _, w in sun["signature"]], "travel": [-c for c in s],
            "anchor": [e + 1000.0 * c for e, c in zip(eye, s)], "override": -1, "tilt": 36,
            "eye": list(eye), "view": list(view), "proj": perspective_lh(m11, m22),
            "half": [size[0] / 2, size[1] / 2], "viewport": list(size)}


class RunningTree(unittest.TestCase):
    """The helpers read the tree of the reference on the port, not a fixed default."""

    def fake(self, tree, pid="4242"):
        app = f"{tree}/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI"

        def run(argv):
            if argv[0] == "lsof" and "-t" in argv:
                return pid + "\n"
            if argv[0] == "ps":
                return f"{app} --port 9\n"
            return ""
        return run

    def test_root_comes_from_the_listening_process(self):
        run = self.fake("/opt/trees/reference-november")
        self.assertEqual(rb.running_reference_root(5555, run), "/opt/trees/reference-november")

    def test_root_with_spaces_before_the_app(self):
        run = self.fake("/Users/a b/ref")
        self.assertEqual(rb.running_reference_root(5555, run), "/Users/a b/ref")

    def test_root_from_lsof_when_ps_hides_the_path(self):
        def run(argv):
            if argv[0] == "lsof" and "-t" in argv:
                return "7\n"
            if argv[0] == "lsof":
                return "n/opt/x/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI\n"
            return "FFXI\n"
        self.assertEqual(rb.running_reference_root(5555, run), "/opt/x")

    def test_root_from_reference_processes_without_a_full_port_scan(self):
        calls = []

        def run(argv):
            calls.append(argv)
            if argv[:2] == ["ps", "-axo"]:
                return ("11 /usr/bin/other\n"
                        "4242 /opt/t/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI --game g\n")
            if argv[0] == "lsof" and "-p" in argv:
                return "4242\n"
            raise AssertionError(f"unexpected call {argv}")
        self.assertEqual(rb.running_reference_root(5555, run), "/opt/t")
        self.assertIn("4242", calls[1][calls[1].index("-p") + 1])

    def test_no_listener_falls_back_to_the_default(self):
        self.assertIsNone(rb.running_reference_root(5555, lambda argv: ""))
        got = rb.resolve_reference_root(None, 5555, lambda argv: "", {"XI_REFERENCE_ROOT": "/env/root"})
        self.assertEqual(got, "/env/root")

    def test_explicit_root_wins(self):
        self.assertEqual(rb.resolve_reference_root("/explicit", 5555, self.fake("/running")), "/explicit")

    def test_running_tree_beats_the_default(self):
        self.assertEqual(rb.resolve_reference_root(None, 5555, self.fake("/running"), {}), "/running")

    def test_missing_stamp_error_names_the_tree(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tree:
            with self.assertRaises(rb.ReadbackError) as caught:
                rb.read_stamp_commit(tree)
        self.assertIn(tree, str(caught.exception))
        self.assertIn("--reference-root", str(caught.exception))

    def test_stamp_game_reads_either_metadata_layout(self):
        import json
        import tempfile
        for layout in ("meta", "recomp/meta"):
            with self.subTest(layout=layout), tempfile.TemporaryDirectory() as tree:
                root = Path(tree)
                self.assertEqual(rb.read_stamp_game(tree), "30261102_0")
                stamp = root / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
                stamp.parent.mkdir(parents=True)
                stamp.write_text(json.dumps({"commit": "c" * 40, "build": "2026-12-01"}))
                (root / layout).mkdir(parents=True)
                (root / layout / "builds.json").write_text(
                    json.dumps({"builds": {"2026-12-01": {"version": "30261201_0"}}}))
                self.assertEqual(rb.read_stamp_game(tree), "30261201_0")


class SunScreen(unittest.TestCase):
    def test_template_reads_only_and_names_every_signature_word(self):
        code = rb.build_sun_code(PIN)
        self.assertIn("read_float", code)
        self.assertNotIn("@", code)
        for addr, _ in PIN["sun"]["signature"]:
            self.assertIn(str(addr), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_pin_without_sun_layout_refused(self):
        with self.assertRaises(rb.ReadbackError):
            rb.build_sun_code({k: v for k, v in PIN.items() if k != "sun"})

    def test_straight_ahead_is_the_viewport_centre(self):
        out = rb.sun_screen_of(sun_reply([0, 0, 1]), PIN)
        self.assertEqual((out["x"], out["y"], out["on_screen"]), (640.0, 360.0, True))
        self.assertEqual((out["u"], out["v"]), (0.5, 0.5))
        self.assertEqual(out["target_size_px"], [1280, 720])

    def test_right_and_up_move_x_right_and_y_up(self):
        out = rb.sun_screen_of(sun_reply([0.1, 0.1, 1]), PIN)
        self.assertAlmostEqual(out["x"], (0.1 * 1.0815 + 1) * 640, places=1)
        self.assertAlmostEqual(out["y"], (1 - 0.1 * 1.8229) * 360, places=1)

    def test_behind_the_eye_has_no_position(self):
        out = rb.sun_screen_of(sun_reply([0, 0, -1]), PIN)
        self.assertFalse(out["in_front"])
        self.assertFalse(out["on_screen"])
        self.assertIsNone(out["x"])

    def test_recorded_selbina_probe_projects_above_the_frame(self):
        # docs/sun-direction-observations-20261129.json probe L00: draw-log view-space sun
        # (-0.18, 592.04, -805.91) with z = -forward, projection m11 1.0815 m22 1.8229 at 1280x720.
        out = rb.sun_screen_of(sun_reply([-0.18, 592.04, 805.91]), PIN)
        self.assertAlmostEqual(out["x"], 639.85, places=1)
        self.assertAlmostEqual(out["y"], -122.1, delta=0.5)
        self.assertFalse(out["on_screen"])

    def test_anchor_cross_check_agrees_when_the_view_holds_the_eye(self):
        eye = (46.0, -1.04, -47.5)
        view = IDENTITY[:12] + [-eye[0], -eye[1], -eye[2], 1]
        out = rb.sun_screen_of(sun_reply([0.2, -0.1, 1], view=view, eye=eye), PIN)
        self.assertAlmostEqual(out["anchor_px"][0], out["x"], places=1)
        self.assertAlmostEqual(out["anchor_px"][1], out["y"], places=1)
        self.assertEqual((out["tilt_deg"], out["clock_override_ticks"]), (36, -1))

    def test_ffxi_direction_maps_to_bevy_axes(self):
        out = rb.sun_screen_of(sun_reply([0.6, -0.8, 0]), PIN)
        self.assertEqual(out["sun_direction_ffxi"], [0.6, -0.8, 0.0])
        self.assertEqual(out["sun_direction"], [0.6, 0.8, -0.0])
        self.assertTrue(out["sun_above_horizon"])

    def test_signature_mismatch_error_and_bad_fields_refused(self):
        bad = sun_reply([0, 0, 1])
        bad["sig"][3] ^= 1
        with self.assertRaises(rb.ReadbackError):
            rb.sun_screen_of(bad, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.sun_screen_of(dict(sun_reply([0, 0, 1]), error="scene objects not created"), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.sun_screen_of(dict(sun_reply([0, 0, 1]), view=[0] * 15), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.sun_screen_of(dict(sun_reply([0, 0, 1]), travel=[0, 0, 0]), PIN)

    def test_sun_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["sun"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")

    def test_sun_readback_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(sun_reply([0, 0, 1])))
        out = rb.read_sun_screen(rb.Control(port), PIN)
        self.assertEqual((out["x"], out["y"]), (640.0, 360.0))
        self.assertEqual(len(seen), 1)


def image_word_reader():
    """A reader of little-endian words of the pinned unpacked image, or None when it is absent.

    The image comes from the tree the readers use by default (reference/baseline.json), so a stale
    submodule build cannot fail the pins. REFERENCE_UNPACKED_IMAGE names another image.
    """
    import os
    default = Path(rb.default_reference_root({})) / "generated/FFXiMain.unpacked.dll"
    image = Path(os.environ.get("REFERENCE_UNPACKED_IMAGE") or default)
    if not image.exists():
        return None
    import struct
    data = image.read_bytes()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    count, opt = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    base = struct.unpack_from("<I", data, pe + 24 + 28)[0]
    sections = [struct.unpack_from("<8sIIII", data, pe + 24 + opt + 40 * i)[1:] for i in range(count)]

    def word(va):
        rva = va - base
        for size, addr, _, raw in sections:
            if addr <= rva < addr + size:
                return struct.unpack_from("<I", data, raw + rva - addr)[0]
        raise AssertionError(f"{va:#x} is outside the image")
    return word


def box_reply(to_sun_view, rect, size=(1280, 720), **kw):
    """A sun box reply: the sun reply plus the quad corners of rect (left, top, right, bottom)."""
    left, top, right, bottom = rect
    reply = sun_reply(to_sun_view, size=size, **kw)
    reply["boxsig"] = [w for _, w in PIN["sun"]["box"]["signature"]]
    reply["box"] = [[left, top], [right, top], [left, bottom], [right, bottom]]
    return reply


class SunBox(unittest.TestCase):
    def test_box_template_reads_only_and_names_vertices_and_signature(self):
        code = rb.build_sun_code(PIN, box=True)
        self.assertNotIn("@", code)
        for addr in PIN["sun"]["box"]["vertices"]:
            self.assertIn(str(addr), code)
        for addr, _ in PIN["sun"]["box"]["signature"]:
            self.assertIn(str(addr), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)
        self.assertNotIn("out.box", rb.build_sun_code(PIN))

    def test_centred_sun_box_matches_the_projection(self):
        out = rb.sun_box_of(box_reply([0, 0, 1], (600, 338, 680, 383)), PIN)
        box = out["box"]
        self.assertEqual((box["width"], box["height"]), (80, 45))
        self.assertEqual(box["centre_error_px"], [0.0, 0.5])
        self.assertTrue(box["matches_sun"])

    def test_box_of_another_query_does_not_match(self):
        out = rb.sun_box_of(box_reply([0, 0, 1], (100, 100, 132, 120)), PIN)
        self.assertFalse(out["box"]["matches_sun"])

    def test_clamped_or_torn_box_does_not_match(self):
        clamped = box_reply([0, 0, 1], (-256, 338, 680, 383))
        self.assertTrue(rb.sun_box_of(clamped, PIN)["box"]["clamped"])
        torn = box_reply([0, 0, 1], (600, 338, 680, 383))
        torn["box"][2][0] = 601
        box = rb.sun_box_of(torn, PIN)["box"]
        self.assertFalse(box["consistent"])
        self.assertFalse(box["matches_sun"])

    def test_box_partly_off_screen_keeps_its_full_extent(self):
        # The writer stores the unclipped rectangle, so a sun near the right edge still reads 64 x 48.
        out = rb.sun_box_of(box_reply([0.98, 0, 1], (981, 360, 1045, 408), size=(1024, 768), m11=1.0, m22=1.0), PIN)
        self.assertEqual((out["box"]["width"], out["box"]["height"]), (64, 48))
        self.assertTrue(out["box"]["matches_sun"], out["box"])

    def test_box_signature_mismatch_refused(self):
        bad = box_reply([0, 0, 1], (600, 338, 680, 383))
        bad["boxsig"][0] ^= 1
        with self.assertRaises(rb.ReadbackError):
            rb.sun_box_of(bad, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.sun_box_of(sun_reply([0, 0, 1]), PIN)

    def test_box_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["sun"]["box"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")

    def test_repeat_readings_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(box_reply([0, 0, 1], (600, 338, 680, 383))))
        out = rb.read_sun_box(rb.Control(port), PIN, samples=3, interval=0, sleep=lambda s: None)
        self.assertEqual(len(out), 3)
        self.assertEqual(len(seen), 3)
        self.assertTrue(all(r["box"]["matches_sun"] for r in out))


def wind_reply(a=0x3F800000, b=0x40000000, flag=0, saved=(0, 0), sig=None):
    return {"sig": sig or [w for _, w in PIN["wind"]["signature"]], "a": a, "b": b,
            "a_f": 1.0, "b_f": 2.0, "saved_flag": flag, "saved_a": saved[0], "saved_b": saved[1]}


class WindTest(unittest.TestCase):
    def test_template_reads_only_and_names_every_signature_address(self):
        code = rb.build_wind_code(PIN)
        self.assertNotIn("@", code)
        for addr, _ in PIN["wind"]["signature"]:
            self.assertIn(str(addr), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_pair_and_save_slot(self):
        out = rb.wind_of(wind_reply(flag=1, saved=(5, 6)), PIN)
        self.assertEqual((out["a"], out["b"]), (0x3F800000, 0x40000000))
        self.assertEqual((out["a_f"], out["b_f"]), (1.0, 2.0))
        self.assertEqual(out["saved"], {"active": True, "a": 5, "b": 6})
        self.assertFalse(rb.wind_of(wind_reply(), PIN)["saved"]["active"])

    def test_signature_mismatch_fails_closed(self):
        bad = wind_reply()
        bad["sig"][2] = 0
        with self.assertRaises(rb.ReadbackError):
            rb.wind_of(bad, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.build_wind_code({k: v for k, v in PIN.items() if k != "wind"})

    def test_missing_environment_refused(self):
        reply = wind_reply()
        del reply["a"]
        with self.assertRaises(rb.ReadbackError):
            rb.wind_of(reply, PIN)

    def test_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(wind_reply()))
        self.assertEqual(rb.read_wind(rb.Control(port), PIN)["b"], 0x40000000)
        self.assertEqual(len(seen), 1)

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["wind"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


class ActorPosTest(unittest.TestCase):
    def test_template_reads_three_floats_at_the_position_offset(self):
        code = rb.build_actor_pos_code(PIN, [12, 13])
        self.assertNotIn("@", code)
        self.assertIn("12, 13", code)
        self.assertIn(f"p + {PIN['actors']['position']} + 8", code)

    def test_height_is_the_negated_record_word(self):
        reply = flags_reply([[13, -152.646, -0.18, -8.821], [12, -169.905, -4.98, -23.151]])
        rows = rb.actor_pos_of(reply, PIN)
        self.assertEqual([r["index"] for r in rows], [12, 13])
        self.assertEqual(rows[0]["pos"], {"x": -169.905, "north": -23.151, "height": 4.98})
        self.assertEqual(rows[1]["pos"]["height"], 0.18)

    def test_signature_mismatch_and_bad_shape_fail_closed(self):
        with self.assertRaises(rb.ReadbackError):
            rb.actor_pos_of(flags_reply([], sig=[1, 2, 3, 4]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.actor_pos_of(flags_reply([[1, 0.0, 0.0]]), PIN)


def flags_reply(slots, sig=None):
    return {"sig": sig or [w for _, w in PIN["actors"]["signature"]], "slots": slots}


def slot(index, flags=0, w124=0, w128=0, w12c=0, w148=0, blink=1):
    """One ACTOR_FLAGS_TEMPLATE row: the index, the words at +0x120 to +0x148, then the blink byte."""
    return [index, flags, w124, w128, w12c, w148, blink]


class ActorFlagsTest(unittest.TestCase):
    def test_template_reads_only_and_lists_requested_slots(self):
        code = rb.build_actor_flags_code(PIN, [3, 0x1A])
        self.assertNotIn("@", code)
        self.assertIn("3, 26", code)
        self.assertIn(str(PIN["actors"]["table"]), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_all_slots_by_default(self):
        code = rb.build_actor_flags_code(PIN)
        self.assertIn(str(PIN["actors"]["slots"] - 1), code)

    def test_slot_range_refused(self):
        for bad in ([-1], [PIN["actors"]["slots"]], ["1; os.exit()"], [True]):
            with self.assertRaises(rb.ReadbackError):
                rb.build_actor_flags_code(PIN, bad)

    def test_rows_sorted_with_event_bit(self):
        out = rb.actor_flags_of(flags_reply([slot(9, 0x200010), slot(2, 0x10)]), PIN)
        self.assertEqual([(r["index"], r["flags"], r["event_bit"]) for r in out],
                         [(2, 0x10, False), (9, 0x200010, True)])

    def test_template_reads_every_flag_word(self):
        code = rb.build_actor_flags_code(PIN, [1])
        self.assertIn(", ".join(str(w) for w in PIN["actors"]["words"]), code)

    def test_words_and_floor_snap_hold(self):
        row = rb.actor_flags_of(flags_reply([slot(5, w12c=0x4000000)]), PIN)[0]
        self.assertEqual(row["words"], {"0x120": 0, "0x124": 0, "0x128": 0, "0x12c": 0x4000000, "0x148": 0})
        self.assertFalse(row["floor_snap_hold"])
        for kwargs in ({"flags": 0x200000}, {"flags": 0x100000}, {"w128": 0x4000}):
            row = rb.actor_flags_of(flags_reply([slot(5, **kwargs)]), PIN)[0]
            self.assertTrue(row["floor_snap_hold"], kwargs)
        row = rb.actor_flags_of(flags_reply([slot(5, 0x80000, w128=1)]), PIN)[0]
        self.assertFalse(row["floor_snap_hold"])

    def test_talk_blink_and_model_variant(self):
        row = rb.actor_flags_of(flags_reply([slot(465, w148=0x1234FFFF, blink=0)]), PIN)[0]
        self.assertEqual((row["talk"], row["blink"]), (0xFFFF, 0))
        self.assertIsNone(rb.actor_flags_of(flags_reply([slot(5, blink=-1)]), PIN)[0]["blink"])
        natural = rb.actor_flags_of(flags_reply([slot(58, w124=1 << 13)]), PIN)[0]
        self.assertEqual((natural["model_variant"], natural["event_model_variant"]), (1, None))
        event = rb.actor_flags_of(flags_reply([slot(58, w124=1 << 13, w12c=0x80000)]), PIN)[0]
        self.assertEqual((event["model_variant"], event["event_model_variant"]), (0, 0))

    def test_template_reads_the_blink_byte_through_the_model(self):
        code = rb.build_actor_flags_code(PIN, [1])
        self.assertIn(f"p + {PIN['actors']['model']}", code)
        self.assertIn(f"model + {PIN['actors']['blink']}", code)

    def test_signature_mismatch_and_bad_shape_fail_closed(self):
        with self.assertRaises(rb.ReadbackError):
            rb.actor_flags_of(flags_reply([], sig=[1, 2, 3, 4]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.actor_flags_of(flags_reply([[1, 0x200000]]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.actor_flags_of(flags_reply([[1]]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.actor_flags_of({"sig": []}, PIN)

    def test_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(flags_reply([slot(7, 0x200000)])))
        out = rb.read_actor_flags(rb.Control(port), PIN, [7])
        self.assertTrue(out[0]["event_bit"])
        self.assertEqual(len(seen), 1)

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["actors"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


TAGS = ["fine", "suny", "clod", "mist", "dryw", "heat", "rain", "squl", "dust", "sand",
        "wind", "stom", "snow", "bliz", "thdr", "bolt", "aura", "ligt", "fogd", "dark"]


def tag_word(name):
    return int.from_bytes(name.encode(), "little")


def weather_reply(objects=None, server=(13, 7, 0, 13), env=True, sig=None):
    """A WEATHER_TEMPLATE reply with a synthetic 20-entry tag table."""
    reply = {"sig": sig or [w for _, w in PIN["weather"]["signature"]], "server": list(server),
             "tags": [tag_word(n) for n in TAGS],
             "objects": objects if objects is not None else [[tag_word("bliz"), 0, 25200, 1.0]]}
    if env:
        reply["env"] = 1
    return reply


class WeatherTest(unittest.TestCase):
    def test_template_reads_only_and_names_every_signature_address(self):
        code = rb.build_weather_code(PIN)
        self.assertNotIn("@", code)
        for addr, _ in PIN["weather"]["signature"]:
            self.assertIn(str(addr), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_newest_object_and_server_globals(self):
        out = rb.weather_of(weather_reply(), PIN)
        self.assertEqual((out["tag"], out["weather"], out["weight"]), ("bliz", 13, 1.0))
        self.assertEqual(out["server"], {"weather": 13, "tag": "bliz", "offset": 7, "pending": False,
                                         "pending_weather": 13})

    def test_event_change_shows_as_newest_tag_against_server_weather(self):
        objects = [[tag_word("fogd"), 9000, 36000, 0.75], [tag_word("bliz"), 0, 25200, 0.25]]
        out = rb.weather_of(json.dumps(weather_reply(objects)), PIN)
        self.assertEqual((out["tag"], out["weather"]), ("fogd", 18))
        self.assertEqual(out["server"]["tag"], "bliz")
        self.assertEqual([o["tag"] for o in out["objects"]], ["fogd", "bliz"])
        self.assertEqual(out["objects"][0], {"tag": "fogd", "weather": 18, "remaining": 9000,
                                             "duration": 36000, "weight": 0.75})

    def test_dict_form_lists_empty_list_and_unknown_tag(self):
        reply = weather_reply(objects={})
        reply["tags"] = {str(i + 1): w for i, w in enumerate(reply["tags"])}
        out = rb.weather_of(reply, PIN)
        self.assertEqual((out["tag"], out["weather"], out["weight"], out["objects"]), (None, None, None, []))
        self.assertEqual(out["server"]["tag"], "bliz")
        out = rb.weather_of(weather_reply([[tag_word("zzzz"), 0, 0, 1.0]], server=(99, 0, 1, 2)), PIN)
        self.assertEqual((out["tag"], out["weather"]), ("zzzz", None))
        self.assertIsNone(out["server"]["tag"])
        self.assertTrue(out["server"]["pending"])

    def test_signature_mismatch_and_bad_shape_fail_closed(self):
        bad = weather_reply()
        bad["sig"] = [0] + bad["sig"][1:]
        with self.assertRaises(rb.ReadbackError):
            rb.weather_of(bad, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.weather_of(weather_reply(env=False), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.weather_of(weather_reply(objects=[[1, 2]]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.weather_of(weather_reply(server=(1, 2)), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.weather_of({"sig": []}, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.build_weather_code({k: v for k, v in PIN.items() if k != "weather"})

    def test_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(weather_reply()))
        self.assertEqual(rb.read_weather(rb.Control(port), PIN)["tag"], "bliz")
        self.assertEqual(len(seen), 1)

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["weather"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


def se_reply(flag, sig=None, cap=12, busy=0):
    reply = {"sig": sig or [w for _, w in PIN["se_concurrency"]["signature"]], "flag": flag, "cap": cap}
    if busy is not None:
        reply["busy"] = busy
    return reply


def moon_reply(to_moon_view, scene=648000, view=IDENTITY, eye=(0.0, 0.0, 0.0), m22=2.13528, **kw):
    """A MOON_TEMPLATE reply: the moon toward `to_moon_view` through an identity view unless given."""
    reply = sun_reply([0, 0, 1], view=view, eye=eye, m22=m22)
    n = sum(c * c for c in to_moon_view) ** 0.5
    v = [-c / n for c in to_moon_view]
    anchor = [e - 900.0 * c for e, c in zip(eye, v)]
    reply.update({"moonsig": [w for _, w in PIN["moon"]["signature"]], "scene": scene, "vector": v,
                  "anchor": anchor, "vector_copy": list(v), "anchor_copy": list(anchor), "tilt": 0,
                  "record_flag": 0})
    for key in ("travel",):
        reply.pop(key)
    reply.update(kw)
    return reply


class MoonScreen(unittest.TestCase):
    def test_template_reads_only_and_names_every_signature_word(self):
        code = rb.build_moon_code(PIN)
        self.assertNotIn("@", code)
        for addr, _ in PIN["sun"]["signature"] + PIN["moon"]["signature"]:
            self.assertIn(str(addr), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_pin_without_moon_layout_refused(self):
        with self.assertRaises(rb.ReadbackError):
            rb.build_moon_code({k: v for k, v in PIN.items() if k != "moon"})

    def test_rule_puts_the_moon_overhead_at_midnight_and_west_at_dawn(self):
        self.assertAlmostEqual(rb.elevation_deg(rb.predicted_moon_ffxi(0)), 90.0, places=3)
        dawn = rb.predicted_moon_ffxi(6 * 216000)
        self.assertAlmostEqual(rb.elevation_deg(dawn), 0.0, places=2)
        self.assertAlmostEqual(rb.azimuth_deg(dawn), 180.0, places=2)
        self.assertLess(rb.elevation_deg(rb.predicted_moon_ffxi(12 * 216000)), -89.9)

    def test_rule_is_opposite_the_recorded_sun_vectors(self):
        # docs/sun-direction-observations-20261129.json unit vectors, to_sun in FFXI axes.
        for ticks, to_sun in ((8 * 216000, (0.866025, -0.5, 0.0)), (16 * 216000, (-0.866025, -0.5, 0.0))):
            for got, want in zip(rb.predicted_moon_ffxi(ticks), to_sun):
                self.assertAlmostEqual(got, -want, places=3)
        tilted = rb.predicted_moon_ffxi(8 * 216000, tilt_deg=36)
        for got, want in zip(tilted, (0.866025, -0.404508, -0.293893)):
            self.assertAlmostEqual(got, -want, places=3)

    def test_three_oclock_is_45_degrees(self):
        self.assertAlmostEqual(rb.elevation_deg(rb.predicted_moon_ffxi(3 * 216000)), 45.0, places=2)
        self.assertAlmostEqual(rb.elevation_deg(rb.predicted_moon_ffxi(720000)), 40.0, places=2)

    def test_reading_projects_direction_and_anchor_and_reports_clock(self):
        eye = (46.0, -1.04, -47.5)
        view = IDENTITY[:12] + [-eye[0], -eye[1], -eye[2], 1]
        out = rb.moon_screen_of(moon_reply([0, 0.1, 1], scene=651600, view=view, eye=eye), PIN)
        self.assertEqual((out["hour"], out["minute"], out["effective_ticks"]), (3, 1, 651600))
        self.assertAlmostEqual(out["x"], 640.0, places=1)
        self.assertAlmostEqual(out["y"], 360 - 0.1 * 2.13528 * 360, places=1)
        self.assertAlmostEqual(out["anchor_px"][1], out["y"], places=1)
        self.assertAlmostEqual(out["anchor_distance"], 900.0, places=2)
        self.assertEqual(out["focal_px"], round(2.13528 * 360, 2))
        self.assertTrue(out["copies_match"])
        self.assertFalse(out["update_skipped"])
        self.assertEqual(out["target_size_px"], [1280, 720])

    def test_stored_vector_compared_with_the_rule(self):
        to_moon = rb.predicted_moon_ffxi(648000)
        out = rb.moon_screen_of(moon_reply(to_moon), PIN)
        self.assertLess(out["direction_error_deg"], 0.01)
        self.assertAlmostEqual(out["elevation_deg"], 45.0, places=2)
        self.assertAlmostEqual(out["azimuth_deg"], 180.0, places=2)
        self.assertTrue(out["moon_above_horizon"])
        self.assertEqual(out["moon_direction"][1], -out["moon_direction_ffxi"][1])
        later = rb.moon_screen_of(moon_reply(to_moon, scene=720000), PIN)
        self.assertAlmostEqual(later["direction_error_deg"], 5.0, places=1)

    def test_override_replaces_the_scene_clock(self):
        out = rb.moon_screen_of(moon_reply([0, 0, 1], override=2160000), PIN)
        self.assertEqual((out["effective_ticks"], out["clock_override_ticks"]), (2160000, 2160000))
        self.assertEqual(out["hour"], 3)

    def test_behind_the_eye_and_skipped_update(self):
        out = rb.moon_screen_of(moon_reply([0, 0, -1], record_flag=1, vector_copy=[0, 0, 0]), PIN)
        self.assertFalse(out["in_front"])
        self.assertIsNone(out["screen_px"])
        self.assertTrue(out["update_skipped"])
        self.assertFalse(out["copies_match"])

    def test_bad_replies_fail_closed(self):
        bad = moon_reply([0, 0, 1])
        bad["moonsig"][4] ^= 1
        with self.assertRaises(rb.ReadbackError):
            rb.moon_screen_of(bad, PIN)
        bad = moon_reply([0, 0, 1])
        bad["sig"][0] ^= 1
        with self.assertRaises(rb.ReadbackError):
            rb.moon_screen_of(bad, PIN)
        for change in ({"error": "scene objects not created"}, {"scene": 5184000}, {"scene": None},
                       {"vector": [0, 0, 0]}, {"anchor": [0, 0]}, {"proj": [float("nan")] * 16}):
            with self.assertRaises(rb.ReadbackError, msg=str(change)):
                rb.moon_screen_of(dict(moon_reply([0, 0, 1]), **change), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.moon_screen_of({"sig": []}, PIN)

    def test_moon_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["moon"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")

    def test_repeat_readings_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(moon_reply([0, 0, 1])))
        out = rb.read_moon_screen(rb.Control(port), PIN, samples=2, interval=0, sleep=lambda s: None)
        self.assertEqual([(r["x"], r["y"]) for r in out], [(640.0, 360.0)] * 2)
        self.assertEqual(len(seen), 2)


class MoonTable(unittest.TestCase):
    def test_hour_rows_and_screen_y(self):
        rows = rb.moon_hour_table([3, 10 / 3], 0.3128, {"ref": 768.7, "kul": 657.0})
        self.assertEqual([r["hhmm"] for r in rows], ["03:00", "03:20"])
        self.assertEqual([r["elevation_deg"] for r in rows], [45.0, 40.0])
        self.assertAlmostEqual(rows[0]["y_px"]["kul"], 360 - 657 * math.tan(math.radians(45) - 0.3128), places=0)
        self.assertLess(rows[0]["y_px"]["ref"], 0)
        self.assertGreater(rows[1]["y_px"]["kul"], rows[1]["y_px"]["ref"])

    def test_body_far_off_axis_has_no_y(self):
        rows = rb.moon_hour_table([12], 0.0, {"f": 700.0})
        self.assertFalse(rows[0]["above_horizon"])
        self.assertIsNone(rows[0]["y_px"]["f"])

    def test_focal_arguments(self):
        self.assertEqual(rb.parse_focals(["ref=768.7", "k=657"]), {"ref": 768.7, "k": 657.0})
        self.assertEqual(set(rb.parse_focals([])), {"reference_768.7", "kuluu_657"})
        for bad in (["768.7"], ["=1"], ["a=x"], ["a=-1"], ["a=inf"]):
            with self.assertRaises(ValueError, msg=str(bad)):
                rb.parse_focals(bad)

    def test_cli_table_needs_no_port_and_live_reading_does(self):
        import contextlib, io
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            self.assertEqual(rb.main(["--moon-table", "--hours", "3", "--focal", "k=657"]), 0)
        out = json.loads(buf.getvalue())
        self.assertFalse(out["observed"])
        self.assertEqual(out["rows"][0]["hhmm"], "03:00")
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            rb.main(["--moon"])
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            rb.main(["--moon-table", "--focal", "bad"])


class SeConcurrencyTest(unittest.TestCase):
    def test_template_reads_only(self):
        code = rb.build_se_concurrency_code(PIN)
        self.assertNotIn("@", code)
        for key in ("flag", "cap", "pool", "slot_stride", "slot_busy"):
            self.assertIn(str(PIN["se_concurrency"][key]), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_flag_value_and_raise(self):
        self.assertEqual(rb.se_concurrency_of(se_reply(0), PIN),
                         {"flag": 0, "raised": False, "raised_limit": 20, "cap": 12, "busy_voices": 0})
        self.assertTrue(rb.se_concurrency_of(json.dumps(se_reply(1)), PIN)["raised"])

    def test_cap_and_busy_voices(self):
        self.assertEqual(rb.se_concurrency_of(se_reply(0, cap=16, busy=12), PIN)["cap"], 16)
        self.assertEqual(rb.se_concurrency_of(se_reply(0, busy=12), PIN)["busy_voices"], 12)
        self.assertIsNone(rb.se_concurrency_of(se_reply(0, busy=None), PIN)["busy_voices"])

    def test_samples_report_the_peak(self):
        replies = iter([se_reply(0, busy=3), se_reply(0, busy=12), se_reply(0, busy=None)])
        port, seen = serve(lambda code: json.dumps(next(replies)))
        out = rb.read_se_concurrency(rb.Control(port), PIN, samples=3, interval=0, sleep=lambda _: None)
        self.assertEqual([r["busy_voices"] for r in out["samples"]], [3, 12, None])
        self.assertEqual(out["peak_busy"], 12)
        self.assertEqual(len(seen), 3)

    def test_signature_mismatch_and_bad_shape_fail_closed(self):
        with self.assertRaises(rb.ReadbackError):
            rb.se_concurrency_of(se_reply(1, sig=[1, 2, 3, 4]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.se_concurrency_of({"sig": []}, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.se_concurrency_of({"sig": [w for _, w in PIN["se_concurrency"]["signature"]], "flag": 0}, PIN)

    def test_other_pin_refused(self):
        with self.assertRaises(rb.ReadbackError):
            rb.build_se_concurrency_code({})

    def test_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(se_reply(1)))
        self.assertTrue(rb.read_se_concurrency(rb.Control(port), PIN)["raised"])
        self.assertEqual(len(seen), 1)

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["se_concurrency"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


def ae_slot(index, sid=0x01001000, colour=0x17, tag=0x34756F6D, word=0, drawn=1, link=-2):
    """One EVENT_AE_TEMPLATE row: index, server id, colour, tag, +0x20C word, drawn flag, link index."""
    return [index, sid, colour, tag, word, drawn, link]


def ae_reply(slots, sig=None, error=None):
    reply = {"sig": sig or [w for _, w in PIN["event_ae"]["signature"]], "slots": slots}
    if error:
        reply["error"] = error
    return reply


class EventAeTest(unittest.TestCase):
    def test_template_reads_only_and_lists_requested_slots(self):
        code = rb.build_event_ae_code(PIN, [3, 0x1A])
        self.assertNotIn("@", code)
        self.assertIn("3, 26", code)
        for key in ("table", "name_colour", "motion_tag", "field_20c", "actor", "link", "server_id"):
            self.assertIn(str(PIN["event_ae"][key]), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_all_slots_by_default_and_range_refused(self):
        self.assertIn(str(PIN["event_ae"]["slots"] - 1), rb.build_event_ae_code(PIN))
        for bad in ([-1], [PIN["event_ae"]["slots"]], ["1; os.exit()"], [True]):
            with self.assertRaises(rb.ReadbackError):
                rb.build_event_ae_code(PIN, bad)
        with self.assertRaises(rb.ReadbackError):
            rb.build_event_ae_code({})

    def test_rows_sorted_with_default_colour_and_tag(self):
        out = rb.event_ae_of(ae_reply([ae_slot(9, colour=5, tag=0x3474756B), ae_slot(2)]), PIN)
        self.assertEqual([r["index"] for r in out], [2, 9])
        self.assertEqual((out[0]["name_colour"], out[0]["name_colour_default"], out[0]["motion_tag"]),
                         (23, True, "mou4"))
        self.assertEqual((out[1]["name_colour"], out[1]["name_colour_default"], out[1]["motion_tag"]),
                         (5, False, "kut4"))

    def test_field_20c_and_link(self):
        rows = rb.event_ae_of(json.dumps(ae_reply([ae_slot(4, word=0x80000123, link=7), ae_slot(7),
                                                   ae_slot(8, link=-1, drawn=0)])), PIN)
        by = {r["index"]: r for r in rows}
        self.assertEqual(by[4]["field_20c"], 0x80000123)
        self.assertEqual(by[4]["link_index"], 7)
        self.assertIsNone(by[7]["link_index"])
        self.assertEqual(by[8]["link_index"], -1)
        self.assertFalse(by[8]["drawn"])

    def test_dict_form_lists(self):
        reply = ae_reply({"1": {str(n + 1): v for n, v in enumerate(ae_slot(3))}})
        self.assertEqual(rb.event_ae_of(reply, PIN)[0]["index"], 3)
        self.assertEqual(rb.event_ae_of(ae_reply({}), PIN), [])

    def test_signature_mismatch_error_and_bad_shape_fail_closed(self):
        with self.assertRaises(rb.ReadbackError):
            rb.event_ae_of(ae_reply([], sig=[1, 2, 3]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_ae_of(ae_reply([], error="bad read"), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_ae_of(ae_reply([[1, 2, 3]]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_ae_of({"slots": []}, PIN)

    def test_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(ae_reply([ae_slot(7, colour=3)])))
        out = rb.read_event_ae(rb.Control(port), PIN, [7])
        self.assertEqual(out[0]["name_colour"], 3)
        self.assertEqual(len(seen), 1)

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["event_ae"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


def bits(value):
    import struct
    return struct.unpack("<I", struct.pack("<f", value))[0]


def look_slot(index, listener=(1024, 1, 0x200, 1), flags=0x200, mode=0x100, attach=6, look=None, bend=None):
    """One EVENT_LOOK_TEMPLATE row. `listener` is index, record present, flag word and drawn actor
    present; `look` is the look flags and four floats; `bend` is four floats."""
    other, present, other_flags, other_model = listener
    row = [index, flags, mode, other, attach, present, other_flags, other_model,
           int(look is not None), int(bend is not None)]
    if look is not None:
        row += [look[0]] + [bits(v) for v in look[1:]]
    return row + ([bits(v) for v in bend] if bend is not None else [])


def look_reply(slots, sig=None, error=None):
    reply = {"sig": sig or [w for _, w in PIN["event_look"]["signature"]], "slots": slots}
    if error:
        reply["error"] = error
    return reply


class EventLookTest(unittest.TestCase):
    def test_template_reads_only_and_refuses_bad_slots(self):
        code = rb.build_event_look_code(PIN, [0x3A])
        self.assertNotIn("@", code)
        for key in ("table", "listener", "attach", "model", "look_flags", "look_point", "instance", "bend_point"):
            self.assertIn(str(PIN["event_look"][key]), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)
        for bad in ([-1], [PIN["event_look"]["slots"]], ["1"], [True]):
            with self.assertRaises(rb.ReadbackError):
                rb.build_event_look_code(PIN, bad)
        with self.assertRaises(rb.ReadbackError):
            rb.build_event_look_code({})

    def test_fields_of_a_look_and_of_an_unbuilt_listener(self):
        full = look_slot(58, look=(1, 1.5, -2.0, 3.0, 0.0), bend=(20.0, 0.5, -1.0, 0.25))
        bare = look_slot(7, listener=(9, 1, 0x80, 0), mode=0x200)
        rows = rb.event_look_of(json.dumps(look_reply([full, bare])), PIN)
        self.assertEqual([r["index"] for r in rows], [7, 58])
        self.assertEqual((rows[1]["source"], rows[1]["attach"], rows[1]["look_flags"]), (1, 6, 1))
        self.assertEqual(rows[1]["look_point"], [1.5, -2.0, 3.0, 0.0])
        self.assertEqual((rows[1]["bend_point"], rows[1]["weight"]), ([20.0, 0.5, -1.0], 0.25))
        self.assertTrue(rows[1]["listener"]["built"])
        self.assertEqual(rows[0]["source"], 2)
        self.assertEqual(rows[0]["listener"],
                         {"index": 9, "present": True, "flags": 0x80, "built": False, "model": False})
        self.assertNotIn("look_point", rows[0])
        self.assertNotIn("weight", rows[0])

    def test_signature_mismatch_error_and_bad_shape_fail_closed(self):
        for bad in (look_reply([], sig=[1]), look_reply([], error="bad read"), look_reply([[1, 2, 3]]),
                    look_reply([look_slot(4) + [0]])):
            with self.assertRaises(rb.ReadbackError):
                rb.event_look_of(bad, PIN)


def d8_slot(index, sid=0x010F4104, model_id=2477, rotation=None, has_object=1):
    """One EVENT_D8_TEMPLATE row: index, server id, model id, object and model flags, four source
    words, then four rotation words when the model sub-object is present."""
    row = [index, sid, model_id, has_object, 1 if rotation is not None else 0] + [bits(0.0)] * 4
    return row + ([bits(v) for v in rotation] if rotation is not None else [])


def d8_reply(slots, text=b"", pending=0, sig=None, error=None):
    padded = list(text[:16]) + [0] * (16 - len(text[:16]))
    reply = {"sig": sig or [w for _, w in PIN["event_d8"]["signature"]], "slots": slots,
             "prompt": [pending] + padded}
    if error:
        reply["error"] = error
    return reply


class EventD8Test(unittest.TestCase):
    def test_template_reads_only_and_lists_requested_slots(self):
        code = rb.build_event_d8_code(PIN, [0x104, 7])
        self.assertNotIn("@", code)
        self.assertIn("260, 7", code)
        for key in ("table", "server_id", "model_id", "actor", "model", "rotation", "prompt_pending", "prompt_text"):
            self.assertIn(str(PIN["event_d8"][key]), code)
        for word in ("write_", "alloc", "ffi."):
            self.assertNotIn(word, code)

    def test_all_slots_by_default_and_range_refused(self):
        self.assertIn(str(PIN["event_d8"]["slots"] - 1), rb.build_event_d8_code(PIN))
        for bad in ([-1], [PIN["event_d8"]["slots"]], ["1; os.exit()"], [False]):
            with self.assertRaises(rb.ReadbackError):
                rb.build_event_d8_code(PIN, bad)
        with self.assertRaises(rb.ReadbackError):
            rb.build_event_d8_code({})

    def test_rotation_converts_to_operands(self):
        turn = rb._float_of(PIN["event_d8"]["turn"])
        rot = [1024 * turn / 4096, 1 * turn / 4096, 0.0, 0.0]
        out = rb.event_d8_of(d8_reply([d8_slot(0x104, rotation=rot), d8_slot(3, model_id=5)]), PIN)
        self.assertEqual([r["index"] for r in out["actors"]], [3, 0x104])
        row = out["actors"][1]
        self.assertEqual((row["model_id"], row["server_id"], row["model"]), (2477, 0x010F4104, True))
        self.assertEqual(row["operand"], [1024, 1, 0])
        self.assertAlmostEqual(row["rotation"][0], 1.5707, places=3)
        self.assertEqual(row["rotation_bits"][2], "0x00000000")
        self.assertNotIn("rotation", out["actors"][0])

    def test_prompt_text_and_pending(self):
        out = rb.event_d8_of(json.dumps(d8_reply([], text=b"1024", pending=0)), PIN)
        self.assertEqual(out["prompt"], {"pending": False, "text": "1024"})
        out = rb.event_d8_of(d8_reply([], pending=1), PIN)
        self.assertEqual(out["prompt"], {"pending": True, "text": ""})

    def test_dict_form_lists(self):
        reply = d8_reply({"1": {str(n + 1): v for n, v in enumerate(d8_slot(9, rotation=[0, 0, 0, 0]))}})
        reply["prompt"] = {str(n + 1): v for n, v in enumerate(reply["prompt"])}
        self.assertEqual(rb.event_d8_of(reply, PIN)["actors"][0]["operand"], [0, 0, 0])
        self.assertEqual(rb.event_d8_of(d8_reply({}), PIN)["actors"], [])

    def test_signature_mismatch_error_and_bad_shape_fail_closed(self):
        with self.assertRaises(rb.ReadbackError):
            rb.event_d8_of(d8_reply([], sig=[1, 2, 3]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_d8_of(d8_reply([], error="bad read"), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_d8_of(d8_reply([[1, 2, 3]]), PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_d8_of(d8_reply([d8_slot(4)[:5] + [0] * 4 + [0] * 4]), PIN)
        bad_prompt = d8_reply([])
        bad_prompt["prompt"] = [0]
        with self.assertRaises(rb.ReadbackError):
            rb.event_d8_of(bad_prompt, PIN)
        with self.assertRaises(rb.ReadbackError):
            rb.event_d8_of({"slots": []}, PIN)

    def test_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(d8_reply([d8_slot(0x104, rotation=[0, 0, 0, 0])], text=b"7")))
        out = rb.read_event_d8(rb.Control(port), PIN, [0x104])
        self.assertEqual((out["actors"][0]["model_id"], out["prompt"]["text"]), (2477, "7"))
        self.assertEqual(len(seen), 1)

    def test_signature_words_match_the_pinned_image(self):
        word = image_word_reader()
        if word is None:
            self.skipTest("pinned unpacked image not generated")
        for addr, expected in PIN["event_d8"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")


if __name__ == "__main__":
    unittest.main()
