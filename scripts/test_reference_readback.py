import json, sys, unittest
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
        image = Path(__file__).resolve().parent.parent / "reference/xi-on-anything/generated/FFXiMain.unpacked.dll"
        if not image.exists():
            self.skipTest("pinned unpacked image not generated")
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
        for addr, expected in PIN["sun"]["signature"]:
            self.assertEqual(word(addr), expected, f"{addr:#x}")

    def test_sun_readback_over_control_port(self):
        port, seen = serve(lambda code: json.dumps(sun_reply([0, 0, 1])))
        out = rb.read_sun_screen(rb.Control(port), PIN)
        self.assertEqual((out["x"], out["y"]), (640.0, 360.0))
        self.assertEqual(len(seen), 1)


if __name__ == "__main__":
    unittest.main()
