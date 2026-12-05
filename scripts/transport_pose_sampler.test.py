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


if __name__ == "__main__":
    unittest.main()
