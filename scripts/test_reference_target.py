import sys, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_target as rt
from reference_packet_tap import Control
from test_reference_packet_tap import serve


class TargetTest(unittest.TestCase):
    def test_name_is_quoted(self):
        self.assertIn('"Cer\\"aule"', rt.find_code('Cer"aule'))

    def test_index_range(self):
        with self.assertRaises(ValueError):
            rt.set_code(rt.MAX_INDEX)
        with self.assertRaises(ValueError):
            rt.set_code("1; os.exit()")
        self.assertIn("set_target_index(129)", rt.set_code(129))

    def test_id_code(self):
        self.assertIn("== 17727617", rt.find_id_code(17727617))
        for bad in (0, "1; os.exit()"):
            with self.assertRaises(ValueError):
                rt.find_id_code(bad)

    def test_select_by_name(self):
        def reply(code):
            if "set_target_index" in code:
                return {"called": True, "name": "Eddy", "id": 17727617}
            return [{"index": 129, "id": 17727617}]
        port, seen = serve(reply)
        out = rt.select(Control(port), name="Eddy")
        self.assertEqual((out["index"], out["name"]), (129, "Eddy"))
        self.assertIn("set_target_index(129)", seen[1])

    def test_ambiguous_name_refused(self):
        port, _ = serve(lambda code: [{"index": 1}, {"index": 2}])
        with self.assertRaises(LookupError):
            rt.select(Control(port), name="Twin")


if __name__ == "__main__":
    unittest.main()
