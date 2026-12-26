#!/usr/bin/env python3
"""Verify how flow_report.py counts rows and tokens, raises flags, and judges a trial, and how goal_gate.py refuses."""

import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import flow_report  # noqa: E402
import goal_gate  # noqa: E402

_TIMING_SAVED = {}
_TIMING_TMP = None


def setUpModule():
    """Keep every test out of the real trial timing log."""
    global _TIMING_TMP
    _TIMING_TMP = tempfile.TemporaryDirectory()
    for name in ("KULUU_TRIAL_TIMING_DIR", "KULUU_TRIAL_TIMING"):
        _TIMING_SAVED[name] = os.environ.pop(name, None)
    os.environ["KULUU_TRIAL_TIMING_DIR"] = _TIMING_TMP.name


def tearDownModule():
    for name, value in _TIMING_SAVED.items():
        if value is None:
            os.environ.pop(name, None)
        else:
            os.environ[name] = value
    _TIMING_TMP.cleanup()


GOAL = '<command-args>Load the bead-cycle skill in implement mode. Choose work.</command-args>'


def claude_line(message_id, stamp, usage=None, command=None, tool=None, effort='medium', model='model-a', extra=None):
    content = [{'type': 'text', 'text': 'x'}]
    if command or tool:
        content = [{'type': 'tool_use', 'id': 'tu-' + message_id, 'name': tool or 'Bash', 'input': {'command': command} if command else {}}]
    message = {'id': message_id, 'model': model, 'content': content}
    if usage:
        message['usage'] = dict(zip(('input_tokens', 'cache_creation_input_tokens', 'cache_read_input_tokens',
                                     'output_tokens'), usage), **(extra or {}))
    return json.dumps({'type': 'assistant', 'timestamp': stamp, 'effort': effort, 'message': message},
                      separators=(',', ':')).encode() + b'\n'


def tool_result(stamp, text, use='t', error=False):
    content = [{'type': 'tool_result', 'tool_use_id': use, 'content': text, 'is_error': error}]
    return json.dumps({'type': 'user', 'timestamp': stamp, 'message': {'role': 'user', 'content': content}},
                      separators=(',', ':')).encode() + b'\n'


def user_line(text):
    return json.dumps({'type': 'user', 'message': {'role': 'user', 'content': text}}, separators=(',', ':')).encode() + b'\n'


class Rows(unittest.TestCase):
    @staticmethod
    def rows(**states):
        return {name: dict(zip(('status', 'reason_class', 'bead'), (*state, None, None)[:3])) for name, state in states.items()}

    def test_transitions_separate_fixed_rows_from_rows_born_matched(self):
        before = self.rows(a=('different',), b=('missing',), c=('matched',), d=('matched',), gone=('matched',))
        after = self.rows(a=('matched',), b=('missing',), c=('different',), d=('matched',), e=('matched',), f=('missing',),
                          g=('unverified',))
        counts = flow_report.transitions(before, after)
        self.assertEqual((counts['fixed'], counts['regressed']), (1, 1))
        self.assertEqual((counts['born_matched'], counts['born_open'], counts['born_other']), (1, 1, 1))
        self.assertEqual((counts['removed'], counts['rows']), (1, 7))
        self.assertEqual((counts['unsettled'], counts['settled_open'], counts['reopened'], counts['born_unsettled']), (4, 1, 1, 2))

    def test_a_decision_settles_a_row_and_an_unverified_row_can_settle(self):
        before = self.rows(a=('different', 'needs-fix'), b=('unverified',), c=('excluded',))
        after = self.rows(a=('different', 'intentional'), b=('matched',), c=('excluded',))
        counts = flow_report.transitions(before, after)
        self.assertEqual((counts['settled_open'], counts['unsettled'], counts.get('fixed', 0)), (2, 0, 0))

    def test_a_row_added_settled_counts_only_under_a_bug_bead(self):
        after = self.rows(a=('matched', None, 'k-bug'), b=('matched', None, 'k-task'), c=('matched',), d=('excluded',))
        cell = flow_report.transitions({}, after)
        counts = flow_report.settled_counts(cell, {'k-bug'})
        self.assertEqual((counts['settled'], counts['born_fixed'], counts['born_checked']), (1, 1, 2))
        counts = flow_report.settled_counts(cell, None)
        self.assertEqual((counts['settled'], counts['born_fixed'], counts['born_checked']), (0, None, 3))
        self.assertIn('tracker not reachable', flow_report.rows_text(counts))


class Transcripts(unittest.TestCase):
    def sink(self):
        self.state = {}
        return flow_report.Sink(self.state)

    def test_a_claude_message_counts_once_and_takes_the_session_mode(self):
        sink, entry = self.sink(), {}
        lines = [user_line(GOAL),
                 claude_line('m1', '2026-12-08T20:00:00Z', (10, 100, 1000, 5)),
                 claude_line('m1', '2026-12-08T20:00:01Z', (10, 100, 1000, 5), command='python3 scripts/next_batch.py'),
                 claude_line('m2', '2026-12-08T20:00:05Z', (1, 0, 2000, 2), command='bd close k-1')]
        flow_report.parse_claude(lines, 's1', False, entry, sink)
        day = flow_report.local_day('2026-12-08T20:00:00Z')
        cell = self.state['days'][day]['implement']
        self.assertEqual([cell[kind] for kind in flow_report.KINDS], [11, 100, 3000, 7])
        self.assertEqual(list(cell['models']), ['model-a medium main'])
        hour = self.state['hours']['s1'][flow_report.local_hour('2026-12-08T20:00:00Z')]
        self.assertEqual(hour[1:], [1, 1])
        self.assertEqual(self.state['sessions']['s1']['mode'], 'implement')

    def test_a_worker_transcript_adds_to_its_parent_mode_and_to_the_worker_share(self):
        sink = self.sink()
        flow_report.parse_claude([user_line(GOAL)], 's1', False, {}, sink)
        flow_report.parse_claude([claude_line('w1', '2026-12-08T20:00:00Z', (0, 0, 0, 10), command='git commit -m x',
                                              effort='low')], 's1', True, {}, sink)
        cell = self.state['days'][flow_report.local_day('2026-12-08T20:00:00Z')]['implement']
        self.assertEqual(cell['sub'], 50)
        self.assertEqual(cell['unpriced'], 50)
        self.assertEqual(list(cell['models']), ['model-a low worker'])

    def test_cost_follows_the_model_price_the_cache_write_life_and_fast_mode(self):
        tokens = {'in': 1000, 'cw': 1000, 'cr': 1000, 'out': 1000}
        self.assertEqual(flow_report.weighted(tokens, 'claude-sonnet-5-5'), (1000 + 1250 + 50 + 5000, True))
        self.assertEqual(flow_report.weighted(tokens, 'claude-opus-5-5-20261001'), (2 * 7300, True))
        self.assertEqual(flow_report.weighted(tokens, 'us.anthropic.claude-fable-5-2'), (4000 + 5000 + 100 + 20000, True))
        self.assertEqual(flow_report.weighted({**tokens, 'cw1h': 1000}, 'claude-sonnet-5-5'), (1000 + 2000 + 50 + 5000, True))
        self.assertEqual(flow_report.weighted(tokens, 'claude-sonnet-5-5', fast=True), (2 * 7300, True))
        for name in ('sonnet', 'opus'):
            self.assertEqual(flow_report.rates(f'claude-{name}-5-6'), flow_report.rates(f'claude-{name}-5-5'))
        self.assertEqual(flow_report.weighted(tokens, 'gpt-6.2-sol'), (7300, False))
        self.assertEqual(flow_report.rates('claude-fable-5')['cr'], 0.5)
        self.assertEqual(flow_report.rates('accounts/fireworks/models/glm-5p3')['out'], 2.2)
        self.assertEqual(flow_report.rates('glm-flash-latest[1m]')['in'], 0.075)
        self.assertEqual(flow_report.dollars(1_000_000), 2.0)

    def test_ultrafast_uses_standard_rates_on_a_pro_plan_and_requested_router_wins(self):
        tokens = {'in': 1000, 'cw': 1000, 'cr': 1000, 'out': 1000}
        with tempfile.TemporaryDirectory() as tmp:
            catalog = Path(tmp) / 'catalog-cache.json'
            catalog.write_text(json.dumps({'snapshot': {'planTier': 'PRO', 'planState': 'ACTIVE'}}))
            with mock.patch.dict(os.environ, {'KULUU_NEXUS_CATALOG': str(catalog)}):
                flow_report._nexus_plan.cache_clear()
                flow_report.rates.cache_clear()
                self.assertAlmostEqual(flow_report.weighted(tokens, 'deepseek-v4p1-flash-1214-ultrafast')[0], 470.25)
            flow_report._nexus_plan.cache_clear()
            flow_report.rates.cache_clear()
        with mock.patch.dict(os.environ, {'KULUU_NEXUS_CATALOG': '/nonexistent/catalog-cache.json'}):
            flow_report._nexus_plan.cache_clear()
            flow_report.rates.cache_clear()
            self.assertAlmostEqual(flow_report.weighted(tokens, 'deepseek-v4p1-flash-1214-ultrafast')[0], 1175.625)
        flow_report._nexus_plan.cache_clear()
        flow_report.rates.cache_clear()
        self.assertEqual(flow_report.billed_model({'requestedModel': 'auto[1m]'}, {'model': 'deepseek-v4p1-flash-1214-ultrafast'}),
                         'deepseek-v4p1-flash-1214-ultrafast')
        self.assertEqual(flow_report.billed_model({'requestedModel': 'deepseek-v4p1-flash-1214-ultrafast'},
                                                 {'model': 'deepseek-v4p1-flash-1214'}),
                         'deepseek-v4p1-flash-1214-ultrafast')

    def test_a_claude_message_is_priced_by_its_model_and_usage_details(self):
        sink = self.sink()
        extra = {'cache_creation': {'ephemeral_1h_input_tokens': 100, 'ephemeral_5m_input_tokens': 0}, 'speed': 'fast'}
        flow_report.parse_claude([claude_line('m1', '2026-12-08T20:00:00Z', (10, 100, 1000, 5),
                                              model='claude-opus-5-5', extra=extra)], 's1', False, {}, sink)
        cell = self.state['days'][flow_report.local_day('2026-12-08T20:00:00Z')]['other']
        self.assertEqual(cell['cost'], 2 * 2 * (10 + 100 * 2 + 1000 * 0.05 + 5 * 5))
        self.assertNotIn('unpriced', cell)

    def test_worker_seconds_sum_the_pauses_between_messages_up_to_the_cap(self):
        sink, entry = self.sink(), {}
        stamps = ('2026-12-08T20:00:00Z', '2026-12-08T20:01:00Z', '2026-12-08T20:45:00Z')
        flow_report.parse_claude([claude_line(f'w{n}', stamp, (0, 0, 0, 1)) for n, stamp in enumerate(stamps)],
                                 's1', True, entry, sink)
        cell = self.state['days'][flow_report.local_day(stamps[0])]['other']
        self.assertEqual(cell['worker_s'], 60 + flow_report.WORKER_GAP)

    def test_worker_wait_turns_large_prompts_moved_commands_and_compactions_are_counted(self):
        sink = self.sink()
        flow_report.parse_claude([user_line(GOAL)], 's1', False, {}, sink)
        boundary = json.dumps({'type': 'system', 'subtype': 'compact_boundary', 'timestamp': '2026-12-10T20:05:00Z'})
        worker = [claude_line('w1', '2026-12-10T20:00:00Z', (10, 0, 150_000, 5), command='python3 scripts/wait_for.py --timeout 170 x'),
                  claude_line('w1', '2026-12-10T20:00:00Z', (10, 0, 150_000, 5), command='sleep 30; cat log'),
                  tool_result('2026-12-10T20:03:00Z', 'Command was moved to the background (ID: b1).'),
                  tool_result('2026-12-10T20:03:30Z', 'the doc says a command can be moved to the background'),
                  claude_line('w2', '2026-12-10T20:04:00Z', (10, 0, 210_000, 5), command='cargo build'),
                  boundary.encode() + b'\n',
                  claude_line('w3', '2026-12-10T20:06:00Z', (10, 0, 30_000, 5), tool='TaskOutput'),
                  claude_line('w4', '2026-12-10T20:07:00Z', (10, 0, 220_000, 5), command='bd show x')]
        flow_report.parse_claude(worker, 's1', True, {}, sink)
        cell = self.state['days'][flow_report.local_day('2026-12-10T20:00:00Z')]['implement']
        self.assertEqual([cell[key] for key in ('workers', 'turns', 'wait_n', 'moved', 'compact', 'big')], [1, 4, 2, 1, 1, 1])
        first, _ = flow_report.weighted({'in': 10, 'cw': 0, 'cr': 150_000, 'out': 5}, 'model-a')
        third, _ = flow_report.weighted({'in': 10, 'cw': 0, 'cr': 30_000, 'out': 5}, 'model-a')
        self.assertAlmostEqual(cell['wait_cost'], first + third)

    def test_a_session_that_only_reads_a_goal_file_is_not_a_goal_session(self):
        sink, entry = self.sink(), {}
        quoted = user_line('Result of calling the Read tool: 1\tLoad the bead-cycle skill in survey mode.')
        flow_report.parse_claude([quoted] * flow_report.GOAL_PROMPT_LINES, 's2', False, entry, sink)
        self.assertEqual(self.state['sessions']['s2']['mode'], 'other')

    def test_an_unanswered_question_stays_on_the_session_until_the_next_message(self):
        sink, entry = self.sink(), {}
        flow_report.parse_claude([claude_line('m1', '2026-12-08T20:00:00Z', tool='AskUserQuestion')], 's1', False, entry, sink)
        self.assertEqual(self.state['sessions']['s1']['question'], '2026-12-08T20:00:00Z')
        flow_report.parse_claude([claude_line('m2', '2026-12-08T20:30:00Z')], 's1', False, entry, sink)
        self.assertIsNone(self.state['sessions']['s1']['question'])

    def test_codex_token_events_add_the_difference_of_running_totals(self):
        sink, entry = self.sink(), {}
        def event(stamp, total_in, cached, out):
            usage = {'input_tokens': total_in, 'cached_input_tokens': cached, 'output_tokens': out}
            return json.dumps({'timestamp': stamp, 'type': 'event_msg',
                               'payload': {'type': 'token_count', 'info': {'total_token_usage': usage}}}).encode() + b'\n'
        meta = json.dumps({'type': 'session_meta', 'payload': {'cwd': str(flow_report.MAIN)}}).encode() + b'\n'
        lines = [meta, event('2026-12-08T20:00:00Z', 100, 40, 10), event('2026-12-08T20:01:00Z', 250, 140, 30)]
        flow_report.parse_codex(lines, 'c1', entry, sink)
        cell = self.state['days'][flow_report.local_day('2026-12-08T20:00:00Z')]['other']
        self.assertEqual([cell[kind] for kind in flow_report.KINDS], [110, 0, 140, 30])

    def test_a_codex_session_in_another_directory_is_skipped(self):
        sink, entry = self.sink(), {}
        meta = json.dumps({'type': 'session_meta', 'payload': {'cwd': '/somewhere/else'}}).encode() + b'\n'
        flow_report.parse_codex([meta, b'{"payload":{"type":"token_count"}}\n'], 'c2', entry, sink)
        self.assertTrue(entry['skip'])
        self.assertEqual(self.state['days'], {})

    def test_only_complete_new_lines_are_read(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 't.jsonl'
            path.write_bytes(b'one\ntwo\npart')
            entry = {}
            self.assertEqual(list(flow_report.new_lines(path, entry)), [b'one\n', b'two\n'])
            path.write_bytes(b'one\ntwo\npartial\n')
            self.assertEqual(list(flow_report.new_lines(path, entry)), [b'partial\n'])


class Flags(unittest.TestCase):
    def test_polling_and_a_long_wait_for_an_answer_are_flagged(self):
        now = 1797030000.0
        hour = flow_report.datetime.fromtimestamp(now - 3600).strftime('%Y-%m-%dT%H')
        asked = flow_report.datetime.fromtimestamp(now - 1800, flow_report.timezone.utc).isoformat()
        state = {'sessions': {'abcdefgh1': {'mode': 'survey', 'question': asked}},
                 'hours': {'abcdefgh1': {hour: [1000, flow_report.POLLS_PER_HOUR + 1, 0]}}}
        keys = {item['key'] for item in flow_report.session_flags(state, now)}
        self.assertEqual(keys, {'polling:abcdefgh', 'question:abcdefgh'})

    def test_only_a_gate_script_that_a_command_runs_counts_as_a_poll(self):
        for text, polls in (('python3 scripts/next_batch.py --mode implement', True),
                            ('cd /repo && python3 /repo/scripts/host_capacity.py status', True),
                            ('python3 scripts/test_next_batch.py', False),
                            ('grep -n candidates scripts/next_batch.py', False)):
            self.assertEqual(bool(flow_report.POLL.search(text)), polls, text)

    def test_a_session_spins_only_with_tokens_in_every_hour_and_no_progress(self):
        now = 1797030000.0
        hours = [flow_report.datetime.fromtimestamp(now - 3600 * back).strftime('%Y-%m-%dT%H')
                 for back in range(1, flow_report.SPIN_HOURS + 1)]
        cells = {hour: [flow_report.SPIN_COST, 0, 0] for hour in hours}
        state = {'sessions': {'s': {'mode': 'implement'}}, 'hours': {'s': cells}}
        self.assertEqual([item['key'] for item in flow_report.session_flags(state, now)], ['spinning:s'])
        cells[hours[2]][2] = 1
        self.assertEqual(flow_report.session_flags(state, now), [])


class WorkerFlags(unittest.TestCase):
    NOW = 1765425600.0  # 2026-12-11 04:00 UTC

    def test_wait_turns_and_a_build_queue_are_flagged_above_their_thresholds(self):
        day = flow_report.local_day(self.NOW)
        state = {'days': {day: {'implement': {'sub': 1000, 'wait_cost': 300, 'wait_n': 40, 'moved': 9, 'big': 2}}}}
        timing = {day: {'builds': 12, 'build_wait_s': 3000, 'build_s': 4000, 'one_job': 3}}
        keys = [item['key'] for item in flow_report.worker_flags(state, self.NOW, timing)]
        self.assertEqual(keys, ['worker-waits', 'build-queue'])
        state = {'days': {day: {'implement': {'sub': 1000, 'wait_cost': 150, 'wait_n': 40}}}}
        timing = {day: {'builds': 12, 'build_wait_s': 600, 'build_s': 4000}}
        self.assertEqual(flow_report.worker_flags(state, self.NOW, timing), [])

    def test_a_bead_with_three_workers_in_a_day_is_flagged(self):
        day = flow_report.local_day(self.NOW)
        agents = {str(index): {'day': day, 'ids': ids} for index, ids in enumerate(
            (['w7r7.82'], ['w7r7.82', 'zqlo.28'], ['w7r7.82'], ['zqlo.28']))}
        agents['old'] = {'day': '2026-01-01', 'ids': ['zqlo.28']}
        found = flow_report.worker_flags({'agents': agents}, self.NOW, {})
        self.assertEqual([item['key'] for item in found], ['repeat-dispatch'])
        self.assertIn('w7r7.82 (3)', found[0]['text'])
        self.assertNotIn('zqlo.28', found[0]['text'])

    def test_the_build_log_sums_per_day_and_counts_one_job_builds(self):
        with tempfile.TemporaryDirectory() as folder:
            rows = [{'at': self.NOW, 'waited_s': 100.4, 'ran_s': 50, 'jobs': '1'}, {'at': self.NOW, 'waited_s': 0, 'ran_s': 20, 'jobs': '5'},
                    {'at': self.NOW, 'ran_s': 5}]
            Path(folder, 'build-times.jsonl').write_text(''.join(json.dumps(row) + '\n' for row in rows) + 'not json\n')
            days = flow_report.build_days(folder)
        self.assertEqual(days[flow_report.local_day(self.NOW)], {'builds': 3, 'build_wait_s': 100, 'build_s': 75, 'one_job': 1, 'cold_builds': 0, 'cold_miss_s': 0})

    def test_only_another_host_with_a_live_session_and_old_data_is_stale(self):
        hosts = {flow_report.HOST: {'updated': 0}, 'mini.lan': {'updated': self.NOW - 3600},
                 'idle.lan': {'updated': self.NOW - 3600}, 'fresh.lan': {'updated': self.NOW - 60}}
        sessions = [('implement', flow_report.HOST), ('implement', 'mini.lan'), ('implement', 'fresh.lan')]
        self.assertEqual([item['key'] for item in flow_report.stale_flags(hosts, sessions, self.NOW)], ['stale-flow:mini.lan'])
        self.assertEqual(flow_report.stale_flags(hosts, None, self.NOW), [])


class Trial(unittest.TestCase):
    TRIAL = {'name': 't', 'start': '2026-12-12', 'end': '2026-12-15',
             'baseline': {'fixed_rows_per_day': 45.2, 'regressed_rows_per_day': 2.2, 'tokens_per_fixed_row': 4_000_000},
             'rules': {'implement_per_host': 2, 'survey_total': 1, 'survey_requires_due': True}, 'verdict': None}

    def status(self, days, today):
        now = flow_report.datetime.fromisoformat(today + 'T12:00:00').timestamp()
        with mock.patch.object(flow_report, 'trial_file', return_value=self.TRIAL):
            return flow_report.trial_status({'days': days}, now)

    def day(self, name, fixed, regressed=0, tokens=100_000_000):
        return {'day': name, 'fixed': fixed, 'regressed': regressed, 'weighted_total': tokens}

    def test_the_running_verdict_uses_only_complete_trial_days(self):
        days = [self.day('2026-12-11', 500), self.day('2026-12-12', 50), self.day('2026-12-13', 60), self.day('2026-12-14', 1)]
        status = self.status(days, '2026-12-14')
        self.assertEqual((status['day'], status['length'], status['final']), (3, 3, False))
        self.assertEqual(status['stats']['fixed_rows_per_day'], 55.0)
        self.assertEqual(status['decision'], 'keep')

    def test_one_failed_rule_reverts_and_the_verdict_is_final_at_the_end_date(self):
        days = [self.day('2026-12-12', 50, 9), self.day('2026-12-13', 60), self.day('2026-12-14', 70)]
        status = self.status(days, '2026-12-15')
        self.assertTrue(status['final'])
        self.assertEqual(status['decision'], 'revert')
        self.assertEqual([rule['pass'] for rule in status['rules']], [True, False, True])

    def token_status(self, tokens):
        trial = dict(self.TRIAL, baseline={**self.TRIAL['baseline'], 'tokens_per_fixed_row_max': 6_000_000, 'new_rows_per_day': 500})
        days = [self.day('2026-12-12', 50, 0, tokens * 50)]
        with mock.patch.object(flow_report, 'trial_file', return_value=trial):
            return flow_report.trial_status({'days': days}, flow_report.datetime.fromisoformat('2026-12-13T12:00:00').timestamp())

    def test_a_token_cost_inside_the_baseline_daily_range_is_inconclusive_and_keeps(self):
        self.assertEqual(self.token_status(3_000_000)['decision'], 'keep')
        status = self.token_status(5_000_000)
        self.assertEqual(status['decision'], 'keep (token cost inconclusive)')
        self.assertEqual([flow_report.rule_state(rule) for rule in status['rules']], ['pass', 'pass', 'inconclusive'])
        text = '\n'.join(flow_report.verdict_lines({'trial': status}, check_gates=False)[0])
        self.assertIn('inconclusive', text)
        self.assertIn('new rows recorded per day: 0.0 (baseline 500)', text)
        status = self.token_status(7_000_000)
        self.assertEqual(status['decision'], 'revert')
        self.assertEqual(flow_report.rule_state(status['rules'][2]), 'FAIL')

    def test_the_window_reports_the_daily_token_range_and_new_rows(self):
        days = [dict(self.day('2026-12-05', 10, 0, 30_000_000), born_matched=5, born_open=95),
                dict(self.day('2026-12-06', 10, 0, 70_000_000), born_matched=0, born_open=0)]
        stats = flow_report.window_stats(days, '2026-12-05', '2026-12-07')
        self.assertEqual((stats['tokens_per_fixed_row_min'], stats['tokens_per_fixed_row_max'], stats['new_rows_per_day']),
                         (3_000_000, 7_000_000, 50.0))

    def test_recorded_changes_split_the_days_into_segments(self):
        trial = dict(self.TRIAL, changes=[{'date': '2026-12-13', 'change': 'niced builds'}, {'date': '2026-12-01', 'change': 'old'}])
        days = [self.day('2026-12-12', 40), self.day('2026-12-13', 60), self.day('2026-12-14', 80), self.day('2026-12-15', 1)]
        with mock.patch.object(flow_report, 'trial_file', return_value=trial):
            status = flow_report.trial_status({'days': days}, flow_report.datetime.fromisoformat('2026-12-15T12:00:00').timestamp())
        self.assertEqual([(s['from'], s['change'], s['stats']['fixed_rows_per_day']) for s in status['segments']],
                         [('2026-12-12', 'trial start', 40.0), ('2026-12-13', 'niced builds', 70.0)])
        lines, _ = flow_report.verdict_lines({'trial': status}, check_gates=False)
        self.assertIn('from 2026-12-13 (niced builds): 0.0 settled/day', '\n'.join(lines))

    def test_the_window_reports_settled_rows_closed_beads_and_what_is_left(self):
        days = [dict(self.day('2026-12-05', 1, 0, 30_000_000), settled=10, closed=4, unsettled=90),
                dict(self.day('2026-12-06', 0, 0, 30_000_000), settled=20, closed=None, unsettled=75)]
        stats = flow_report.window_stats(days, '2026-12-05', '2026-12-07')
        self.assertEqual((stats['settled_rows_per_day'], stats['closed_beads_per_day'], stats['tokens_per_settled_row'],
                          stats['unsettled_rows']), (15.0, 2.0, 2_000_000, 75))

    def test_a_rule_without_a_value_leaves_the_verdict_undecided(self):
        status = self.status([self.day('2026-12-12', 50, 0, 0)], '2026-12-15')
        self.assertTrue(status['decision'].startswith('undecided'))


class SlotWait(unittest.TestCase):
    NOW = 1_800_000_000

    def flags(self, cell):
        day = flow_report.local_day(self.NOW)
        with mock.patch.object(flow_report, 'session_flags', return_value=[]), \
                mock.patch.object(flow_report, 'worker_flags', return_value=[]), \
                mock.patch.object(flow_report, 'git', return_value=''):
            return [f for f in flow_report.host_flags({}, self.NOW, {day: cell}) if f['key'] == 'slot-wait']

    def test_capacity_wait_with_no_trial_time_is_unmeasured_not_a_hundred_percent(self):
        cell = {'trial_s': 0, 'admit_s': 6900, 'timeouts': 0}
        self.assertEqual(self.flags(cell), [])
        self.assertTrue(flow_report.share_text(cell).startswith('unmeasured: no paired-trial time'))
        self.assertTrue(flow_report.share_text(None).startswith('unmeasured:'))

    def test_a_measured_share_above_the_threshold_still_flags(self):
        found = self.flags({'trial_s': 600, 'admit_s': 3000, 'timeouts': 0})
        self.assertEqual(len(found), 1)
        self.assertIn('83%', found[0]['text'])

    def test_timeouts_flag_without_a_ratio_when_the_base_is_missing(self):
        found = self.flags({'trial_s': 0, 'admit_s': 30, 'timeouts': 2})
        self.assertIn('unmeasured', found[0]['text'])

    def test_calls_and_scripts_both_count_as_trial_time_and_strays_migrate_once(self):
        with tempfile.TemporaryDirectory() as tmp:
            main, trees = Path(tmp) / 'main', Path(tmp) / 'trees'
            stray = trees / 'agent-1' / 'build' / 'trial-timing'
            stray.mkdir(parents=True)
            at = self.NOW
            rows = [{'at': at, 'phase': 'call', 'seconds': 5}, {'at': at, 'phase': 'script', 'seconds': 7},
                    {'at': at, 'phase': 'admit', 'seconds': 3}]
            (stray / '2027-01-15.jsonl').write_text(''.join(json.dumps(row) + '\n' for row in rows))
            import trial_timing
            self.assertEqual(trial_timing.migrate_strays(main, trees), 3)
            self.assertEqual(trial_timing.migrate_strays(main, trees), 0)
            cell = flow_report.timing_days(main)[flow_report.local_day(at)]
            self.assertEqual((cell['trial_s'], cell['admit_s']), (12.0, 3.0))


class Gate(unittest.TestCase):
    TRIAL = Trial.TRIAL

    def reasons(self, mode, today='2026-12-13', sessions=(), due=True, trial=None):
        return goal_gate.refusals(mode, trial or self.TRIAL, today, list(sessions), 'host-a', due=lambda: (due, 'block'))

    def test_a_survey_session_starts_only_while_a_trigger_holds(self):
        self.assertEqual(self.reasons('survey', due=True), [])
        self.assertIn('No gate needs a survey run', self.reasons('survey', due=False)[0])

    def test_caps_count_live_sessions_per_host_and_in_total(self):
        two = [('implement', 'host-a'), ('implement', 'host-a'), ('implement', 'host-b')]
        self.assertIn('cap is 2 per host', self.reasons('implement', sessions=two)[0])
        self.assertEqual(self.reasons('implement', sessions=two[1:]), [])
        self.assertIn('cap is 1 in total', self.reasons('survey', sessions=[('survey', 'host-b')])[0])

    def test_after_the_end_date_nothing_starts_until_a_verdict_is_recorded(self):
        self.assertIn('no recorded verdict', self.reasons('implement', today='2026-12-15')[0])
        decided = {**self.TRIAL, 'verdict': {'decision': 'revert', 'rules': {'implement_per_host': 1, 'survey_per_host': 1}}}
        self.assertEqual(self.reasons('implement', today='2026-12-16', trial=decided), [])
        self.assertEqual(self.reasons('survey', today='2026-12-16', trial=decided, due=False), [])
        self.assertIn('cap is 1 per host',
                      self.reasons('implement', today='2026-12-16', trial=decided, sessions=[('implement', 'host-a')])[0])

    def test_without_a_trial_file_every_start_is_allowed(self):
        self.assertEqual(goal_gate.refusals('survey', None, '2026-12-13', [], 'host-a'), [])



class FrictionTest(unittest.TestCase):
    def test_notes_are_listed_since_the_review_and_raise_a_flag(self):
        import friction
        with tempfile.TemporaryDirectory() as scratch, mock.patch.dict(
                'os.environ', {'KULUU_FLOW_DIR': scratch, 'KULUU_FLOW_PEERS': '', 'BEADS_ACTOR': 'implement-x-w1'}):
            friction.main(['add', 'cargo test waited 40 min for a build slot', '--kind', 'build', '--cost', '40 min'])
            self.assertEqual(friction.recent_count(), {'build': 1})
            note = friction.notes()[0]
            self.assertEqual((note['actor'], note['cost'], note['kind']), ('implement-x-w1', '40 min', 'build'))
            self.assertIn('[40 min]', '\n'.join(friction.show(friction.notes())))
            friction.main(['reviewed'])
            self.assertEqual(friction.notes(friction.last_review()), [])
            self.assertEqual(len(friction.notes()), 1)

class Buckets(unittest.TestCase):
    def meta(self, scratch, name, description, extra=None):
        path = Path(scratch) / f'{name}.jsonl'
        path.with_suffix('.meta.json').write_text(json.dumps({'description': description, **(extra or {})}))
        return path

    def worker(self, state, session, name, description, lines, extra=None):
        with tempfile.TemporaryDirectory() as scratch:
            entry = {}
            flow_report.worker_meta(self.meta(scratch, name, description, extra), entry)
        flow_report.parse_claude(lines, session, True, entry, flow_report.Sink(state))
        return entry

    def test_the_tag_that_starts_the_description_sets_the_bucket_and_bead_ids(self):
        state = {}
        entry = self.worker(state, 's1', 'agent-a', '[Deep] implement kuluu-next-f6s0.30.9 and fk50.61 view',
                            [claude_line('m1', '2026-12-10T20:00:00Z', (1, 0, 10, 1))])
        self.assertEqual((entry['bucket'], entry['ids']), ('deep', ['f6s0.30.9', 'fk50.61']))
        other = self.worker(state, 's1', 'agent-b', 'reap stopped workers [light]', [])
        self.assertEqual((other['bucket'], other['ids']), ('untagged', []))
        cell = state['buckets']['2026-12-10']['deep']
        self.assertEqual((cell['workers'], cell['turns']), (1, 1))

    def test_a_no_build_worker_fills_its_own_cell_and_is_flagged_when_it_compiles(self):
        state = {}
        entry = self.worker(state, 's1', 'agent-n', '[standard] no-build: repair Bead abcd.1',
                            [claude_line('n1', '2026-12-10T20:00:00Z', (1, 0, 10, 1))])
        self.worker(state, 's1', 'agent-b', '[standard] build abcd.2', [claude_line('b1', '2026-12-10T20:00:00Z', (1, 0, 10, 1))])
        cells = state['buckets']['2026-12-10']
        self.assertTrue(entry['nobuild'])
        self.assertEqual((cells['standard']['workers'], cells['no-build']['workers']), (1, 1))
        at = 1796933100.0  # 2026-12-10T20:05:00Z
        actors = {'n': {'actor': 'implement-1-w1'}, 'b': {'actor': 'implement-1-w2'}}
        with tempfile.TemporaryDirectory() as folder:
            rows = [{'at': at, 'actor': 'implement-1-w1', 'waited_s': 60, 'ran_s': 120}, {'at': at, 'actor': 'implement-1-w2', 'ran_s': 9}]
            Path(folder, 'build-times.jsonl').write_text(''.join(json.dumps(row) + '\n' for row in rows))
            found = flow_report.no_build_compilations(state, flow_report.local_day(at), folder, actors)
        self.assertEqual(found, {'implement-1-w1': [1, 180.0]})

    def test_researchers_and_no_build_workers_leave_the_bucket_rates(self):
        state = {}
        day = '2026-12-10T20:00:00Z'
        notes = [claude_line('r1', day, (1, 0, 10, 1), command='bd update abcd.1 --append-notes "found"'),
                 tool_result('2026-12-10T20:00:01Z', 'Updated', 'tu-r1'),
                 claude_line('r2', '2026-12-10T20:01:00Z', (1, 0, 10, 1), command='bd update abcd.1 --notes x'),
                 tool_result('2026-12-10T20:01:01Z', 'Error', 'tu-r2', error=True)]
        self.worker(state, 's1', 'agent-r', '[deep] research abcd.1', notes, {'agentType': 'reference-researcher'})
        self.worker(state, 's1', 'agent-n', '[standard] no-build: fix abcd.2', [claude_line('n1', day, (1, 0, 10, 1))])
        self.worker(state, 's1', 'agent-w', '[deep] fix abcd.3', [
            claude_line('w1', day, (1, 0, 10, 1), command='bd update abcd.3 --append-notes "x"'),
            tool_result('2026-12-10T20:00:01Z', 'Updated', 'tu-w1')])
        cells = state['buckets']['2026-12-10']
        self.assertEqual((cells['deep']['workers'], cells['deep'].get('noted', 0), cells['deep'].get('either', 0)), (1, 0, 0))
        self.assertNotIn('standard', cells)
        self.assertEqual([cells['researcher'][key] for key in ('workers', 'noted', 'either')], [1, 1, 1])
        self.assertEqual((cells['no-build']['workers'], cells['no-build'].get('noted', 0)), (1, 0))
        self.assertGreater(cells['researcher']['cost'], 0)
        days = flow_report.bucket_days(state)['2026-12-10']
        self.assertEqual(days['deep'].get('escalated', 0), 0)

    def test_stored_days_without_the_new_fields_still_load(self):
        state = {'buckets': {'2026-12-01': {'deep': {'workers': 2, 'landed': 1, 'either': 1}}},
                 'agents': {'a': {'session': 's', 'bucket': 'deep', 'ids': [], 'at': 1.0, 'day': '2026-12-01'}}}
        self.assertEqual(flow_report.bucket_days(state)['2026-12-01']['deep']['workers'], 2)

    def test_a_commit_or_close_counts_only_when_its_result_succeeds(self):
        state = {}
        lines = [claude_line('c1', '2026-12-10T20:00:00Z', (1, 0, 10, 1), command='git commit -q -m x'),
                 tool_result('2026-12-10T20:00:01Z', 'nothing to commit, working tree clean', 'tu-c1'),
                 claude_line('c2', '2026-12-10T20:01:00Z', (1, 0, 10, 1), command='git commit -q -m y'),
                 tool_result('2026-12-10T20:01:01Z', '', 'tu-c2'),
                 claude_line('c3', '2026-12-10T20:02:00Z', (1, 0, 10, 1), command='bd close kuluu-next-abcd'),
                 tool_result('2026-12-10T20:02:01Z', 'Error: no such issue', 'tu-c3', error=True),
                 claude_line('c4', '2026-12-10T20:03:00Z', (1, 0, 10, 1), command='bd close kuluu-next-abcd'),
                 tool_result('2026-12-10T20:03:01Z', '\u2713 Closed kuluu-next-abcd', 'tu-c4'),
                 claude_line('c5', '2026-12-10T20:04:00Z', (1, 0, 10, 1), command='git commit -q -m z'),
                 tool_result('2026-12-10T20:04:01Z', '', 'tu-c5')]
        self.worker(state, 's1', 'agent-a', '[standard] work abcd.1', lines)
        self.worker(state, 's1', 'agent-b', '[standard] idle abcd.2', [claude_line('d1', '2026-12-10T21:00:00Z', (1, 0, 10, 1))])
        cell = state['buckets']['2026-12-10']['standard']
        self.assertEqual([cell[key] for key in ('workers', 'landed', 'closed', 'either')], [2, 1, 1, 1])

    def test_a_later_higher_bucket_worker_on_the_same_bead_marks_the_earlier_one_escalated(self):
        state = {}
        line = [claude_line('m1', '2026-12-10T20:00:00Z', (1, 0, 10, 1))]
        later = [claude_line('m2', '2026-12-10T22:00:00Z', (1, 0, 10, 1))]
        self.worker(state, 's1', 'agent-a', '[standard] fix zqlo.3.10', line)
        self.worker(state, 's1', 'agent-b', '[deep] fix kuluu-next-zqlo.3.10', later)
        self.worker(state, 's2', 'agent-c', '[light] fix zqlo.3.10', line)
        self.worker(state, 's1', 'agent-d', '[light] fix zqlo.3.10 again', [claude_line('m3', '2026-12-10T23:00:00Z', (1, 0, 10, 1))])
        days = flow_report.bucket_days(state)['2026-12-10']
        self.assertEqual({name: cell.get('escalated', 0) for name, cell in days.items()},
                         {'standard': 1, 'deep': 0, 'light': 0})


class TimingWiring(unittest.TestCase):
    def test_timing_days_migrates_strays_from_linked_worktrees_once(self):
        main = Path(tempfile.mkdtemp())
        stray = main / '.claude' / 'worktrees' / 'wt' / 'build' / 'trial-timing'
        stray.mkdir(parents=True)
        (stray / '2026-01-01.jsonl').write_text('{"at": 1767225600, "phase": "script", "seconds": 30}\n')
        with mock.patch.object(flow_report, 'MAIN', main):
            first = flow_report.timing_days()
            second = flow_report.timing_days()
        self.assertEqual(sum(cell['trial_s'] for cell in first.values()), 30)
        self.assertEqual(first, second)

    def test_a_failed_migration_prints_a_notice_and_still_reports(self):
        main = Path(tempfile.mkdtemp())
        with mock.patch.object(flow_report, 'MAIN', main), \
                mock.patch('trial_timing.migrate_strays', side_effect=RuntimeError('boom')), \
                mock.patch('sys.stderr') as err:
            self.assertEqual(flow_report.timing_days(), {})
        self.assertIn('boom', ''.join(call.args[0] for call in err.write.call_args_list))


class ColdBuildCache(unittest.TestCase):
    NOW = 1797030000.0

    def days(self, rows):
        directory = Path(tempfile.mkdtemp())
        (directory / 'build-times.jsonl').write_text(''.join(json.dumps({'at': self.NOW, **row}) + '\n' for row in rows))
        return flow_report.build_days(directory)

    def test_only_fresh_low_hit_builds_with_enough_crates_count(self):
        cold = {'fresh_target': True, 'cache_hits': 3, 'cache_misses': 30, 'cache_hit_rate': 0.09, 'cache_miss_compile_s': 120}
        day = self.days([cold, {**cold, 'cache_miss_compile_s': 60},
                         {**cold, 'fresh_target': False}, {**cold, 'cache_hits': 1, 'cache_misses': 5},
                         {**cold, 'cache_hit_rate': 0.9}, {**cold, 'cache_hit_rate': None}, {'ran_s': 5}])
        cell = day[flow_report.local_day(self.NOW)]
        self.assertEqual((cell['builds'], cell['cold_builds'], cell['cold_miss_s']), (7, 2, 180))

    def test_the_flag_reports_count_and_miss_time(self):
        cell = {'cold_builds': 2, 'cold_miss_s': 180}
        flags = flow_report.worker_flags({}, self.NOW, {flow_report.local_day(self.NOW): cell})
        self.assertEqual([item['key'] for item in flags], ['cold-build-cache'])
        self.assertIn('2 compilations', flags[0]['text'])
        self.assertIn('3 min', flags[0]['text'])


class Servers(unittest.TestCase):
    def test_auth_ports_name_the_shared_lock_and_local_servers(self):
        self.assertEqual([flow_report.server_class(port) for port in ('58431', 59431, 57431, '57501', 57511, 57435, None)],
                         ['shared', 'lock', 'local', 'local', 'other', 'other', 'other'])

    def test_holds_are_clipped_to_the_window_and_an_open_hold_runs_to_its_end(self):
        servers = [
            {'at': 0, 'host': 'a.lan', 'event': 'start', 'project': 'xi-local', 'start_s': 60},      # before the window
            {'at': 5400, 'host': 'a.lan', 'event': 'stop', 'project': 'xi-local', 'idle_s': 1800},
            {'at': 4500, 'host': 'a.lan', 'event': 'start', 'project': 'xi-local-1', 'start_s': 120, 'why': 'weather',
             'zones': 'full'},
            {'at': 9000, 'host': 'b.lan', 'event': 'start', 'project': 'xi-local', 'start_s': 30, 'why': 'zone-busy', 'zones': 'lazy'}]
        stats = flow_report.server_stats(3600, 10800, servers, [])
        self.assertEqual(stats['hosts']['a'], {'stack_h': 2.25, 'idle_h': 0.5, 'start_min': 2.0, 'holds': 1, 'peak': 2,
                                               'mean': 1.12})
        self.assertEqual(stats['hosts']['b']['stack_h'], 0.5)
        self.assertEqual(stats['reasons'], {'weather': 1, 'zone-busy': 1})
        self.assertEqual(stats['zones'], {'full': 1, 'lazy': 1})
        self.assertIn('; zones: full 1, lazy 1;', flow_report.servers_text(stats))

    def test_an_actor_counts_once_and_as_local_when_any_launch_used_a_local_stack(self):
        launches = [{'at': 10, 'actor': 'w1', 'server': 'shared'}, {'at': 11, 'actor': 'w1', 'server': 'shared'},
                    {'at': 12, 'actor': 'w2', 'server': 'shared'}, {'at': 13, 'actor': 'w2', 'server': 'local'},
                    {'at': 14, 'actor': None, 'server': 'local'}, {'at': 99, 'actor': 'w3', 'server': 'local'}]
        stats = flow_report.server_stats(0, 50, [], launches)
        self.assertEqual(stats['actors'], {'shared': 1, 'local': 1})
        line = flow_report.servers_text(stats)
        self.assertIn('no local stacks', line)
        self.assertIn('actors that launched a client (2): shared 50%, local 50%', line)

    def test_a_launch_record_carries_the_server_class_and_the_actor(self):
        with tempfile.TemporaryDirectory() as flow, mock.patch.dict(os.environ, {'KULUU_FLOW_DIR': flow, 'BEADS_ACTOR': 'w9'}):
            flow_report.log_launch('kuluu', '57441', fps=15)
            (record,) = flow_report.flow_events(flow_report.CLIENT_LAUNCHES)[:1]
        self.assertEqual((record['side'], record['server'], record['actor'], record['fps']), ('kuluu', 'local', 'w9', 15))


class Probe(unittest.TestCase):
    NOW = 1_800_000_000

    def series(self, *samples):
        return [{'at': self.NOW - age, 'seconds': seconds, 'ok': seconds is not None, 'load1': 1.0}
                for age, seconds in samples]

    def test_a_day_median_above_three_seconds_is_flagged(self):
        slow = self.series((100, 4.0), (3000, 5.0), (5000, 0.5))
        self.assertEqual([item['key'] for item in flow_report.probe_flags(slow, self.NOW)], ['bd-latency'])
        quick = self.series((100, 3.0), (3000, 2.0), (5000, 9.0))
        self.assertEqual(flow_report.probe_flags(quick, self.NOW), [])
        self.assertEqual(flow_report.probe_flags([], self.NOW), [])

    def test_a_timeout_flags_for_six_hours_and_old_probes_leave_the_median(self):
        recent = self.series((3600, None), (100, 0.4))
        self.assertEqual([item['key'] for item in flow_report.probe_flags(recent, self.NOW)], ['bd-timeout'])
        old = self.series((7 * 3600, None), (100, 0.4), (2 * 86400, 30.0))
        self.assertEqual(flow_report.probe_flags(old, self.NOW), [])
        self.assertEqual(flow_report.probe_stats(old, self.NOW)['median'], 0.4)

    def test_a_failed_read_flags_like_a_timeout_and_leaves_the_median(self):
        failed = self.series((100, 0.4)) + [{'at': self.NOW - 50, 'seconds': 0.01, 'ok': False, 'load1': 1.0}]
        self.assertEqual([item['key'] for item in flow_report.probe_flags(failed, self.NOW)], ['bd-timeout'])
        self.assertEqual(flow_report.probe_stats(failed, self.NOW)['median'], 0.4)

    def test_a_probe_that_cannot_run_is_recorded_as_a_timeout_or_skipped_and_never_raises(self):
        state = {}
        with mock.patch.object(flow_report.subprocess, 'run', side_effect=flow_report.subprocess.TimeoutExpired('bd', 20)):
            flow_report.record_probe(state, self.NOW)
        self.assertIsNone(state['probes'][0]['seconds'])
        with mock.patch.object(flow_report.subprocess, 'run', side_effect=FileNotFoundError):
            flow_report.record_probe(state, self.NOW + 1)
        with mock.patch.object(flow_report, 'probe_beads', side_effect=RuntimeError):
            flow_report.record_probe(state, self.NOW + 2)
        self.assertEqual(len(state['probes']), 1)



class PeerDataTest(unittest.TestCase):
    def test_flags_of_an_earlier_day_are_left_out(self):
        now = flow_report.datetime(2027, 1, 15, 12).timestamp()  # local noon, so ten minutes earlier is the same day
        hosts = {'a': {'updated': now - 600, 'flags': [{'key': 'fresh'}]},
                 'b': {'updated': now - 3 * 86400, 'flags': [{'key': 'old'}]}}
        self.assertEqual([item['key'] for item in flow_report.current_flags(hosts, now)], ['fresh'])

    def test_a_directory_with_two_hostnames_counts_only_its_newest_file(self):
        with tempfile.TemporaryDirectory() as scratch:
            for name, updated in (('old.lan', 100), ('new.local', 200)):
                (Path(scratch) / f'{name}.json').write_text(json.dumps({'host': name, 'updated': updated, 'days': {}}))
            peer = Path(scratch) / 'peers' / 'mini'
            peer.mkdir(parents=True)
            (peer / 'mini.lan.json').write_text(json.dumps({'host': 'mini.lan', 'updated': 50, 'days': {}}))
            with mock.patch.dict('os.environ', {'KULUU_FLOW_DIR': scratch, 'KULUU_FLOW_PEERS': ''}):
                self.assertEqual(sorted(flow_report.host_files()), ['mini.lan', 'new.local'])

    def test_peer_dirs_include_ssh_copies(self):
        with tempfile.TemporaryDirectory() as scratch:
            (Path(scratch) / 'peers' / 'mini').mkdir(parents=True)
            with mock.patch.dict('os.environ', {'KULUU_FLOW_DIR': scratch, 'KULUU_FLOW_PEERS': ''}):
                self.assertEqual(flow_report.peer_dirs(), [Path(scratch) / 'peers' / 'mini'])
                self.assertEqual(flow_report.sync_peers(), [])

    def test_peer_dirs_skip_ssh_copies_while_every_peer_folder_is_readable(self):
        with tempfile.TemporaryDirectory() as scratch:
            own, peer, missing = Path(scratch) / 'own', Path(scratch) / 'peer', Path(scratch) / 'missing'
            (own / 'peers' / 'mini').mkdir(parents=True)
            peer.mkdir()
            with mock.patch.dict('os.environ', {'KULUU_FLOW_DIR': str(own), 'KULUU_FLOW_PEERS': str(peer)}):
                self.assertEqual(flow_report.peer_dirs(), [peer])
            peers = f'{peer}{flow_report.os.pathsep}{missing}'
            with mock.patch.dict('os.environ', {'KULUU_FLOW_DIR': str(own), 'KULUU_FLOW_PEERS': peers}):
                self.assertEqual(flow_report.peer_dirs(), [peer, own / 'peers' / 'mini'])

if __name__ == '__main__':
    unittest.main()
