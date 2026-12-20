#!/usr/bin/env python3
"""Unit tests for the synmob death batch pass rule and GM line building."""
import re
import unittest

import synmob_death_batch as batch


def trace(body_end, plate_end, server_end, until=26.0, step=0.5, gone_at=None):
    """Samples every `step` s: body drawn before body_end, plate before plate_end, status 0 before server_end."""
    out, t = [], 0.0
    while t <= until:
        present = gone_at is None or t < gone_at
        out.append({
            't': t,
            'present': present,
            'status': 0 if server_end is None or t < server_end else batch.STATUS_DISAPPEAR,
            'phase': 'hold' if body_end is None or t < body_end else 'gone',
            'plate': plate_end is None or t < plate_end,
        })
        t += step
    return out


PRE = {'present': True, 'plate': True}


class BodyTiming(unittest.TestCase):
    def test_fade_start_and_removal_come_from_the_despawn_phase(self):
        samples = [{'t': t, 'phase': p} for t, p in
                   [(15.5, 'hold'), (16.0, 'fade'), (16.5, 'fade'), (17.0, 'gone'), (17.5, 'gone')]]
        self.assertEqual(batch.body_timing(samples), {'fade_start_s': 16.0, 'removed_s': 17.0, 'fade_s': 1.0,
                                                      'colour_fade_s': None, 'colour_hidden_s': None,
                                                      'body_gone_s': 17.0})

    def test_a_routine_colour_stage_removes_the_body_before_the_despawn_fade(self):
        samples = [{'t': 0.5, 'phase': 'hold', 'present': True, 'routine_alpha': None},
                   {'t': 1.0, 'phase': 'hold', 'present': True, 'routine_alpha': 0.4},
                   {'t': 1.5, 'phase': 'hold', 'present': True, 'routine_alpha': 0.0},
                   {'t': 17.0, 'phase': 'gone', 'present': True, 'routine_alpha': 0.0}]
        got = batch.body_timing(samples)
        self.assertEqual((got['colour_fade_s'], got['colour_hidden_s'], got['body_gone_s']), (1.0, 1.5, 1.5))
        self.assertEqual(batch.final_change(samples, batch.body_drawn), 1.5)

    def test_no_phase_change_leaves_none(self):
        got = batch.body_timing([{'t': 1.0, 'phase': 'hold'}])
        self.assertEqual((got['fade_start_s'], got['removed_s'], got['fade_s']), (None, None, None))

    def test_particle_count_tallies_live_actor_generators_only(self):
        reply = {'generators': [{'kind': 'actor', 'id': 'a', 'live_particles': 3},
                                {'kind': 'actor', 'id': 'b', 'live_particles': 0},
                                {'kind': 'zone', 'id': 'z', 'live_particles': 9}]}
        self.assertEqual(batch.particle_count(reply), {'actor_live': 3, 'by_id': {'a': 3}})


class Judge(unittest.TestCase):
    def test_plate_ending_with_the_entity_after_the_body_passes(self):
        got = batch.judge(PRE, trace(16.5, 19.0, 19.0))
        self.assertEqual(got['verdict'], 'pass', got)
        self.assertEqual((got['body_end_s'], got['plate_end_s'], got['plate_after_body_s']), (16.5, 19.0, 2.5))

    def test_despawned_entity_ends_body_plate_and_server_together(self):
        got = batch.judge(PRE, trace(None, None, None, gone_at=18.0))
        self.assertEqual(got['verdict'], 'pass', got)
        self.assertEqual(got['server_end_s'], 18.0)

    def test_plate_kept_after_the_body_fails(self):
        got = batch.judge(PRE, trace(16.5, None, 19.0))
        self.assertEqual(got['verdict'], 'fail')
        self.assertIn('still shown', got['why'])

    def test_plate_outliving_the_server_end_fails(self):
        got = batch.judge(PRE, trace(16.5, 21.5, 19.0))
        self.assertEqual(got['verdict'], 'fail')
        self.assertIn('server end', got['why'])

    def test_plate_dropped_before_the_body_fails(self):
        got = batch.judge(PRE, trace(19.0, 10.0, 10.0))
        self.assertEqual(got['verdict'], 'fail')
        self.assertIn('before the body', got['why'])

    def test_late_end_past_the_deadline_fails(self):
        got = batch.judge(PRE, trace(16.5, 25.5, 25.5, until=30.0))
        self.assertEqual(got['verdict'], 'fail')

    def test_body_never_removed_fails(self):
        self.assertEqual(batch.judge(PRE, trace(None, 19.0, 19.0))['verdict'], 'fail')

    def test_missing_plate_or_mob_before_the_kill_is_void(self):
        got = batch.judge({'present': True, 'plate': False}, trace(16.5, 19.0, 19.0))
        self.assertEqual(got['verdict'], 'body-only')
        self.assertEqual(got['body_end_s'], 16.5)
        self.assertEqual(batch.judge(None, [])['verdict'], 'void')

    def test_a_plate_that_flickers_back_counts_from_its_last_end(self):
        samples = trace(16.5, 19.0, 19.0)
        samples[30]['plate'] = False  # t = 15.0, one hidden sample
        self.assertEqual(batch.final_change(samples, batch.plate_shown), 19.0)


class Lines(unittest.TestCase):
    def test_kill_lines_stay_within_the_gm_limit_and_cover_every_id(self):
        ids = [17885184 + n for n in range(7)]
        lines = batch.kill_lines(ids)
        self.assertGreater(len(lines), 1)
        for line in lines:
            self.assertLessEqual(len(line.encode()), batch.MAX_LINE_BYTES)
            self.assertTrue(line.startswith('!exec for _,i in ipairs({'))
        got = [int(n) for line in lines for n in re.findall(r'\d{8}', line)]
        self.assertEqual(got, ids)

    def test_sample_reads_plate_phase_and_status_by_id(self):
        entities = {'entities': [{'id': 7, 'status': 2, 'model': 368}]}
        draws = {'plates': [{'id': 7, 'shown': False, 'in_view': True}],
                 'despawn': [{'id': 7, 'phase': 'disappeared'}], 'actors': []}
        got = batch.sample_of(7, entities, draws)
        self.assertEqual((got['present'], got['status'], got['phase'], got['plate'], got['model']),
                         (True, 2, 'disappeared', False, 368))
        self.assertFalse(batch.sample_of(8, entities, draws)['present'])


if __name__ == '__main__':
    unittest.main()
