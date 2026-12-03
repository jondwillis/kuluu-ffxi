import struct, sys, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_title_clips as tc
from test_reference_packet_tap import serve

PIN = next(iter(tc.PINS.values()))
COMMIT, GAME = next(iter(tc.PINS))
SIG = [[w0, w1] for _, w0, w1 in PIN["signatures"]]


def stage(op, payload=b""):
    body = payload.ljust(4, b"\0")
    length = 2 + len(body) // 4
    return struct.pack("<I", op | (length << 8)) + b"\0" * 4 + body


def chunk(name, stage_bytes):
    body = bytearray(0x30) + stage_bytes + b"\0" * 4
    body[0x24:0x28] = struct.pack("<I", 0x30)
    body += b"\0" * (-len(body) % 16)
    body[0:4] = name.encode()
    body[4:8] = struct.pack("<I", 7 | ((len(body) // 16) << 7))
    return bytes(body)


def title_dat():
    loop = (
        stage(0x3D, struct.pack("<I", 0)) + stage(0x3B, b"mov1") + stage(0x3B, b"mov2") + stage(0x3E)
        + stage(0xAF, struct.pack("<I", 1)) + stage(0x3B, b"ex1a") + stage(0x3E)
    )
    zone = lambda z: stage(0x7B, struct.pack("<I", z))
    return chunk("loop", loop) + chunk("mov1", zone(102)) + chunk("mov2", zone(103)) + chunk("ex1a", zone(121))


class TitleClips(unittest.TestCase):
    def test_template_reads_only(self):
        code = tc.build_code(PIN)
        self.assertIn("read_uint32", code)
        self.assertIn(str(PIN["title_object"]), code)
        for word in ("write_", "alloc", "ffi.", "events"):
            self.assertNotIn(word, code)

    def test_guard_refuses_writes_and_hooks(self):
        for text in ("xi.memory.write_uint32(1, 2)", "m.alloc(4)", "xi.events.on('frame', f)"):
            with self.assertRaises(tc.ClipError):
                tc.guard(text)

    def test_pin_and_signature_mismatch_refused(self):
        with self.assertRaises(tc.ClipError):
            tc.lookup_pin("0" * 40, GAME)
        with self.assertRaises(tc.ClipError):
            tc.check_signatures(PIN, [[0, 0]] * len(SIG))

    def test_title_table_from_loop_blocks(self):
        table = tc.title_table(title_dat())
        self.assertEqual(table["mov1"], {"group": 0, "zone": 102})
        self.assertEqual(table["mov2"], {"group": 0, "zone": 103})
        self.assertEqual(table["ex1a"], {"group": 1, "zone": 121})

    def test_tracker_counts_cycles_and_durations(self):
        tr = tc.Tracker(tc.title_table(title_dat()))
        polls = [
            (0.0, [("a", "loop"), ("b", "mov2")], 103),
            (5.0, [("a", "loop"), ("b", "mov2")], 103),
            (10.0, [("a", "loop"), ("c", "ex1a")], 121),
            (20.0, [("a", "loop"), ("d", "mov1")], 102),
        ]
        for t, names, zone in polls:
            tr.update({"names": names, "zone": zone, "clock": str(t)}, t)
        self.assertEqual([c["clip"] for c in tr.clips], ["mov2", "ex1a", "mov1"])
        self.assertEqual([c["cycle"] for c in tr.clips], [1, 1, 2])
        self.assertEqual(tr.clips[0]["seconds"], 10.0)
        self.assertTrue(all(c["zone_matches_dat"] for c in tr.clips))
        self.assertEqual(tr.summary()["order"], {"1": ["mov2", "ex1a"], "2": ["mov1"]})

    def test_poll_over_control_port(self):
        reply = {"sig": SIG, "clock": "1.000000", "zone": 106, "names": [["e8f8110", "mov5"]], "tasks": 3}
        port, seen = serve(lambda code: reply)
        res, _, _ = tc.poll_once(tc.Control(port), PIN, tc.build_code(PIN))
        self.assertEqual(res["names"], [("e8f8110", "mov5")])
        self.assertEqual(len(seen), 1)

    def test_poll_fails_on_wrong_code_bytes(self):
        reply = {"sig": [[0, 0]] * len(SIG), "clock": "0", "zone": 0, "names": []}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(tc.ClipError):
            tc.poll_once(tc.Control(port), PIN, tc.build_code(PIN))


if __name__ == "__main__":
    unittest.main()
