"""Checks for the equipped race-5 NPC fixture predicate and its guarded position SQL."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import race5_npc_fixture as fixture  # noqa: E402


def subject(x, y, race=fixture.RACE, look=fixture.LOOK, index=fixture.ACT_INDEX):
    return {'id': fixture.NPC_ID, 'act_index': index, 'model': {'race': race, 'look': list(look)},
            'pos': {'x': x, 'y': y, 'z': -2.0}}


def patrol(steps=14):
    (ax, _, ay), (bx, _, by) = fixture.ROUTE
    return [subject(ax + (bx - ax) * i / (steps - 1), ay + (by - ay) * i / (steps - 1)) for i in range(steps)]


class ClassifyTests(unittest.TestCase):
    def test_full_leg_with_the_exact_look_passes(self):
        verdict = fixture.classify([None] + patrol())
        self.assertTrue(verdict['equipped_race5'])
        self.assertTrue(verdict['moving'])
        self.assertTrue(verdict['reached_both_nodes'])
        self.assertTrue(verdict['pass'])
        self.assertEqual((verdict['samples'], verdict['present']), (15, 14))

    def test_standing_actor_fails_movement(self):
        verdict = fixture.classify([subject(-241.0, 63.0)] * 10)
        self.assertTrue(verdict['equipped_race5'])
        self.assertFalse(verdict['moving'])
        self.assertFalse(verdict['pass'])

    def test_other_race_or_slot_fails_the_look(self):
        for sample in (subject(-241.0, 63.0, race=1), subject(-241.0, 63.0, look=(0,) * 8),
                       subject(-241.0, 63.0, index=0x7F0)):
            verdict = fixture.classify(patrol() + [sample])
            self.assertFalse(verdict['equipped_race5'])
            self.assertFalse(verdict['pass'])

    def test_standard_model_is_not_an_equipped_look(self):
        rows = patrol()
        for row in rows:
            row['model'] = 1280
        self.assertFalse(fixture.classify(rows)['equipped_race5'])

    def test_absent_subject_fails(self):
        self.assertFalse(fixture.classify([None, None])['pass'])


class SqlTests(unittest.TestCase):
    def test_sql_rows_reads_mariadb_batch_output(self):
        rows = fixture.sql_rows('pos_zone\tpos_x\n235\t-236\n')
        self.assertEqual(rows, [{'pos_zone': '235', 'pos_x': '-236'}])
        self.assertEqual(fixture.sql_rows(''), [])

    def test_restore_writes_every_saved_column(self):
        row = dict(zip(fixture.CHAR_COLUMNS, ('230', '230', '1.5', '-2', '3.25', '64')))
        statement = fixture.restore_statement('Surveythrn', row)
        for column, value in row.items():
            self.assertIn(f'{column}={value}', statement)
        self.assertTrue(statement.endswith("WHERE charname='Surveythrn';"))

    def test_restore_refuses_a_non_numeric_value(self):
        row = dict.fromkeys(fixture.CHAR_COLUMNS, '1')
        row['pos_x'] = '1; DROP TABLE chars'
        with self.assertRaises(ValueError):
            fixture.restore_statement('Surveythrn', row)

    def test_place_stands_in_zone_235_with_height_in_pos_y(self):
        statement = fixture.place_statement('Surveythrn')
        self.assertIn('pos_zone=235', statement)
        self.assertIn('pos_y=-2.0', statement)
        self.assertIn('pos_rot=128', statement)

    def test_names_are_checked(self):
        self.assertEqual(fixture.safe_name('Surveythrn'), 'Surveythrn')
        with self.assertRaises(SystemExit):
            fixture.safe_name("x' OR 1=1")

    def test_provider_needs_a_local_slot(self):
        for slot in (None, -1, 8):
            with self.assertRaises(SystemExit):
                fixture.provider(slot, 'sql', 'SELECT 1;')


if __name__ == '__main__':
    unittest.main()
