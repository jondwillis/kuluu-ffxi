import unittest

import two_actor_pool as pool


class TwoActorPoolTest(unittest.TestCase):
    def test_pool_has_add_treasure_after_party(self):
        lines = pool.pool_lines(4096)
        self.assertIn('!exec player:addTreasure(4096)', lines[2])
        self.assertIn('/pcmd', lines[1])

    def test_pool_rejects_bad_item(self):
        with self.assertRaises(ValueError):
            pool.pool_lines(0)

    def test_recipe_sql_is_read_only(self):
        sql = pool.recipe_sql('water')
        self.assertTrue(sql.startswith('SELECT'))
        self.assertIn('Crystal=4101', sql)
        with self.assertRaises(ValueError):
            pool.recipe_sql('plasma')

    def test_synth_lines_give_crystal_then_items(self):
        lines = pool.synth_lines([17, 18], 'ice')
        self.assertEqual(lines[0], 'B: !additem 4097 1')
        self.assertEqual(lines[2], 'B: !additem 18 1')


if __name__ == '__main__':
    unittest.main()
