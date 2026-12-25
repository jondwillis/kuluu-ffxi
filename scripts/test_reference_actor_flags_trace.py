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

    def test_event_task_listener_is_read_only_and_complete(self):
        code = trace.task_install_code(PIN, [0, 17846829])
        self.assertNotIn("write_", code)
        self.assertNotRegex(code, "@[A-Z_]+@")
        with self.assertRaises(rb.ReadbackError):
            trace.task_install_code(PIN, [-1])

    def test_event_task_listener_refuses_another_build(self):
        sig = [word for _, word in PIN["event_tasks"]["signature"]]
        trace.check_task_signature(Ctl(sig), PIN)
        sig[-1] ^= 1
        with self.assertRaisesRegex(rb.ReadbackError, "not the recorded build"):
            trace.check_task_signature(Ctl(sig), PIN)

    def test_task_rows_split_offsets_and_model_holds(self):
        ready = [9, "m", 5, 1, 1, 2, 0, 511, 3, "", 1, 1]
        out = trace.task_rows_of({"clock": ["1.5"], "rows": [
            [7, "t", 5, 0x2669, 0x80, 2], [8, "t", 5], [6, "m", 5],
            [7, "m", 5, 1, 1, 2, 0, 511, 3, "70 71", 1, 1], ready, [9, "m", 6, 1, 0, 2]]})
        self.assertEqual([r["offset"] for r in out["tasks"]], [0x2669, None])
        self.assertEqual([r["hold"] for r in out["models"]], [None, "files 70 71", None, "incomplete spawn"])
        self.assertEqual(out["clock"], [1.5])
        with self.assertRaises(rb.ReadbackError):
            trace.task_rows_of({"rows": [[1, "t", 5, 0]]})

    def test_loaded_kinds_never_hold(self):
        state = dict(zip(trace.MODEL_FIELDS, (1, 1, 3, 1, 0, 0, [], 0, 0)))
        self.assertIsNone(trace.hold_reason(state))
        self.assertEqual(trace.hold_reason({**state, "kind": 2}), "look request not started")


if __name__ == "__main__":
    unittest.main()
