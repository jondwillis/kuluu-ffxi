"""Offline checks for the launch focus watcher; no window or application is touched."""
import unittest
from unittest.mock import patch

import launch_focus


class Exited(Exception):
    pass


def run_watcher(fronts, platform='darwin', fork=0):
    with patch.object(launch_focus.sys, 'platform', platform), \
            patch.object(launch_focus, 'front_pid', side_effect=fronts), \
            patch.object(launch_focus.os, 'getpid', return_value=200), \
            patch.object(launch_focus.os, 'fork', return_value=fork) as forked, \
            patch.object(launch_focus.os, 'open', return_value=9), patch.object(launch_focus.os, 'dup2'), \
            patch.object(launch_focus.os, '_exit', side_effect=Exited), \
            patch.object(launch_focus.time, 'sleep'), \
            patch.object(launch_focus.subprocess, 'run') as run:
        try:
            launch_focus.keep_user_focus(seconds=0.05, interval=0)
        except Exited:
            pass
        return forked, run


class LaunchFocus(unittest.TestCase):
    def test_reactivates_previous_app_once_when_client_takes_focus(self):
        _, run = run_watcher([100, 100, 200, 200])
        run.assert_called_once()
        command = run.call_args.args[0]
        self.assertEqual(command[:3], ['osascript', '-l', 'JavaScript'])
        self.assertIn('runningApplicationWithProcessIdentifier(100)', command[-1])

    def test_leaves_focus_alone_when_client_never_takes_it(self):
        fronts = iter([100])
        _, run = run_watcher(lambda: next(fronts, 300))
        run.assert_not_called()

    def test_parent_returns_to_exec_without_waiting(self):
        forked, run = run_watcher([100], fork=4321)
        forked.assert_called_once()
        run.assert_not_called()

    def test_no_watcher_without_a_known_front_app_or_off_macos(self):
        for fronts, platform in (([None], 'darwin'), ([100], 'linux')):
            forked, run = run_watcher(fronts, platform=platform)
            forked.assert_not_called()
            run.assert_not_called()


if __name__ == '__main__':
    unittest.main()
