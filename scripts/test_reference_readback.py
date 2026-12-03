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


if __name__ == "__main__":
    unittest.main()
