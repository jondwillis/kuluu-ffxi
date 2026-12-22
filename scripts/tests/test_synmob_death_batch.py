import importlib.util
from pathlib import Path
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location("synmob_death_batch", Path(__file__).parents[1] / "synmob_death_batch.py")
sdb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sdb)


def sample(t, status, meshes, plate=True):
    return {'present': True, 'status': status, 'phase': None, 'routine_alpha': None, 'plate': plate,
            'meshes_inherited': meshes, 't': t}


class RaceLookTests(unittest.TestCase):
    def test_race_mob_is_found_by_its_zone_id_once_the_look_arrives(self):
        mob = 0x1000000 | 270 << 12 | 1016
        replies = iter([[{'id': mob, 'model': 5}], [{'id': mob, 'model': {'race': 1}, 'status': 1}]])
        client = mock.Mock(query=lambda _: {'entities': next(replies)})
        with mock.patch.object(sdb.time, 'sleep'):
            self.assertEqual(sdb.find_race_mob(client, 270, 1), mob)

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
