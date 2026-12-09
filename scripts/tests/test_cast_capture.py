import contextlib
import importlib.util
import io
import json
import struct
import zlib
import os
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).parents[1]
sys.path.insert(0, str(SCRIPTS))
spec = importlib.util.spec_from_file_location("cast_capture", SCRIPTS / "cast_capture.py")
cc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cc)


def pack(fields, size=36):
    """An 0x028 packet with the header word and the given (offset, width, value) bit fields."""
    data = bytearray(size)
    data[0], data[1] = 0x28, 9 << 1
    for offset, width, value in fields:
        for i in range(width):
            pos = offset + i
            data[pos >> 3] |= (value >> i & 1) << (pos & 7)
    return bytes(data)


def png(seed):
    """A 2x1 RGB PNG whose pixels depend on `seed`, so frames differ."""
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    raw = bytes([0, seed % 256, 1, 2, 3, 4, 5])
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 1, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class ClockMapTests(unittest.TestCase):
    def test_mono_minus_wall_takes_tightest_read(self):
        monos = iter([10.0, 10.5, 20.0, 20.01])
        walls = iter([5000.0, 6000.0])
        offset = cc.mono_minus_wall(rounds=2, mono=lambda: next(monos), wall=lambda: next(walls))
        self.assertAlmostEqual(offset, 20.005 - 6000.0)

    def test_burst_frames_move_to_host_clock(self):
        doc = {"started_unix_s": 1000.0, "frames": [
            {"index": 0, "file": "f000000.png", "request_s": 0.0, "written_s": 0.1, "frame": 5},
            {"index": 1, "file": "f000001.png", "request_s": 0.05, "written_s": None},
            {"index": 2, "file": "f000002.png", "request_s": 0.10, "written_s": 0.2}]}
        frames = cc.burst_frames_on_host(doc, offset=-900.0)
        self.assertEqual([f["file"] for f in frames], ["f000000.png", "f000002.png"])
        self.assertAlmostEqual(frames[0]["t_mono"], 100.0)
        self.assertAlmostEqual(frames[1]["t_mono"], 100.1)
        self.assertAlmostEqual(cc.burst_start_delay(doc, -900.0, 99.97), 0.03)

    def test_burst_count_covers_lead_window_margin_and_clamps(self):
        self.assertEqual(cc.burst_count(20, 1.0, 4.0), 120)
        self.assertEqual(cc.burst_count(240, 10.0, 10.0), cc.MAX_BURST)


class CastCommandTests(unittest.TestCase):
    def test_cast_action_shape(self):
        msg = cc.cast_action(323, 17188865, 1793)
        self.assertEqual(msg["cmd"], "action")
        self.assertEqual(msg["target_index"], 1793)
        self.assertEqual(msg["kind"], {"kind": "cast_magic", "spell_id": 323, "pos_x": 0.0, "pos_y": 0.0, "pos_z": 0.0})


class ActionPacketTests(unittest.TestCase):
    def test_fields_with_header(self):
        data = pack([(40, 32, 0x1000e), (82, 4, 8)])
        self.assertEqual(cc.action_fields(data.hex()), {"caster": 0x1000e, "category": 8})

    def test_fields_without_header_are_shifted(self):
        data = pack([(40, 32, 0x1000e), (82, 4, 4)])[4:]
        self.assertEqual(cc.action_fields(data.hex()), {"caster": 0x1000e, "category": 4})

    def test_bad_or_short_hex(self):
        self.assertIsNone(cc.action_fields("zz"))
        self.assertIsNone(cc.action_fields(""))

    def test_first_cast_start_filters_time_category_and_caster(self):
        start = pack([(40, 32, 77), (82, 4, 8)]).hex()
        finish = pack([(40, 32, 77), (82, 4, 4)]).hex()
        other = pack([(40, 32, 99), (82, 4, 8)]).hex()
        records = [{"id": 0x028, "t_mono": 9.0, "hex": start},
                   {"id": 0x028, "t_mono": 10.2, "hex": finish},
                   {"id": 0x028, "t_mono": 10.3, "hex": other},
                   {"id": 0x00D, "t_mono": 10.35, "hex": start},
                   {"id": 0x028, "t_mono": 10.4, "hex": start}]
        self.assertEqual(cc.first_cast_start(records, 10.0)["t_mono"], 10.3)
        self.assertEqual(cc.first_cast_start(records, 10.0, caster=77)["t_mono"], 10.4)
        self.assertIsNone(cc.first_cast_start(records, 11.0))


class ChatTests(unittest.TestCase):
    def test_first_match(self):
        lines = [{"text": "Hello"}, {"text": None}, {"text": "Surveythrn starts casting Raiton: Ichi."}]
        self.assertEqual(cc.first_match(lines, "casting")["text"], lines[2]["text"])
        self.assertIsNone(cc.first_match(lines, "readies"))


class PairTableTests(unittest.TestCase):
    def test_grid_pairs_each_side_on_its_own_anchor(self):
        ref = [{"file": f"r{i}.jpg", "t_mono": 100.0 + i / 20} for i in range(200)]
        kul = [{"file": f"k{i}.png", "t_mono": 200.02 + i / 20} for i in range(200)]
        rows = cc.pair_table(ref, kul, 101.0, 202.0, -0.5, 1.0, 0.1, 0.03)
        self.assertEqual(len(rows), 16)
        self.assertEqual(rows[0]["offset_s"], -0.5)
        self.assertEqual(rows[5]["ref"]["file"], "r20.jpg")
        self.assertEqual(rows[5]["kuluu"]["file"], "k40.png")
        self.assertAlmostEqual(rows[5]["kuluu"]["delta_s"], 0.02)
        self.assertTrue(all(r["ok"] for r in rows))

    def test_gap_marks_row_not_ok(self):
        ref = [{"file": "r0.jpg", "t_mono": 10.0}, {"file": "r1.jpg", "t_mono": 11.0}]
        kul = [{"file": f"k{i}.png", "t_mono": 20.0 + i / 10} for i in range(20)]
        rows = cc.pair_table(ref, kul, 10.0, 20.0, 0.0, 1.0, 0.5, 0.05)
        self.assertEqual([r["ok"] for r in rows], [True, False, True])

    def test_empty_side(self):
        rows = cc.pair_table([], [{"file": "k", "t_mono": 1.0}], 0.0, 1.0, 0.0, 0.0, 0.1, 0.05)
        self.assertIsNone(rows[0]["ref"])
        self.assertFalse(rows[0]["ok"])


class VerdictTests(unittest.TestCase):
    def test_reasons(self):
        fresh = {"stale": False}
        self.assertEqual(cc.side_verdict({"frames_after": 40, "after_fps": 19.5}, fresh, 10), [])
        self.assertIn("9.0 fps", cc.side_verdict({"frames_after": 30, "after_fps": 9.0}, fresh, 10)[0])
        self.assertTrue(cc.side_verdict({"frames_after": 1, "after_fps": 0}, fresh, 10))
        self.assertIn("stale", cc.side_verdict({"frames_after": 40, "after_fps": 20}, {"stale": True}, 10)[0])


class LiveHelperTests(unittest.TestCase):
    def test_wait_file_stops_when_process_dies(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertFalse(cc.wait_file(os.path.join(d, "f000000.png"), 5.0, alive=lambda: False))
            open(os.path.join(d, "x"), "w").close()
            self.assertTrue(cc.wait_file(os.path.join(d, "x"), 1.0))

    def test_cli_requires_targets(self):
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            cc.main(["--out", "/tmp/x"])


class ReportTests(unittest.TestCase):
    def test_build_report_pairs_both_sides_and_flags_usable(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d)
            (out / "ref").mkdir()
            (out / "kuluu").mkdir()
            ref_frames = []
            for i in range(120):
                name = f"f{i:06d}.jpg"
                (out / "ref" / name).write_bytes(bytes([i]) * 8)
                ref_frames.append({"file": name, "t_mono": 100.0 + i / 20})
            (out / "capture.json").write_text(json.dumps({"captures": {"ref": {"frames": ref_frames}}}))
            burst = {"started_unix_s": 5000.0, "requested_count": 120, "complete": True,
                     "summary": {"written": 120, "achieved_fps": 20.0, "max_gap_s": 0.05}, "frames": []}
            for i in range(120):
                name = f"f{i:06d}.png"
                (out / "kuluu" / name).write_bytes(png(i))
                burst["frames"].append({"index": i, "file": name, "request_s": i / 20, "written_s": i / 20 + 0.01})
            report = {"sends": [{"side": "ref", "send_mono": 101.0}, {"side": "kuluu", "send_mono": 101.01}],
                      "mono_minus_wall_s": 100.0 - 5000.0, "burst_request_mono": 99.98,
                      "chat_watch": {"ref": None, "kuluu": {"text": "x starts casting y.", "t_mono": 101.3}}}
            args = cc.argparse.Namespace(out=d, window=4.0, min_fps=10.0, fps=20.0, kuluu_fps=None, tol=None,
                                         step=0.1, ref_caster=None)
            rep = cc.build_report(args, report, burst, None)
            self.assertTrue(rep["usable"], rep["sides"])
            self.assertAlmostEqual(rep["kuluu_burst"]["start_delay_s"], 0.02)
            self.assertEqual(len(rep["pairs"]), 46)
            self.assertTrue(all(r["ok"] for r in rep["pairs"]))
            self.assertEqual(rep["cast_start"], {"kuluu": {"source": "chat", "t_mono": 101.3, "text": "x starts casting y."}})
            self.assertNotIn("pairs_cast_start", rep)
            self.assertTrue((out / "cast_capture.json").exists())

    def test_missing_burst_is_not_usable(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "capture.json").write_text(json.dumps({"captures": {}}))
            report = {"sends": [{"side": "ref", "send_mono": 1.0}, {"side": "kuluu", "send_mono": 1.0}],
                      "mono_minus_wall_s": 0.0, "burst_request_mono": 0.0}
            args = cc.argparse.Namespace(out=d, window=1.0, min_fps=10.0, fps=20.0, kuluu_fps=None, tol=None,
                                         step=0.5, ref_caster=None)
            rep = cc.build_report(args, report, None, None)
            self.assertFalse(rep["usable"])
            self.assertIn("no burst timestamps.json", rep["sides"]["kuluu"]["problems"])


if __name__ == "__main__":
    unittest.main()
