"""Unit tests for reference_event_trace.py. No client runs."""
import unittest

import reference_event_trace as trace
import reference_readback as rb

PIN = rb.lookup_pin("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")


class EventTraceTest(unittest.TestCase):
    def test_listener_is_read_only_and_complete(self):
        fields = [trace.parse_field("kind=record.0xEE:u8"), trace.parse_field("head=task.0x20:hex4")]
        code = trace.install_code(PIN, [0, 17719554], fields)
        self.assertNotIn("write_", code)
        self.assertNotRegex(code, "@[A-Z_]+@")
        self.assertIn("name = 'head', base = 'task', offset = 32, reader = '', hex = 4", code)
        self.assertIn("every = false", code)
        self.assertIn("every = true", trace.install_code(PIN, None))

    def test_bad_requests_are_refused(self):
        for text in ("x", "a=heap.0:u8", "a=actor.0x10000:u8", "a=actor.0:u64", "a=actor.0:hex65", "a'=task.0:u8"):
            with self.assertRaises(rb.ReadbackError, msg=text):
                trace.parse_field(text)
        twice = [trace.parse_field("a=task.0:u8")] * 2
        for ids, fields in (([], ()), ([-1], ()), (None, twice)):
            with self.assertRaises(rb.ReadbackError):
                trace.install_code(PIN, ids, fields)

    def test_samples_are_stamped_and_transitions_follow_the_offset(self):
        def row(pc, **extra):
            actor = {"id": 7, "index": 3, "fields": {"speed": False}, **extra}
            if pc is not None:
                actor.update(pc=pc, thread=0, op=0x1C, code="1c1e00")
            return actor

        reply = {"samples": {str(n): {"t": f"{100 + n}.0", "frame": n, "actors": [row(pc)]}
                             for n, pc in enumerate((5, 5, 8, None), 1)}}
        samples = trace.normalize(reply, 100.0)
        self.assertEqual([s["t_mono"] for s in samples], [1.0, 2.0, 3.0, 4.0])
        self.assertIsNone(samples[0]["actors"][0]["fields"]["speed"])
        self.assertIsNone(samples[3]["actors"][0]["pc"])
        self.assertEqual([(e["event"], e["frame"], e.get("pc")) for e in trace.transitions(samples)],
                         [("start", 1, 5), ("pc", 3, 8), ("end", 4, None)])


if __name__ == "__main__":
    unittest.main()
