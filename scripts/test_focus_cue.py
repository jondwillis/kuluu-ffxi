"""Offline checks for the focus lease and cue; no lease store, notification, or window is touched."""
import os
from pathlib import Path
import sys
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


def run_hold(fake, body=lambda: None, **kw):
    clock = iter(range(0, 10000, 5))
    helper = []
    with patch.object(focus_cue, 'show_cue') as cue, patch.dict(os.environ, {}, clear=False):
        os.environ.pop(focus_cue.HELD_ENV, None)
        os.environ.pop(focus_cue.OFF_ENV, None)
        with focus_cue.hold('note', runner=fake, sleep=lambda s: None, clock=lambda: next(clock),
                            indicator=lambda flag: helper.append(flag), host='h', **kw):
            body()
        return cue, helper


class FocusCue(unittest.TestCase):
    def test_acquire_then_release_in_order(self):
        fake = Fake()
        cue, helper = run_hold(fake)
        self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'])
        self.assertEqual(fake.calls[0][1], 'focus:h')
        self.assertIn('--note', fake.calls[0])
        self.assertEqual([c.args[0] for c in cue.call_args_list], [True, False])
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

    def test_unreachable_store_continues_with_the_cue_only(self):
        fake = Fake(final=4)
        ran = []
        cue, _ = run_hold(fake, lambda: ran.append(1))
        self.assertEqual(ran, [1])
        self.assertEqual([c[0] for c in fake.calls], ['acquire'])
        self.assertEqual(cue.call_count, 2)

    def test_nested_hold_does_nothing(self):
        fake = Fake()

        def inner():
            with focus_cue.hold('inner', runner=fake):
                pass

        run_hold(fake, inner)
        self.assertEqual([c[0] for c in fake.calls], ['acquire', 'release'])

    def test_inherited_env_skips_the_lease(self):
        fake = Fake()
        with patch.dict(os.environ, {focus_cue.HELD_ENV: '1'}):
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
