"""Unit tests for reference_actor_flags_trace.py. No client runs."""
import unittest

import reference_actor_flags_trace as trace
import reference_readback as rb

PIN = rb.lookup_pin("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")


class Ctl:
    def __init__(self, sig):
        self.sig, self.calls = sig, 0

    def lua(self, code):
        self.calls += 1
        return {"sig": self.sig, "slots": []}


class TraceTest(unittest.TestCase):
    def test_other_build_fails_closed_before_install(self):
        sig = [word for _, word in PIN["actors"]["signature"]]
        sig[0] ^= 1
        with self.assertRaisesRegex(rb.ReadbackError, "not the recorded build"):
            rb.read_actor_flags(Ctl(sig), PIN, [0])

    def test_unrecorded_commit_has_no_layout(self):
        with self.assertRaises(rb.ReadbackError):
            rb.lookup_pin("0" * 40, "30261102_0")

    def test_listener_is_read_only(self):
        self.assertNotIn("write_", trace.install_code(PIN))

    def test_inject_edits_only_the_event_bit_of_named_slots(self):
        code = trace.inject_code(PIN, [3, 4])
        self.assertEqual(code.count("m.write_uint32("), 1)
        self.assertIn("3, 4", code)
        for bad in ([], [-1], [PIN["actors"]["slots"]]):
            with self.assertRaises(rb.ReadbackError):
                trace.inject_code(PIN, bad)

    def test_rows_name_words_and_departures(self):
        offsets = PIN["actors"]["words"]
        rows = trace.rows_of({"rows": [[1, 8] + list(range(len(offsets))), [2, 8]]}, PIN)
        self.assertEqual(rows[0]["words"]["0x120"], 0)
        self.assertIsNone(rows[1]["words"])
        with self.assertRaises(rb.ReadbackError):
            trace.rows_of({"rows": [[1, 8, 0]]}, PIN)


if __name__ == "__main__":
    unittest.main()
