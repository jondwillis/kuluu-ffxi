import contextlib, io, json, struct, sys, tempfile, unittest, zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import sun_glare_box as sgb


def write_png(path, width, height):
    """A blank RGB PNG header-correct enough for png_size."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(3 * width) for _ in range(height))
    Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                           + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def reading(width, height, size, matches=True, centre=(500.0, 300.0)):
    cx, cy = centre
    return {"sun": {"x": cx, "y": cy, "in_front": True, "target_size_px": list(size)},
            "box": {"left": cx - width / 2, "top": cy - height / 2, "right": cx + width / 2,
                    "bottom": cy + height / 2, "width": width, "height": height, "matches_sun": matches}}


def kuluu_reply(size, px=(500.0, 300.0), half=None):
    half = half or (40.0 * size[1] / 720, 22.5 * size[1] / 720)
    return {"query": "sun_screen", "status": "ok", "target_size_px": list(size), "screen_px": list(px),
            "in_front": True, "on_screen": True,
            "box_px": [px[0] - half[0], px[1] - half[1], px[0] + half[0], px[1] + half[1]]}


def frame_set(root, name, size, ref=None, kuluu=None, frames=2):
    d = Path(root) / name
    d.mkdir()
    for i in range(frames):
        write_png(d / f"c{i}_ref.png", *size)
        write_png(d / f"c{i}_kuluu.png", *size)
    data = {"label": name}
    if ref is not None:
        data["ref"] = {"samples": ref}
    if kuluu is not None:
        data["kuluu"] = {"samples": kuluu}
    if ref is not None or kuluu is not None:
        (d / sgb.READING).write_text(json.dumps(data))
    return d


class Extent(unittest.TestCase):
    def test_median_of_matching_readings_and_stability(self):
        out = sgb.extent([reading(80, 45, (1280, 720)), reading(80, 45, (1280, 720)),
                          reading(32, 20, (1280, 720), matches=False)])
        self.assertEqual((out["width"], out["height"], out["on_sun"], out["readings"]), (80, 45, 2, 3))
        self.assertTrue(out["stable"])

    def test_one_pixel_truncation_stays_within_five_percent(self):
        out = sgb.extent([reading(80, 45, (1280, 720)), reading(80, 44, (1280, 720)), reading(80, 45, (1280, 720))])
        self.assertAlmostEqual(out["spread"], 1 / 45, places=3)
        self.assertTrue(out["stable"])

    def test_wide_spread_or_single_reading_is_not_stable(self):
        self.assertFalse(sgb.extent([reading(80, 45, (1280, 720)), reading(70, 45, (1280, 720))])["stable"])
        self.assertFalse(sgb.extent([reading(80, 45, (1280, 720))])["stable"])
        none = sgb.extent([reading(80, 45, (1280, 720), matches=False)])
        self.assertIsNone(none["width"])
        self.assertFalse(none["stable"])


class KuluuReading(unittest.TestCase):
    def test_box_px_becomes_a_matching_box(self):
        out = sgb.kuluu_box_of(kuluu_reply((1024, 768)))
        self.assertAlmostEqual(out["box"]["width"], 85.333, places=2)
        self.assertEqual(out["box"]["height"], 48.0)
        self.assertTrue(out["box"]["matches_sun"])

    def test_sun_behind_the_eye_has_no_box(self):
        out = sgb.kuluu_box_of({"status": "ok", "target_size_px": [1280, 720], "screen_px": None,
                                "box_px": None, "in_front": False})
        self.assertIsNone(out["box"])

    def test_client_without_box_field_is_refused(self):
        reply = kuluu_reply((1280, 720))
        del reply["box_px"]
        with self.assertRaises(sgb.BoxError):
            sgb.kuluu_box_of(reply)
        with self.assertRaises(sgb.BoxError):
            sgb.kuluu_box_of({"status": "resources_unavailable"})


class Report(unittest.TestCase):
    def test_reference_rule_and_kuluu_height_rule_ratios(self):
        with tempfile.TemporaryDirectory() as root:
            ref_a = [reading(80, 45, (1280, 720)) for _ in range(3)]
            ref_b = [reading(64, 48, (1024, 768)) for _ in range(3)]
            nat_a = [sgb.kuluu_box_of(kuluu_reply((1280, 720))) for _ in range(3)]
            nat_b = [sgb.kuluu_box_of(kuluu_reply((1024, 768))) for _ in range(3)]
            a = frame_set(root, "w1280", (1280, 720), ref_a, nat_a)
            b = frame_set(root, "w1024", (1024, 768), ref_b, nat_b)
            rep = sgb.report([a, b])
            self.assertTrue(rep["ok"])
            sides = rep["ratios"][0]["sides"]
            self.assertEqual(sides["ref"]["ratio"], [0.8, 1.0667])
            self.assertEqual(sides["ref"]["both_axes_rule"], [0.8, 1.0667])
            self.assertEqual(sides["kuluu"]["ratio"], [1.0667, 1.0667])
            self.assertEqual(rep["sets"][1]["sides"]["ref"]["window"], [1024, 768])
            text = sgb.format_report(rep)
            self.assertIn("box 64 x 48 px", text)
            self.assertIn("ref    0.800 1.067", text)

    def test_frame_sets_without_readback_report_sizes_and_fail(self):
        with tempfile.TemporaryDirectory() as root:
            a = frame_set(root, "b1280", (1280, 720))
            b = frame_set(root, "b1024", (1024, 768))
            rep = sgb.report([a, b])
            self.assertFalse(rep["ok"])
            self.assertTrue(rep["sets"][0]["sides"]["ref"]["missing"])
            self.assertEqual(rep["sets"][1]["sides"]["kuluu"]["frame_size"], [1024, 768])
            self.assertEqual(rep["ratios"][0]["sides"]["ref"]["both_axes_rule"], [0.8, 1.0667])
            self.assertIn("no box readback", sgb.format_report(rep))
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(sgb.main(["report", str(a), str(b)]), 3)

    def test_png_size_reads_the_header(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "f.png"
            write_png(path, 7, 5)
            self.assertEqual(sgb.png_size(path), (7, 5))
            (Path(root) / "g.png").write_bytes(b"not a png at all, long enough")
            with self.assertRaises(sgb.BoxError):
                sgb.png_size(Path(root) / "g.png")

    def test_read_needs_a_side(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaises(sgb.BoxError):
                sgb.read(root)

    def test_read_uses_reference_root_for_stamp(self):
        import types
        seen = []
        rb = types.ModuleType("reference_readback")
        rb.REPO = Path("/repo")
        rb.read_stamp_commit = lambda root: seen.append(Path(root)) or "abc"
        rb.lookup_pin = lambda commit, build: {}
        rb.read_sun_box = lambda *a: []
        rb.Control = lambda port: None
        old = sys.modules.get("reference_readback")
        sys.modules["reference_readback"] = rb
        try:
            with tempfile.TemporaryDirectory() as root:
                sgb.read(root, ref_port=1, reference_root="/custom/ref")
                sgb.read(root, ref_port=1)
        finally:
            if old is None:
                del sys.modules["reference_readback"]
            else:
                sys.modules["reference_readback"] = old
        self.assertEqual(seen, [Path("/custom/ref"), Path("/repo/reference/xi-on-anything")])


if __name__ == "__main__":
    unittest.main()
