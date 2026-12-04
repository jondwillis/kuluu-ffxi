import io
import json
import os
import sys
import contextlib
import io
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(__file__))
import vana_time as vt  # noqa: E402

EPOCH = vt.VANADIEL_EPOCH
NOW = 1_800_000_000


class ClockTests(unittest.TestCase):
    def test_epoch_is_firesday_midnight_886(self):
        v = vt.vana_time(EPOCH)
        self.assertEqual((v.year, v.month, v.day, v.hour, v.minute, v.weekday_name), (886, 1, 1, 0, 0, 'Firesday'))

    def test_clock_runs_25_times_faster(self):
        v = vt.vana_time(EPOCH + 144)  # one Vana'diel hour is 144 earth seconds
        self.assertEqual((v.hour, v.minute), (1, 0))
        self.assertEqual(vt.vana_time(EPOCH + 2.4).minute, 1)

    def test_day_is_3456_seconds_and_weekday_wraps_after_eight(self):
        self.assertEqual(vt.vana_time(EPOCH + 3456).day, 2)
        self.assertEqual(vt.vana_time(EPOCH + 3456 * 8).weekday_name, 'Firesday')
        self.assertEqual(vt.vana_time(EPOCH + 3456 * 7).weekday_name, 'Darksday')

    def test_month_and_year_rollover(self):
        v = vt.vana_time(EPOCH + 3456 * 30)
        self.assertEqual((v.month, v.day), (2, 1))
        v = vt.vana_time(EPOCH + 3456 * 360)
        self.assertEqual((v.year, v.month, v.day, v.yearday), (887, 1, 1, 0))

    def test_totd_bands(self):
        bands = {0: 'midnight', 3: 'midnight', 4: 'newday', 5: 'newday', 6: 'dawn', 7: 'day', 16: 'day',
                 17: 'dusk', 18: 'evening', 19: 'evening', 20: 'night', 23: 'night'}
        for hour, name in bands.items():
            self.assertEqual(vt.totd_name(hour), name, hour)

    def test_moon_cycle_is_84_days(self):
        phases = [vt.moon_phase(d) for d in range(84)]
        self.assertEqual(phases, [vt.moon_phase(d + 84) for d in range(84)])
        self.assertEqual(max(phases), 100)
        self.assertEqual(min(phases), 0)
        start = next(d for d in range(84) if vt.moon_daysmod(d) == 0)
        self.assertEqual(vt.moon_phase(start), 100)
        self.assertEqual(vt.moon_direction(start), 'neither')
        self.assertEqual(vt.moon_direction(start + 1), 'waning')
        self.assertEqual(vt.moon_direction(start + 43), 'waxing')


class OffsetTests(unittest.TestCase):
    def test_offset_lands_on_target_minute(self):
        for target in (0, 65, 5 * 60 + 30, 17 * 60, 1439):
            v = vt.vana_time(NOW + vt.offset_to_vana_minute(NOW, target))
            self.assertLessEqual(abs((v.hour * 60 + v.minute) - target), 1, target)

    def test_lead_lands_before_target(self):
        v = vt.vana_time(NOW + vt.offset_to_vana_minute(NOW, 17 * 60, lead_vmin=5))
        self.assertEqual((v.hour, v.minute), (16, 55))

    def test_offset_is_less_than_one_vana_day(self):
        self.assertLess(vt.offset_to_vana_minute(NOW, 600), 3456)

    def test_offset_to_next_weekday_and_moon(self):
        seconds = vt.offset_to_next(NOW, lambda v: v.weekday_name == 'Darksday', hour=12)
        v = vt.vana_time(NOW + seconds)
        self.assertEqual((v.weekday_name, v.hour), ('Darksday', 12))
        self.assertLess(seconds, 3456 * 8)
        seconds = vt.offset_to_next(NOW, lambda v: v.moon_phase >= 98, hour=12)
        self.assertGreaterEqual(vt.vana_time(NOW + seconds).moon_phase, 98)

    def test_offset_to_next_none_when_unmatched(self):
        self.assertIsNone(vt.offset_to_next(NOW, lambda v: False, horizon_days=10))

    def test_phase_offsets(self):
        now = NOW + 123
        n = vt.offset_to_phase(now, 182.5, 864, lead=30)
        self.assertTrue(0 <= n < 864)
        self.assertAlmostEqual((now + n) % 864, 152.5, delta=1)
        n = vt.offset_to_phase(now, vt.CHOCOBO_SLOT['start'], 900, lead=20)
        self.assertAlmostEqual((now + n) % 900, 339, delta=1)


class TransportTests(unittest.TestCase):
    def test_airship_param0_matches_script_formula(self):
        self.assertEqual(vt.airship_param0(0, 0), 0)
        self.assertEqual(vt.airship_param0(6, 0), 0)
        self.assertEqual(vt.airship_param0(1, 0), 144)
        self.assertEqual(vt.airship_param0(5, 59), 861)

    def test_ferry_status(self):
        s = vt.ferry_status('silver_sea', 4, 45)
        self.assertEqual((s['action'], s['time_left_s']), (0, 15 * 60 // 25))
        self.assertEqual(vt.ferry_status('silver_sea', 5, 30)['action'], 1)
        self.assertEqual(vt.ferry_status('silver_sea', 23, 59)['action'], 1)
        self.assertEqual(vt.ferry_status('open_sea', 0, 0)['leg_end_minute'], 160)

    def test_ferry_leg_tables_are_ordered_and_end_at_midnight(self):
        for name, legs in vt.FERRY_ROUTES.items():
            ends = [end for end, _ in legs]
            self.assertEqual(ends, sorted(ends), name)
            self.assertEqual(ends[-1], 1440, name)


class ResetTests(unittest.TestCase):
    def test_jst_midnight(self):
        # 2026-12-04 12:00 UTC is 21:00 JST, so JST midnight is 3 h later.
        noon = 1796385600
        self.assertEqual(vt.jst_next_midnight(noon) - noon, 3 * 3600)

    def test_weekly_reset_is_monday_jst(self):
        for day in range(7):
            base = 1796385600 + day * 86400
            reset = vt.jst_next_weekly_reset(base)
            self.assertGreater(reset, base)
            self.assertLessEqual(reset - base, 7 * 86400)
            jst_days, rest = divmod(reset + vt.JST_OFFSET, 86400)
            self.assertEqual(rest, 0)
            self.assertEqual((jst_days + 3) % 7, 0)  # 1970-01-01 was a Thursday, so Monday is 0


class GmLineTests(unittest.TestCase):
    def test_lines_are_short(self):
        for line in vt.gm_lines(2_000_000_000):
            self.assertLessEqual(len(line.encode()), vt.GM_LINE_LIMIT)

    def test_cli_emits_json(self):
        out = io.StringIO()
        with redirect_stdout(out):
            vt.main(['--unix', str(NOW), 'chocobo', 'start'])
        data = json.loads(out.getvalue())
        self.assertEqual(data['gm_lines'][0], f'!addtime {data["addtime_seconds"]}')
        self.assertIn('local', data['rule'])


class CliInputTests(unittest.TestCase):
    def run_cli(self, *argv):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            vt.main(list(argv))
        return out.getvalue()

    def test_bad_input_exits_with_message(self):
        for argv in (['to', '--at', '12'], ['to', '--at', '12:00', '--moon', '5'], ['ferry', 'silver_sea', '9'], ['ferry', 'silver_sea', '-1']):
            with self.assertRaises(SystemExit):
                self.run_cli('--unix', '1800000000', *argv)

    def test_unix_after_subcommand(self):
        self.assertEqual(self.run_cli('reset', 'daily', '--unix', '1800000000'), self.run_cli('--unix', '1800000000', 'reset', 'daily'))

    def test_reset_lead_rolls_forward(self):
        base = vt.jst_next_midnight(1800000000) - 10
        with contextlib.redirect_stdout(io.StringIO()) as out:
            vt.main(['--unix', str(base), 'reset', 'daily', '--lead', '60'])
        self.assertIn('!addtime ' + str(vt.jst_next_midnight(base + 60) - 60 - base), out.getvalue())


if __name__ == '__main__':
    unittest.main()
