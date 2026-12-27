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

    def test_compare_pairs_the_traces_by_offset(self):
        def doc(*steps, actor=7):
            return {"transitions": [{"t_mono": t, "event": "pc", "id": actor, "index": 1, "pc": pc,
                                     "thread": 0, "op": op} for t, pc, op in steps]}

        # Kuluu also lists offset 3, which no reference frame ends on; it falls inside offset 0.
        kuluu = doc((10.0, 0, 0x1C), (10.2, 3, 0x01), (10.5, 8, 0x80), (11.5, 12, 0x00))
        reference = doc((50.0, 0, 0x1C), (50.4, 8, 0x80), (51.6, 12, 0x00), (51.7, 99, 0x00))
        rows, missing = trace.pair_steps(trace.actor_steps(kuluu, 7), trace.actor_steps(reference, 7))
        self.assertEqual([(r["pc"], round(r["diff_s"], 3)) for r in rows], [(0, 0.1), (8, -0.2)])
        self.assertEqual(missing, [99])
        self.assertIn("0x80    1   -0.200", trace.compare(kuluu, reference))
        with self.assertRaises(rb.ReadbackError):
            trace.compare(kuluu, doc((0.0, 0, 1), actor=8))

    def test_kuluu_rows_use_the_reference_field_names(self):
        reply = {"transitions": [{"host_s": 12.5, "event": "pc", "index": 3, "id": 7, "pc": 5,
                                  "thread": 15, "op": 28}]}
        self.assertEqual(trace.normalize_kuluu(reply, 2.0),
                         [{"t_mono": 10.5, "event": "pc", "index": 3, "id": 7, "pc": 5, "thread": 15, "op": 28}])


if __name__ == "__main__":
    unittest.main()
