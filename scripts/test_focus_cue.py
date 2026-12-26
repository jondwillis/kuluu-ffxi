"""Offline checks for the focus lease and cue; no lease store, notification, or window is touched."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parent))
import focus_cue


class Fake:
    """A lease.py stand-in: `held` acquire results are consumed in order, then acquire succeeds."""

    def __init__(self, held=0, final=0):
        self.calls = []
        self.held = held
        self.final = final

    def __call__(self, argv):
        action = argv[2]
        self.calls.append(argv[2:])
        if action == 'acquire':
            if self.held:
                self.held -= 1
                return focus_cue.EXIT_HELD
            return self.final
        return 0


def run_hold(fake, body=lambda: None, idle=5.0, since_span=None, **kw):
    """Run one hold with a faked idle time. Returns (notifications, indicator flag files, menu-bar texts)."""
    clock = iter(range(0, 10000, 5))
    helper, texts = [], []

    def tick(_seconds):
        if helper:
            texts.append(Path(helper[0]).read_text())

    with tempfile.TemporaryDirectory() as temp, patch.object(focus_cue, 'notify') as notify, \
            patch.object(focus_cue, 'set_title'), patch.object(focus_cue, 'SPAN_END', Path(temp) / 'end'), \
            patch.object(focus_cue, 'idle_seconds', lambda: idle), \
            patch.object(focus_cue, 'since_last_span', lambda: since_span), patch.dict(os.environ, {}, clear=False):
        os.environ.pop(focus_cue.HELD_ENV, None)
        os.environ.pop(focus_cue.OFF_ENV, None)
        with focus_cue.hold('note', runner=fake, sleep=tick, clock=lambda: next(clock),
                            indicator=lambda flag: helper.append(flag), host='h', **kw):
            body()
        return [c.args[0] for c in notify.call_args_list], helper, texts


class FocusCue(unittest.TestCase):
    def test_acquire_then_release_in_order(self):
        fake = Fake()
        notices, helper, _ = run_hold(fake)
        self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'])
        self.assertEqual(fake.calls[0][1], 'focus:h')
        self.assertIn('--note', fake.calls[0])
        self.assertEqual(len(notices), 2)
        self.assertIn('Hands off in 10 s', notices[0])
        self.assertIn('Done', notices[1])
        self.assertEqual(len(helper), 1)
        self.assertFalse(os.path.exists(helper[0]), 'indicator flag file is removed on release')

    def test_release_runs_when_the_body_raises(self):
        fake = Fake()

        def boom():
            raise RuntimeError

        with self.assertRaises(RuntimeError):
            run_hold(fake, boom)
        self.assertEqual(fake.calls[-1][0], 'release')

    def test_queues_while_held(self):
        fake = Fake(held=3)
        run_hold(fake)
        self.assertEqual([c[0] for c in fake.calls], ['acquire'] * 4 + ['release'])

    def test_wait_timeout_raises_without_release(self):
        fake = Fake(held=10 ** 6)
        with self.assertRaises(focus_cue.FocusBusy):
            run_hold(fake, wait_timeout=20)
        self.assertNotIn('release', [c[0] for c in fake.calls])

    def test_unreachable_store_continues_without_the_lease(self):
        fake = Fake(final=4)
        ran = []
        notices, _, _ = run_hold(fake, lambda: ran.append(1))
        self.assertEqual(ran, [1])
        self.assertEqual([c[0] for c in fake.calls], ['acquire'])
        self.assertEqual(len(notices), 2)

    def test_no_notice_or_delay_when_nobody_used_the_machine_for_a_minute(self):
        notices, helper, texts = run_hold(Fake(), idle=61.0)
        self.assertEqual((notices, texts), ([], []))
        self.assertEqual(len(helper), 1, 'the menu bar still marks the span')

    def test_countdown_then_a_pause_comes_before_the_body(self):
        order = []
        _, _, texts = run_hold(Fake(), lambda: order.append('body'), idle=5.0)
        self.assertEqual(texts, [f'HANDS OFF IN {n}' for n in range(10, 0, -1)])
        _, _, texts = run_hold(Fake(), idle=0.1)
        self.assertEqual(texts[10:], ['HANDS OFF NOW'] * 40, 'a busy person delays the span for 20 s at most')

    def test_silent_hold_takes_the_lease_only(self):
        fake = Fake()
        notices, helper, texts = run_hold(fake, cue=False)
        self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'])
        self.assertEqual((notices, helper, texts), ([], [], []))

    def test_input_of_the_last_span_is_not_a_person(self):
        self.assertFalse(focus_cue.person_present(idle=8.0, since_span=8.2))
        self.assertTrue(focus_cue.person_present(idle=2.0, since_span=8.0))
        self.assertTrue(focus_cue.person_present(idle=2.0, since_span=None))
        self.assertTrue(focus_cue.person_present(idle=None, since_span=None))
        self.assertFalse(focus_cue.person_present(idle=60.0, since_span=None))

    def test_launch_hold_ends_when_the_window_is_in_front(self):
        fake = Fake()
        fronts = iter([1, 1, 42])
        with patch.object(focus_cue, 'notify'), patch.object(focus_cue, 'idle_seconds', lambda: 90.0), \
                patch.object(focus_cue, 'SPAN_END', Path(tempfile.gettempdir()) / 'kuluu-focus-test'), \
                patch.dict(os.environ, {}, clear=False):
            os.environ.pop(focus_cue.HELD_ENV, None)
            os.environ.pop(focus_cue.OFF_ENV, None)
            with focus_cue.LaunchHold('x', front=lambda: next(fronts), alive=lambda pid: True, sleep=lambda s: None,
                                      runner=fake, indicator=lambda flag: None, host='h') as launch:
                launch.opened(42)
                launch.watcher.join(5)
                self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'], 'released before the client exits')
        self.assertEqual(len(fake.calls), 2, 'the end of the block does not release twice')

    def test_nested_hold_does_nothing(self):
        fake = Fake()

        def inner():
            with focus_cue.hold('inner', runner=fake):
                pass

        run_hold(fake, inner)
        self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'])

    def test_input_span_inside_a_silent_hold_shows_the_cue_without_a_second_lease(self):
        fake = Fake()
        helper = []

        def inner():
            with focus_cue.hold('inner', runner=fake, sleep=lambda s: None, indicator=lambda flag: helper.append(flag)):
                self.assertEqual(os.environ[focus_cue.HELD_ENV], focus_cue.CUED)
            self.assertEqual(os.environ[focus_cue.HELD_ENV], focus_cue.SILENT)

        notices, _, _ = run_hold(fake, inner, cue=False)
        self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'])
        self.assertEqual((len(helper), len(notices)), (1, 2))

    def test_inherited_env_skips_the_lease(self):
        fake = Fake()
        with patch.dict(os.environ, {focus_cue.HELD_ENV: focus_cue.CUED}):
            with focus_cue.hold('x', runner=fake):
                pass
        self.assertEqual(fake.calls, [])

    def test_notification_command_escapes_quotes(self):
        command = focus_cue.notify_command('say "hi"\\', title='T')
        self.assertEqual(command[:2], ['osascript', '-e'])
        self.assertEqual(command[2], 'display notification "say \\"hi\\"\\\\" with title "T"')

    def test_title_sequence_and_resource(self):
        self.assertEqual(focus_cue.title_sequence('x'), '\033]0;x\007')
        self.assertEqual(focus_cue.resource('mini'), 'focus:mini')

    def test_lease_command_carries_ttl_and_note(self):
        command = focus_cue.lease_command('acquire', 'focus:h', '10m', 'bead')
        self.assertEqual(command[2:], ['acquire', 'focus:h', '--ttl', '10m', '--note', 'bead'])
        self.assertEqual(focus_cue.lease_command('release', 'focus:h')[2:], ['release', 'focus:h'])


if __name__ == '__main__':
    unittest.main()
