"""Check the pure parts of the trial pair provisioner."""

import json
import unittest

import provision_trial_pair as p


class Provision(unittest.TestCase):
    def test_letters(self):
        self.assertEqual([p.letters(n) for n in (1, 26, 27, 28)], ["a", "z", "aa", "ab"])

    def test_next_tag_skips_used(self):
        self.assertEqual(p.next_tag({"tp1ref1202", "tp2nat1202", "other"})[0], "tp3")
        self.assertEqual(p.next_tag(set()), ("tp1", 1))

    def test_names(self):
        plan = p.plan_names("tp3", 3, "1202")
        self.assertEqual(plan["reference"]["account"], "tp3ref1202")
        self.assertEqual(plan["kuluu"]["character"], "Trialck")
        self.assertEqual(plan["kuluu"]["credentials"], "tp3-nat-login.json")
        with self.assertRaises(ValueError):
            p.plan_names("tp3", 3, "1202", "Bad1")

    def test_sql_quoting_refuses_odd_text(self):
        with self.assertRaises(ValueError):
            p.sql_text("a'; DROP TABLE x;--")

    def test_clone_sql(self):
        columns = {"chars": ["charid", "accid", "charname", "moghouse", "pos_zone", "lastupdate"],
                   "char_look": ["charid", "race"], "char_equip": ["containerid", "charid"]}
        sql = p.clone_sql(template=10, charid=40, accid=1030, name="Trialar", password_hash="$2a$10$abc",
                          login="tp1ref1202", columns=columns, race=7, place=(234, 1.0, 2.0, 3.0, 0))
        self.assertTrue(sql.startswith("START TRANSACTION;") and sql.endswith("COMMIT;"))
        self.assertIn("40, 1030, 'Trialar', 0, 234", sql)
        self.assertIn("`charid`=10", sql)
        self.assertNotIn("lastupdate", sql)
        self.assertIn("DELETE FROM `char_equip` WHERE `charid`=40;", sql)
        self.assertNotIn("DELETE FROM `char_look`", sql)
        self.assertIn("UPDATE `char_look` SET `race`=7 WHERE `charid`=40;", sql)
        self.assertEqual(sql.count("DELETE"), 1)
        for bad in (0, -1, "1"):
            with self.assertRaises(ValueError):
                p.clone_sql(template=bad, charid=40, accid=1030, name="Trialar", password_hash="x", login="a",
                            columns=columns)

    def test_registry_append_keeps_layout(self):
        text = '{\n  "accounts": [\n    {"account": "a"}\n  ],\n  "excluded": []\n}\n'
        plan = p.plan_names("tp1", 1, "1202")
        entries = p.registry_entries(plan, {"reference": 1030, "kuluu": 1031}, {"reference": 40, "kuluu": 41}, "note")
        out = p.append_entries(text, entries)
        data = json.loads(out)
        self.assertEqual([a["account"] for a in data["accounts"]], ["a", "tp1ref1202", "tp1nat1202"])
        self.assertEqual(data["accounts"][1]["pair"], "tp1nat1202")
        self.assertEqual(data["accounts"][2]["side"], "kuluu")
        with self.assertRaises(ValueError):
            p.append_entries("{}", entries)

    def test_place(self):
        self.assertEqual(p.parse_place("234:75,-16,-137.1,0"), (234, 75.0, -16.0, -137.1, 0))
        with self.assertRaises(ValueError):
            p.parse_place("234:1,2")

    def test_password_shape(self):
        self.assertTrue(p.make_password().isalnum())


if __name__ == "__main__":
    unittest.main()
