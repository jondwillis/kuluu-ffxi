import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("synmob_death_batch", Path(__file__).parents[1] / "synmob_death_batch.py")
sdb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sdb)


def sample(t, status, meshes, plate=True):
    return {'present': True, 'status': status, 'phase': None, 'routine_alpha': None, 'plate': plate,
            'meshes_inherited': meshes, 't': t}


class RaceLookTests(unittest.TestCase):
    def test_seed_command_carries_race_gear_and_no_restart(self):
        argv = sdb.seed_race_command(3, 36, 7, '0x1036,0x2005')
        self.assertIn('--race', argv)
        self.assertEqual(argv[argv.index('--race') + 1], '7')
        self.assertIn('--no-restart', argv)
        self.assertEqual(argv[-2:], ['--gear', '0x1036,0x2005'])
        self.assertNotIn('--gear', sdb.seed_race_command(3, 36, 7))

    def test_server_ended_bare_body_counts_as_gone(self):
        self.assertTrue(sdb.body_drawn(sample(1.0, 1, 48)))
        self.assertFalse(sdb.body_drawn(sample(19.0, sdb.STATUS_DISAPPEAR, 0, plate=False)))

    def test_race_look_leg_passes_when_body_and_plate_end_with_the_server(self):
        trace = [sample(t, 1, 48) for t in (0.0, 5.0, 10.0, 15.0, 18.0)]
        trace += [sample(t, sdb.STATUS_DISAPPEAR, 0, plate=False) for t in (19.0, 20.0, 24.0)]
        result = sdb.judge(sample(-1.0, 1, 48), trace)
        self.assertEqual(result['verdict'], 'pass')
        self.assertEqual(result['plate_end_s'], 19.0)


if __name__ == '__main__':
    unittest.main()
