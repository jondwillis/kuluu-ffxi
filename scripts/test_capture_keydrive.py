import json, os, socket, subprocess, sys, tempfile, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import capture_keydrive as ck


class Burst(unittest.TestCase):
    def test_request_uses_an_absolute_dir_and_frame_count(self):
        req = ck.burst_request("rel/out", 30, 10)["capture_burst"]
        self.assertTrue(os.path.isabs(req["dir"]))
        self.assertEqual((req["fps"], req["count"]), (30, 300))

    def test_run_burst_returns_the_client_document(self):
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(1)
        with tempfile.TemporaryDirectory() as out:
            def client():
                c, _ = srv.accept()
                line = json.loads(c.makefile().readline())["capture_burst"]
                doc = {"complete": True, "requested_count": line["count"],
                       "summary": {"written": line["count"], "achieved_fps": 31.0, "max_gap_s": 0.04}}
                Path(line["dir"], "timestamps.json").write_text(json.dumps(doc))

            threading.Thread(target=client, daemon=True).start()
            doc = ck.run_burst("127.0.0.1", srv.getsockname()[1], out, 30, 1, wait=2)
            self.assertEqual(doc["requested_count"], 30)
            self.assertTrue(doc["complete"])

    def test_request_over_the_client_limit_names_it(self):
        self.assertEqual(ck.burst_request("/tmp/b", 30, 120)["capture_burst"]["count"], ck.MAX_BURST)
        with self.assertRaisesRegex(ValueError, str(ck.MAX_BURST)):
            ck.burst_request("/tmp/b", 30, 121)

    def test_run_burst_waits_while_frames_keep_arriving(self):
        now = [0.0]
        with tempfile.TemporaryDirectory() as out:
            def sleep(_):
                now[0] += 1.0
                Path(out, f"f{int(now[0]):06d}.png").touch()
                if now[0] == 10:
                    Path(out, "timestamps.json").write_text('{"complete": true}')

            srv = socket.create_server(("127.0.0.1", 0))
            with srv:
                doc = ck.run_burst("127.0.0.1", srv.getsockname()[1], out, 30, 1, wait=2,
                                   clock=lambda: now[0], sleep=sleep)
            self.assertTrue(doc["complete"])


def png(path, pixel):
    import struct, zlib
    raw = (b"\x00" + bytes([pixel]) * 12) * 4
    def chunk(k, d):
        return struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 4, 4, 8, 2, 0, 0, 0))
                           + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class Verdict(unittest.TestCase):
    def doc(self, fps=30.0, gap=0.04, written=3):
        return {"requested_count": 3, "summary": {"written": written, "achieved_fps": fps, "max_gap_s": gap},
                "frames": [{"file": f"f{i:06d}.png"} for i in range(3)]}

    def test_png_blank_detection(self):
        with tempfile.TemporaryDirectory() as d:
            png(f"{d}/z.png", 0)
            png(f"{d}/n.png", 7)
            Path(f"{d}/bad.png").write_bytes(b"nope")
            self.assertTrue(ck.png_is_blank(f"{d}/z.png"))
            self.assertFalse(ck.png_is_blank(f"{d}/n.png"))
            self.assertTrue(ck.png_is_blank(f"{d}/bad.png"))
            self.assertTrue(ck.png_is_blank(f"{d}/missing.png"))

    def test_pass_and_each_failure(self):
        live = lambda p: False
        self.assertEqual(ck.verdict(self.doc(), ".", is_blank=live), (True, []))
        self.assertIn("fps", ck.verdict(self.doc(fps=29.4), ".", is_blank=live)[1][0])
        self.assertIn("max gap", ck.verdict(self.doc(gap=0.101), ".", is_blank=live)[1][0])
        self.assertIn("written 2", ck.verdict(self.doc(written=2), ".", is_blank=live)[1][0])
        ok, why = ck.verdict(self.doc(), ".", is_blank=lambda p: True)
        self.assertFalse(ok)
        self.assertIn("blank", why[0])

    def test_flat_detection_covers_every_filter_type(self):
        import struct, zlib
        def write(path, rows):
            def chunk(k, d):
                return struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
            Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 3, 2, 8, 2, 0, 0, 0))
                                   + chunk(b"IDAT", zlib.compress(b"".join(rows))) + chunk(b"IEND", b""))
        c, z = bytes([255, 40, 7]), bytes(3)
        half = bytes(v - v // 2 for v in c)
        first = [b"\x00" + c * 3, b"\x01" + c + z * 2, b"\x02" + c * 3, b"\x03" + c + half * 2, b"\x04" + c + z * 2]
        later = [b"\x00" + c * 3, b"\x01" + c + z * 2, b"\x02" + z * 3, b"\x03" + half + z * 2, b"\x04" + z * 3]
        with tempfile.TemporaryDirectory() as d:
            for a in first:
                for b in later:
                    write(f"{d}/flat.png", [a, b])
                    self.assertTrue(ck.png_is_flat(f"{d}/flat.png"), (a[0], b[0]))
            write(f"{d}/one.png", [first[0], b"\x00" + c * 2 + bytes([254, 40, 7])])
            self.assertFalse(ck.png_is_flat(f"{d}/one.png"))
            self.assertFalse(ck.png_is_flat(f"{d}/missing.png"))

    def test_white_burst_fails_with_its_own_reason_and_exit_code(self):
        with tempfile.TemporaryDirectory() as d:
            for f in self.doc()["frames"]:
                png(f"{d}/{f['file']}", 255)
            ok, why = ck.verdict(self.doc(), d)
        self.assertFalse(ok)
        self.assertTrue(why[0].startswith("flat frames"), why)
        self.assertEqual(ck.exit_code(ok, why, 3), 3)
        self.assertEqual(ck.exit_code(False, ["fps 20.0 < 29.5"], 3), 2)
        self.assertEqual(ck.exit_code(False, why, 0), 1)
        self.assertEqual(ck.exit_code(True, [], 3), 0)

    def test_one_flat_frame_of_a_fade_passes(self):
        flat = lambda p: p.endswith("f000001.png")
        self.assertEqual(ck.verdict(self.doc(), ".", is_blank=lambda p: False, is_flat=flat), (True, []))

    def test_samples_three_frames_unless_check_all(self):
        seen = []
        d = self.doc()
        d["frames"] = [{"file": f"f{i}.png"} for i in range(9)]
        d["requested_count"] = d["summary"]["written"] = 9
        ck.verdict(d, ".", is_blank=lambda p: seen.append(p) or False)
        self.assertEqual(len(seen), 3)
        seen.clear()
        ck.verdict(d, ".", check_all=True, is_blank=lambda p: seen.append(p) or False)
        self.assertEqual(len(seen), 9)



class NearBlack(unittest.TestCase):
    def doc(self, d, levels):
        frames = []
        for i, level in enumerate(levels):
            png(f"{d}/f{i:06d}.png", level)
            frames.append({"file": f"f{i:06d}.png", "request_s": 5.0 + i * 0.5})
        return {"requested_count": len(levels), "frames": frames,
                "summary": {"written": len(levels), "achieved_fps": 30.0, "max_gap_s": 0.04}}

    def test_names_count_and_times_without_failing(self):
        with tempfile.TemporaryDirectory() as d:
            doc = self.doc(d, [120, 3, 3, 120, 7, 62])
            note = ck.near_black_note(doc, d)
            self.assertTrue(note.startswith("near-black frames 3 of 6, first 0.500s, last 2.000s"), note)
            # The fixture frames are one colour and 0.5 s apart; a game frame has a HUD.
            self.assertEqual(ck.verdict(doc, d, long_gap_s=1.0, is_flat=lambda p: False), (True, []))

    def test_a_dim_burst_has_no_note(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(ck.near_black_note(self.doc(d, [ck.NEAR_BLACK_LEVEL, 62, 120]), d), "")

    def test_an_unreadable_frame_is_named(self):
        with tempfile.TemporaryDirectory() as d:
            doc = self.doc(d, [120, 120])
            Path(f"{d}/f000001.png").write_bytes(b"nope")
            self.assertEqual(ck.near_black_note(doc, d), "near-black check could not read 1 of 2 frames")


class GapRule(unittest.TestCase):
    def doc(self, gaps):
        t = [0.0]
        for g in gaps:
            t.append(t[-1] + g)
        return {"requested_count": len(t),
                "summary": {"written": len(t), "achieved_fps": 30.0, "max_gap_s": max(gaps)},
                "frames": [{"file": f"f{i:06d}.png", "request_s": x} for i, x in enumerate(t)]}

    def test_clean_burst_with_one_84_ms_gap_passes(self):
        doc = self.doc([1 / 30] * 100 + [0.084] + [1 / 30] * 100)
        self.assertEqual(ck.verdict(doc, ".", is_blank=lambda p: False), (True, []))

    def test_repeated_gaps_fail(self):
        doc = self.doc([0.028, 0.028, 0.028, 0.084] * 25)
        ok, why = ck.verdict(doc, ".", is_blank=lambda p: False)
        self.assertFalse(ok)
        self.assertEqual(why, ["25 of 100 gaps > 50 ms (25.0% > 10%)"])


class OverLimit(unittest.TestCase):
    def test_main_refuses_with_one_line(self):
        run = subprocess.run([sys.executable, ck.__file__, "--port", "1", "--out", "unused", "--burst",
                              "--seconds", "130"], capture_output=True, text=True)
        self.assertEqual(run.returncode, 1)
        self.assertEqual(run.stderr, f"capture_keydrive: 3900 frames is over the client's capture_burst "
                                     f"limit of {ck.MAX_BURST}\n")


class FramesIdenticalTest(unittest.TestCase):
    def test_identical_sample_warns_and_varied_does_not(self):
        import capture_keydrive
        data = {"a": b"x", "b": b"x", "c": b"x"}
        read = lambda path: data[os.path.basename(path)]
        self.assertTrue(capture_keydrive.frames_identical(["a", "b", "c"], "/o", read))
        data["b"] = b"y"
        self.assertFalse(capture_keydrive.frames_identical(["a", "b", "c"], "/o", read))
        self.assertFalse(capture_keydrive.frames_identical(["a", "b"], "/o", read))


if __name__ == "__main__":
    unittest.main()
