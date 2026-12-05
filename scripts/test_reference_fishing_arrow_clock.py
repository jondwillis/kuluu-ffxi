import json, re, shutil, subprocess, sys, tempfile, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_fishing_arrow_clock as ac
from test_reference_packet_tap import serve

PIN = next(iter(ac.PINS.values()))
COMMIT, GAME = next(iter(ac.PINS))
SIG = [[w0, w1] for _, w0, w1 in PIN["signatures"]]


def s(seq, t, f, ph, win, st, a=0, d=1, gold=0):
    return {"k": "s", "seq": seq, "t": f"{t:.6f}", "f": f, "a": a, "ph": ph, "win": win, "dir": d,
            "st": st, "mx": 1000, "gold": gold, "tk": "2.000"}


def ring():
    """Two arrows: one pressed correct, one left to expire; then the timeout result."""
    return [
        s(1, 10.000, 0, 1, 5000, 1000),
        s(2, 10.500, 15, 2, 60, 1000, a=1, d=1),
        s(3, 10.533, 16, 2, 58, 1000, a=1),
        {"k": "down", "seq": 4, "t": "10.700000", "f": 21, "a": 1, "act": "c", "dik": 75, "win": 48, "dir": 1},
        s(5, 10.733, 22, 2, 0, 800, a=1),
        s(6, 10.766, 23, 0, 0, 800, a=1),
        {"k": "up", "seq": 7, "t": "10.866000", "f": 26, "a": 1, "dik": 75},
        s(8, 12.000, 60, 2, 20, 800, a=2, d=0, gold=1),
        s(9, 12.033, 61, 2, 18, 800, a=2, d=0, gold=1),
        s(10, 12.366, 71, 0, -2, 800, a=2, d=0, gold=1),
        {"k": "pkt", "seq": 11, "t": "40.000000", "dir": "out", "id": 0x110, "hex": "00" * 14 + "03" + "00" * 17},
    ]


class ArrowClock(unittest.TestCase):
    @unittest.skipUnless(shutil.which("lua"), "no lua interpreter")
    def test_generated_lua_parses(self):
        pin = next(iter(ac.PINS.values()))
        codes = [ac.build_install(pin, ac.parse_plan("n,c200"), enter_zero_ms=500, enter_hook_ms=300),
                 ac.build_read(), ac.build_read(packets_only=True)]
        for code in codes:
            with tempfile.NamedTemporaryFile("w", suffix=".lua") as f:
                f.write(code)
                f.flush()
                r = subprocess.run(["lua", "-e", f"assert(loadfile({f.name!r}))"], capture_output=True, text=True)
                self.assertEqual(r.returncode, 0, r.stderr)

    def test_install_code_is_resolved_and_read_only_on_memory(self):
        code = ac.build_install(PIN, ac.parse_plan("n,c200,w500"))
        self.assertNotIn("@", code)
        self.assertIn(str(PIN["phase"]), code)
        self.assertIn("xi.clock", code)
        self.assertIn("inp.inject", code)
        self.assertIn("{'c',0.200}", code)
        for word in ("write_", "ffi.", "os.", "io."):
            self.assertNotIn(word, code)

    def test_enter_options(self):
        off = ac.build_install(PIN, ac.parse_plan("c200"))
        self.assertIn("ez = -1, eh = -1", off)
        on = ac.build_install(PIN, ac.parse_plan("c200"), enter_zero_ms=1000, enter_hook_ms=3000)
        self.assertIn("ez = 1.000, eh = 3.000", on)
        self.assertIn("inp.inject(0x1C, true)", on)
        self.assertNotIn("@", on)
        with self.assertRaises(ac.ArrowClockError):
            ac.build_install(PIN, [("c", 1)], enter_zero_ms=-5)

    def test_guard_and_key_checks(self):
        with self.assertRaises(ac.ArrowClockError):
            ac.guard("xi.memory.write_uint32(1, 2)")
        with self.assertRaises(ac.ArrowClockError):
            ac.build_install(PIN, [("c", 1)], keys=("enter", "numpad4"))
        with self.assertRaises(ac.ArrowClockError):
            ac.build_install(PIN, [("c", 1)], hold_ms=5)

    def test_plan_parsing(self):
        self.assertEqual(ac.parse_plan("n, c150 ,w900"), [("n", 0), ("c", 150), ("w", 900)])
        for bad in ("", "x100", "c", "c1;os.exit()"):
            with self.assertRaises(ac.ArrowClockError):
                ac.parse_plan(bad)

    def test_pin_and_signature_refusals(self):
        with self.assertRaises(ac.ArrowClockError):
            ac.lookup_pin("0" * 40, GAME)
        with self.assertRaises(ac.ArrowClockError):
            ac.lookup_pin(COMMIT, "other")
        with self.assertRaises(ac.ArrowClockError):
            ac.check_signature(PIN, [[1, 2]] * 3)
        ac.check_signature(PIN, SIG)

    def test_summarize_onset_press_resolution_end(self):
        out = ac.summarize(ring())
        a1, a2 = out["arrows"]
        self.assertEqual((a1["onset_t"], a1["window_ticks"], a1["dir"]), (10.5, 60, 1))
        self.assertEqual(a1["end_reason"], "pressed")
        self.assertAlmostEqual(a1["shown_s"], 0.266, places=3)
        p = a1["press"]
        self.assertAlmostEqual(p["delay_s"], 0.2, places=3)
        self.assertAlmostEqual(p["arrival_s"], 0.033, places=3)
        self.assertEqual(p["arrival_frames"], 1)
        self.assertEqual(p["window_left_ticks"], 48)
        self.assertAlmostEqual(p["held_s"], 0.166, places=3)
        self.assertEqual(a1["resolved"]["outcome"], "correct")
        self.assertEqual(a1["resolved"]["stamina_delta"], -200)
        self.assertTrue(p["intended_matches_outcome"])
        self.assertEqual(a2["end_reason"], "expired")
        self.assertTrue(a2["golden"])
        self.assertIsNone(a2["press"])
        self.assertAlmostEqual(a2["shown_s"], 0.366, places=3)
        self.assertEqual(out["packets"][0]["mode"], 3)
        self.assertTrue(ac.fight_over(out["packets"]))

    def test_recorded_listener_line_detects_0x115(self):
        # Recorded by the w32 listener: packet id 277, the s2c fishing hook.
        line = {"k": "pkt", "seq": 4, "f": 430, "t": "7074004.818268",
                "hex": "150d8e02e803040080000500c80064001e00000000000000", "dir": "in", "id": 277}
        pk = ac.summarize([line])["packets"]
        self.assertEqual(277, 0x115)
        self.assertTrue(any(p["dir"] == "in" and p["id"] == 0x115 for p in pk))

    def test_run_fight_ignores_stale_packets_from_earlier_casts(self):
        stale = {"k": "pkt", "seq": 408, "t": "5.0", "dir": "out", "id": 0x110,
                 "hex": "00" * 14 + "04" + "00" * 17}
        hook = {"k": "pkt", "seq": 500, "t": "9.0", "dir": "in", "id": 0x115, "hex": ""}
        state = {"fished": False, "polls": 0}

        def reply(code):
            if "read_uint32(s[1])" in code:
                return {"installed": True, "sig": SIG, "clock": "1.0"}
            if "/fish" in code:
                state["fished"] = True
                return {"sent": True}
            if code == "return string.format('%.6f', xi.clock())":
                return "11.000000"
            if "removed = T ~= nil" in code:
                return {"removed": True}
            since = int(re.search(r"r\.seq > (\d+)", code).group(1))
            state["polls"] += state["fished"]
            recs = [stale] + ([hook] if state["polls"] >= 3 else [])
            return {"installed": True, "clock": "50.0", "frame": 1, "total": max(r["seq"] for r in recs),
                    "records": [r for r in recs if r["seq"] > since]}

        port, seen = serve(reply)
        t = [0.0]

        def now():
            t[0] += 0.5
            return t[0]

        raw = ac.run_fight(ac.Control(port), PIN, ac.parse_plan("c200"), 150, ("numpad6", "numpad4"),
                           attempts=1, sleep=lambda x: None, now=now, after=1.0, fight_wait=3.0)
        self.assertEqual(sum("/fish" in c for c in seen), 1)
        self.assertTrue(any(r.get("id") == 0x115 for r in raw["records"]))

    def test_run_fight_over_control_port(self):
        hook = {"k": "pkt", "seq": 100, "t": "9.0", "dir": "in", "id": 0x115, "hex": ""}
        records = ring()
        fished = []

        def reply(code):
            if "read_uint32(s[1])" in code:
                return {"installed": True, "sig": SIG, "clock": "1.0"}
            if "/fish" in code:
                records.append(hook)
                fished.append(1)
                return {"sent": True}
            if code == "return string.format('%.6f', xi.clock())":
                return "11.000000"
            if "removed = T ~= nil" in code:
                return {"removed": True}
            recs = [r for r in records if r["k"] == "pkt"] if "(false or" in code else records
            since = int(re.search(r"r\.seq > (\d+)", code).group(1))
            total = max(r["seq"] for r in records)
            return {"installed": True, "clock": "50.0", "frame": 1, "total": total,
                    "records": [r for r in recs if r["seq"] > since]}

        port, seen = serve(reply)
        t = [0.0]

        def now():
            t[0] += 0.5
            return t[0]

        raw = ac.run_fight(ac.Control(port), PIN, ac.parse_plan("c200"), 150, ("numpad6", "numpad4"),
                           sleep=lambda x: None, now=now, after=1.0)
        self.assertTrue(any("/fish" in c for c in seen))
        self.assertTrue(any("T.remove()" in c and "removed" in c for c in seen))
        doc = ac.evidence(raw, PIN, COMMIT, GAME, [("c", 200)], 150, ("numpad6", "numpad4"), "test")
        self.assertEqual(doc["counts"]["arrows"], 2)
        self.assertEqual(doc["counts"]["resolved"], 1)
        json.dumps(doc)


if __name__ == "__main__":
    unittest.main()
