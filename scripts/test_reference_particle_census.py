import json, sys, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_particle_census as pc
from reference_readback import ReadbackError
from test_reference_packet_tap import serve

PIN = next(iter(pc.PINS.values()))
COMMIT, GAME = next(iter(pc.PINS))
GOOD_SIG = [[w0, w1] for _, w0, w1 in PIN["signatures"]]


class ParticleCensus(unittest.TestCase):
    def test_template_reads_only(self):
        code = pc.build_code(PIN, "wata")
        self.assertIn('local filter = "wata"', code)
        self.assertIn(str(PIN["resource_root"]), code)
        self.assertNotIn("@", code)
        for word in ("write_", "alloc", "ffi.", "os.", "io.", "load"):
            self.assertNotIn(word, code)

    def test_no_filter_is_nil(self):
        self.assertIn("local filter = nil", pc.build_code(PIN))

    def test_filter_must_be_a_four_character_id(self):
        for bad in ("wat", "wata5", 'a"..', "w ta"):
            with self.assertRaises(ReadbackError):
                pc.build_code(PIN, bad)

    def test_pin_mismatch_refused(self):
        with self.assertRaises(ReadbackError):
            pc.lookup_pin("0" * 40, GAME)
        with self.assertRaises(ReadbackError):
            pc.lookup_pin(COMMIT, "other_build")

    def test_signature_mismatch_refused(self):
        with self.assertRaises(ReadbackError):
            pc.check_signatures(PIN, [[0, 0]] * len(GOOD_SIG))
        with self.assertRaises(ReadbackError):
            pc.check_signatures(PIN, GOOD_SIG[:1])

    def test_census_over_control_port(self):
        row = {"id": "wta4", "directory": "wata", "nodes": 2, "clones": 0, "instances": 2,
               "running": 2, "live_particles": 16, "first_particle_local": [0.5, -1.0, 0.25]}
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 40, "rows": [row]}
        port, seen = serve(lambda code: json.dumps(reply))
        out = pc.census(pc.Control(port), PIN, "wata")
        self.assertEqual(out["type"], "particle_census")
        self.assertEqual(out["generator_nodes"], 40)
        self.assertEqual(out["generators"][0]["live_particles"], 16)
        self.assertEqual(out["generators"][0]["directory"], "wata")
        self.assertEqual(len(seen), 1)

    def test_empty_rows_arrive_as_an_object(self):
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 0, "rows": {}}
        port, _ = serve(lambda code: reply)
        self.assertEqual(pc.census(pc.Control(port), PIN)["generators"], [])

    def test_census_fails_on_wrong_code_bytes(self):
        reply = {"sig": [[0, 0]] * len(GOOD_SIG), "root": 1234, "generators": 0, "rows": []}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(ReadbackError):
            pc.census(pc.Control(port), PIN)

    def test_unallocated_resource_manager_is_an_error(self):
        reply = {"sig": GOOD_SIG, "root": 0, "generators": 0, "rows": []}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(ReadbackError):
            pc.census(pc.Control(port), PIN)


if __name__ == "__main__":
    unittest.main()
