"""Offline checks for the transport pose sampler; no game access."""
import io
import json
import runpy
import time
import unittest
from pathlib import Path

S = runpy.run_path(str(Path(__file__).with_name("transport_pose_sampler.py")))


class SamplerTests(unittest.TestCase):
    def test_fill_leaves_no_placeholders(self):
        code = S["fill"](S["POLL"], INDEXES="3,4")
        self.assertNotIn("@", code)
        self.assertIn("3,4", code)

    def test_pick_ships_matches_name(self):
        ents = [{"name": "Airship"}, {"name": "Guard"}, {"name": None}]
        self.assertEqual(S["pick_ships"](ents, "air|ferry"), [{"name": "Airship"}])

    def test_emit_flushes_json_line(self):
        out = io.StringIO()
        S["emit"](out, {"a": 1})
        self.assertEqual(json.loads(out.getvalue()), {"a": 1})

    def test_loop_rate_at_least_10hz(self):
        stamps = []
        S["run_loop"](50, 0.5, stamps.append)
        self.assertGreaterEqual(len(stamps), 20)
        self.assertTrue(all(b > a for a, b in zip(stamps, stamps[1:])))

    def test_hz_flag_parses(self):
        args = S["parser"]().parse_args(["kuluu", "--socket", "/x", "sample"])
        self.assertGreaterEqual(args.hz, 10)

    def pin(self):
        return next(iter(S["PINS"].values()))

    def test_hook_install_code_is_complete_and_read_only(self):
        import sys
        sys.path.insert(0, str(Path(__file__).parent))
        from reference_readback import guard

        code = guard(S["hook_install_code"](self.pin(), [17797182, 17793088]))
        self.assertNotIn("@", code)
        self.assertIn("17797182, 17793088", code)
        self.assertIn("actor + 212", code)  # 0xD4
        self.assertIn("actor + 228", code)  # 0xE4
        guard(S["hook_signature_code"](self.pin()))

    def test_hook_install_needs_ids(self):
        with self.assertRaises(SystemExit):
            S["hook_install_code"](self.pin(), [])

    def test_hook_signatures_fail_closed(self):
        pin = self.pin()
        good = [[w0, w1] for _, w0, w1 in pin["signatures"]]
        S["check_hook_signatures"](pin, {str(i + 1): w for i, w in enumerate(good)})
        bad = [list(w) for w in good]
        bad[0][1] ^= 1
        with self.assertRaises(SystemExit):
            S["check_hook_signatures"](pin, bad)

    def test_hook_rows_use_monotonic_clock(self):
        raw = {"samples": {"1": {"t": "105.5", "frame": 7, "rows": {"1": {"id": 1, "set_position": [1, 2, 3]}}}}}
        rows = S["hook_rows"](raw, 100.0)
        self.assertEqual(rows[0]["t_mono"], 5.5)
        self.assertEqual(rows[0]["frame"], 7)
        self.assertEqual(rows[0]["rows"][0]["set_position"], [1, 2, 3])

    def test_hook_parser(self):
        args = S["parser"]().parse_args(["reference", "--port", "1", "hook", "install", "--ids", "17797182"])
        self.assertEqual((args.op, args.hook_op, args.ids), ("hook", "install", "17797182"))
        self.assertEqual(S["main"](["reference", "--port", "1", "hook"]), 2)

    def test_discover_all_template(self):
        code = S["fill"](S["DISCOVER"], ALL="true")
        self.assertNotIn("@", code)
        self.assertIn("(true or", code)


if __name__ == "__main__":
    unittest.main()
