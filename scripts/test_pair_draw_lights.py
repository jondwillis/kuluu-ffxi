import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import pair_draw_lights as pdl  # noqa: E402

LAMP = "[2 type 1 diffuse 0.500 0.400 0.300 dir 0.0000 0.0000 0.0000]"
LOG = f"""frame 30 screen 1280x720
#0 prim 5 vs 152 rhw 0 fog 0/0 lit 1
  lightpos 3 [0 pos 0.000 0.000 0.000 range 0.000 atten 0.000000 0.000000 0.000000] [2 pos 10.000 -2.000 4.000 range 20.000 atten 0.000000 0.000000 0.250000]
  lights 3 [0 type 3 diffuse 1.000 1.000 1.000 dir 0.0000 1.0000 0.0000] [1 type 3 diffuse 0.000 0.000 0.000 dir 1.0000 0.0000 0.0000] {LAMP}
  proj 1.0 1.0 0.0 0.0 view t 0.00 0.00 0.00 world t 8.00 0.00 4.00
  stack 1000cbf3 1017f36b
  box -1.00..1.00  -1.00..0.00  -1.0000..1.0000
#1 prim 4 vs 81 rhw 0 fog 0/0 lit 1
  lightpos 0
  lights 1 [0 type 3 diffuse 1.000 1.000 1.000 dir 0.0000 1.0000 0.0000]
  stack 1000ccf1 100ccdc6
  box 11.00..13.00  -2.00..0.00  3.0000..5.0000
#2 prim 4 vs 144 rhw 1 fog 0/0 lit 0
  lights 1 [0 type 3 diffuse 1.000 1.000 1.000 dir 0.0000 1.0000 0.0000]
"""


def sun():
    return {"type": 3, "diffuse": [1.0, 1.0, 1.0], "dir": [0.0, 1.0, 0.0], "position": None, "range": None,
            "attenuation": None}


def lamp():
    return {"type": 1, "diffuse": [0.5, 0.4, 0.3], "dir": None, "position": [10.0, -2.0, 4.0], "range": 20.0,
            "attenuation": [0.0, 0.0, 0.25], "generator": "la00"}


def reply(chunk_lights, actor_lights):
    return {"query": "draw_lights", "status": "ok",
            "actors": [{"id": 7, "position": [12.0, 0.0, 4.0], "enabled": actor_lights}],
            "chunks": [{"position": [8.0, 0.0, 4.0], "enabled": chunk_lights}]}


class Pairing(unittest.TestCase):
    def test_log_keeps_lit_draws_and_drops_black_directionals(self):
        draws = pdl.parse_log(LOG)
        self.assertEqual([d["kind"] for d in draws], ["chunk", "actor"])
        self.assertEqual(len(draws[0]["lights"]), 2)
        self.assertEqual(draws[0]["lights"][1]["position"], [10.0, -2.0, 4.0])
        self.assertEqual(draws[1]["at"], [12.0, -1.0, 4.0])

    def test_equal_sides_do_not_differ(self):
        lines, differs = pdl.pair(pdl.parse_log(LOG), reply([sun(), lamp()], [sun()]), 3.0)
        self.assertFalse(differs, lines)
        self.assertIn("actor 7: reference 1 kuluu 1 (1 draws)", lines)

    def test_a_light_on_one_side_is_named(self):
        extra = dict(lamp(), position=[30.0, -2.0, 4.0])
        lines, differs = pdl.pair(pdl.parse_log(LOG), reply([sun(), extra], [sun()]), 3.0)
        self.assertTrue(differs)
        self.assertEqual(sum(line.startswith("  only reference") for line in lines), 1)
        self.assertEqual(sum(line.startswith("  only kuluu") for line in lines), 1)

    def test_an_unpaired_draw_differs(self):
        empty = {"actors": [], "chunks": []}
        lines, differs = pdl.pair(pdl.parse_log(LOG), empty, 3.0)
        self.assertTrue(differs)
        self.assertIn("actor: 1 reference draws pair with no Kuluu row", lines)

    def test_a_reply_that_is_not_ok_is_refused(self):
        with self.assertRaises(ValueError):
            pdl.load_reply('{"query":"draw_lights","status":"unavailable"}')


if __name__ == "__main__":
    unittest.main()
