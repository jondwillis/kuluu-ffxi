#!/usr/bin/env python3
"""Run: python3 docs/runsheet-scripts/test_signature_queue_survey_b64a_w33.py"""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import signature_queue_survey_b64a_w33 as q  # noqa: E402

BLOB = '0000' + (824).to_bytes(2, 'little').hex() + '00' * 16
POOL = ("INSERT INTO `mob_pools` VALUES (7,'a','a',1,0x" + BLOB
        + ',1,1,1,240,100,0,0,0,0,0,0,0,0,0,0,0,3,0,0,42,149,1,12);')
SKILLS = ("INSERT INTO `mob_skills` VALUES (10,5,'unscripted',0,0.0,7.0,2000,0,4,0,0,0,0,0,0);\n"
          "INSERT INTO `mob_skills` VALUES (11,6,'bite',0,0.0,9.5,2000,0,4,0,0,0,0,0,0);")
LISTS = "INSERT INTO `mob_skill_lists` VALUES ('x',42,10);\nINSERT INTO `mob_skill_lists` VALUES ('x',42,11);"


class QueueTest(unittest.TestCase):
    def test_signed_family_is_left_out(self):
        rows = ['Monster family mit (model 824) (group 245): model, idle',
                'Monster family gal (model 830): model, idle',
                'Monster family gal (West Ronfaure Gal 17187061): Bite (mobskill 11) ready line']
        self.assertEqual(q.families_without_signature(rows), {'mit': [824]})

    def test_first_scripted_skill_is_chosen(self):
        out, unreachable = q.queue({'mit': [824], 'gal': [830]}, *q.parse_sql(POOL, SKILLS, LISTS), {'bite'})
        self.assertEqual(out, [('mit', 824, 11, 6, 'bite', 9.5, [824])])
        self.assertEqual(unreachable, [('gal', [830])])

    def test_equipped_look_has_no_model(self):
        self.assertIsNone(q.model_of('0100' + '00' * 18))


if __name__ == '__main__':
    unittest.main()
