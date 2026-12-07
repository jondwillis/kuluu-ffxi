#!/usr/bin/env python3
"""Hands-off cue and `focus:<host>` lease for spans that need keyboard focus or an unoccluded window.

A script wraps only its focus-sensitive span in `hold()`. The lease makes two such spans on one
host queue, so two pairs never fight for the foreground. While the lease is held, the host shows
a macOS notification on acquire and release, a menu-bar item, and a terminal title. The cue draws
nothing over a client window, so it never changes a captured frame.

Run any command under the lease: `python3 scripts/focus_cue.py hold --note BEAD -- COMMAND...`.
Set KULUU_FOCUS_LEASE=off to skip the lease and the cue (offline tests).
"""
import argparse
import contextlib
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
LEASE = ROOT / 'scripts/lease.py'
HELD_ENV = 'KULUU_FOCUS_HELD'
OFF_ENV = 'KULUU_FOCUS_LEASE'
TITLE_TAG_ENV = 'KULUU_TRIAL_TITLE_TAG'
TITLE_TAG = 'trial: hands off'
EXIT_HELD = 3
EXIT_BUSY = 75
POLL_SECONDS = 5.0
_depth = 0


class FocusBusy(Exception):
    """Another focus needer held the lease for the whole wait."""


def resource(host=None):
    return f'focus:{host or socket.gethostname().split(".")[0]}'


def notify_command(message, title='Kuluu trial'):
    """The osascript argv that posts one notification; quotes are escaped for AppleScript."""
    def quote(text):
        return '"' + text.replace('\\', '\\\\').replace('"', '\\"') + '"'
    return ['osascript', '-e', f'display notification {quote(message)} with title {quote(title)}']


def title_sequence(text):
    """The terminal escape that sets the window title to text; an empty text clears it."""
    return f'\033]0;{text}\007'


def lease_command(action, res, ttl='30m', note=''):
    command = [sys.executable, str(LEASE), action, res]
    if action in ('acquire', 'renew'):
        command += ['--ttl', ttl]
    if action == 'acquire' and note:
        command += ['--note', note]
    return command


def default_runner(argv):
    return subprocess.run(argv, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode


def spawn_indicator(flag):
    """Start the menu-bar helper; it exits when the flag file disappears. Returns the Popen or None."""
    if sys.platform != 'darwin':
        return None
    return subprocess.Popen([sys.executable, str(Path(__file__).resolve()), 'indicator', '--flag', str(flag),
                             '--parent', str(os.getpid())],
                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            start_new_session=True)


def run_indicator(flag, parent, poll=0.5):
    """Show a menu-bar item until the flag file is gone or the parent exits (needs pyobjc AppKit)."""
    try:
        from AppKit import (NSApplication, NSApplicationActivationPolicyAccessory, NSStatusBar,
                            NSVariableStatusItemLength)
        from Foundation import NSTimer
    except ImportError:
        return 1
    app = NSApplication.sharedApplication()
    app.setActivationPolicy_(NSApplicationActivationPolicyAccessory)
    item = NSStatusBar.systemStatusBar().statusItemWithLength_(NSVariableStatusItemLength)
    item.button().setTitle_('HANDS OFF')

    def alive(pid):
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False

    def tick(_timer):
        if not os.path.exists(flag) or not alive(parent):
            NSStatusBar.systemStatusBar().removeStatusItem_(item)
            app.terminate_(None)

    NSTimer.scheduledTimerWithTimeInterval_repeats_block_(poll, True, tick)
    app.run()
    return 0


@contextlib.contextmanager
def hold(note='', ttl='30m', wait_timeout=1800.0, runner=default_runner, sleep=time.sleep, clock=time.monotonic,
         cue=True, indicator=spawn_indicator, poll=POLL_SECONDS, host=None):
    """Hold the host's focus lease for the body; queue while another holder has it.

    Nested holds, in this process or in a child that inherits KULUU_FOCUS_HELD, do nothing. The lease
    ends when the body exits by return, exception, SIGINT, SIGTERM, or SIGHUP. A lease store that
    cannot be reached lets the body run with the cue only, because a trial must not stall on it.
    """
    global _depth
    if _depth or os.environ.get(HELD_ENV) or os.environ.get(OFF_ENV) == 'off':
        _depth += 1
        try:
            yield
        finally:
            _depth -= 1
        return
    res = resource(host)
    deadline = clock() + wait_timeout
    announced = False
    leased = False
    while True:
        code = runner(lease_command('acquire', res, ttl, note))
        if code == 0:
            leased = True
            break
        if code != EXIT_HELD:
            print(f'[focus] lease {res} unavailable (exit {code}); continuing with the cue only', file=sys.stderr, flush=True)
            break
        if not announced:
            print(f'[focus] waiting for {res}; another run needs the keyboard or an unoccluded window', file=sys.stderr, flush=True)
            announced = True
        if clock() >= deadline:
            raise FocusBusy(res)
        sleep(poll)
    _depth += 1
    os.environ[HELD_ENV] = '1'
    flag = None
    helper = None
    stop = threading.Event()
    previous = {}

    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    if threading.current_thread() is threading.main_thread():
        for signum in (signal.SIGTERM, signal.SIGHUP):
            previous[signum] = signal.signal(signum, terminate)
    try:
        if cue:
            show_cue(True, note)
            fd, flag = tempfile.mkstemp(prefix='kuluu-focus-')
            os.close(fd)
            helper = indicator(flag)
        if leased:
            def renew():
                while not stop.wait(30 * 60 / 3):
                    runner(lease_command('renew', res, ttl))
            threading.Thread(target=renew, daemon=True).start()
        yield
    finally:
        stop.set()
        _depth -= 1
        os.environ.pop(HELD_ENV, None)
        if flag:
            with contextlib.suppress(OSError):
                os.remove(flag)
        if helper is not None:
            with contextlib.suppress(Exception):
                helper.wait(timeout=3)
        if leased:
            runner(lease_command('release', res))
        if cue:
            show_cue(False, note)
        for signum, handler in previous.items():
            signal.signal(signum, handler)


def show_cue(active, note, run=subprocess.run, out=sys.stderr):
    """Post the notification and set the terminal title; failures never reach the caller."""
    message = ('Hands off the keyboard, mouse, and windows' if active else 'Done: keyboard and windows are free')
    message += f' ({note})' if note else ''
    if sys.platform == 'darwin':
        with contextlib.suppress(Exception):
            run(notify_command(message), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
    if out.isatty():
        out.write(title_sequence('HANDS OFF - trial needs focus' if active else ''))
        out.flush()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='cmd', required=True)
    h = sub.add_parser('hold', help='Run a command under the focus lease and cue.')
    h.add_argument('--note', default='')
    h.add_argument('--ttl', default='30m')
    h.add_argument('--wait-timeout', type=float, default=1800.0)
    h.add_argument('command', nargs=argparse.REMAINDER)
    i = sub.add_parser('indicator', help=argparse.SUPPRESS)
    i.add_argument('--flag', required=True)
    i.add_argument('--parent', type=int, required=True)
    args = parser.parse_args(argv)
    if args.cmd == 'indicator':
        return run_indicator(args.flag, args.parent)
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    if not command:
        parser.error('hold needs a command after --')
    try:
        with hold(args.note, args.ttl, args.wait_timeout):
            return subprocess.call(command)
    except FocusBusy as busy:
        print(f'[focus] still held after the wait: {busy}', file=sys.stderr)
        return EXIT_BUSY


if __name__ == '__main__':
    sys.exit(main())
