#!/usr/bin/env python3
"""Hands-off cue and `focus:<host>` lease for spans that take the keyboard, the mouse, or window focus.

A script wraps only that span in `hold()`. The lease makes two such spans on one host queue, so two
pairs never fight for the foreground. The menu bar shows "HANDS OFF" during the span. When a person
used the machine in the last minute, a notification and a countdown come first, so they can stop.
The cue draws nothing over a client window, so it never changes a captured frame.

A span that only must not overlap another one, such as a frame burst, uses `hold(cue=False)`.
Run any command under the lease: `python3 scripts/focus_cue.py hold --note BEAD -- COMMAND...`.
Add `--needs 'the mouse'` when the command takes input or focus; only then does the cue show.
Set KULUU_FOCUS_LEASE=off to skip the lease and the cue (offline tests).
"""
import argparse
import contextlib
import os
from pathlib import Path
import re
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
EXIT_HELD = 3
EXIT_BUSY = 75
POLL_SECONDS = 5.0
# A person counts as present when the last input is newer than this.
PRESENT_SECONDS = 60.0
HEADS_UP_SECONDS = 10.0
# After the countdown, wait for a pause this long, for at most the extra time.
PAUSE_SECONDS = 2.0
EXTRA_SECONDS = 20.0
DEFAULT_NEEDS = 'the keyboard, the mouse, or window focus'
# Its modification time is the end of the last span on this host.
SPAN_END = Path(tempfile.gettempdir()) / 'kuluu-focus-span-end'
SILENT, CUED = 'silent', 'cued'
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


def idle_seconds():
    """Seconds since the last keyboard or mouse event, or None when the host cannot tell.

    Events that a script posts reset this value too (checked live 2026-12-26).
    """
    if sys.platform != 'darwin':
        return None
    try:
        import Quartz
        return Quartz.CGEventSourceSecondsSinceLastEventType(Quartz.kCGEventSourceStateHIDSystemState,
                                                             Quartz.kCGAnyInputEventType)
    except (ImportError, AttributeError):
        pass
    try:
        text = subprocess.run(['ioreg', '-c', 'IOHIDSystem', '-r', '-d', '1'], capture_output=True, text=True,
                              timeout=5).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    match = re.search(r'"HIDIdleTime" = (\d+)', text)
    return int(match.group(1)) / 1e9 if match else None


def person_present(idle, since_span):
    """Whether a person used the machine within the last minute; an unknown idle time counts as yes.

    `since_span` is the age of the last span's end, or None. Input no newer than that end came from the
    span itself, so nobody has touched the machine since the last cue.
    """
    if idle is None:
        return True
    if since_span is not None and idle >= since_span - 1.0:
        return False
    return idle < PRESENT_SECONDS


def since_last_span():
    try:
        return time.time() - SPAN_END.stat().st_mtime
    except OSError:
        return None


def heads_up(needs, note, show, idle, sleep):
    """Announce the span, count down, then wait a bounded time for the person to pause."""
    notify(f'Hands off in {HEADS_UP_SECONDS:.0f} s: a trial needs {needs}', note)
    for left in range(int(HEADS_UP_SECONDS), 0, -1):
        show(f'HANDS OFF IN {left}')
        sleep(1.0)
    waited = 0.0
    while waited < EXTRA_SECONDS:
        quiet = idle()
        if quiet is None or quiet >= PAUSE_SECONDS:
            break
        show('HANDS OFF NOW')
        sleep(0.5)
        waited += 0.5


def spawn_indicator(flag):
    """Start the menu-bar helper; it exits when the flag file disappears. Returns the Popen or None."""
    if sys.platform != 'darwin':
        return None
    return subprocess.Popen([sys.executable, str(Path(__file__).resolve()), 'indicator', '--flag', str(flag),
                             '--parent', str(os.getpid())],
                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            start_new_session=True)


def run_indicator(flag, parent, poll=0.5):
    """Show the flag file's text in the menu bar until the file is gone or the parent exits (needs pyobjc AppKit)."""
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
            return
        with contextlib.suppress(OSError):
            item.button().setTitle_(Path(flag).read_text() or 'HANDS OFF')

    NSTimer.scheduledTimerWithTimeInterval_repeats_block_(poll, True, tick)
    app.run()
    return 0


@contextlib.contextmanager
def hold(note='', ttl='30m', wait_timeout=1800.0, runner=default_runner, sleep=time.sleep, clock=time.monotonic,
         cue=True, indicator=spawn_indicator, poll=POLL_SECONDS, host=None, needs=DEFAULT_NEEDS):
    """Hold the host's focus lease for the body; queue while another holder has it.

    `needs` completes "a trial needs ..." in the notification. `cue=False` takes the lease silently.

    A nested hold, in this process or in a child that inherits KULUU_FOCUS_HELD, takes no second lease.
    It does nothing, unless it needs the cue and the outer hold is silent; then it shows the cue. The lease
    ends when the body exits by return, exception, SIGINT, SIGTERM, or SIGHUP. A lease store that
    cannot be reached lets the body run without it, because a trial must not stall on it.
    """
    global _depth
    outer = os.environ.get(HELD_ENV)
    nested = bool(_depth or outer)
    if os.environ.get(OFF_ENV) == 'off' or (nested and not (cue and outer == SILENT)):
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
    while not nested:
        code = runner(lease_command('acquire', res, ttl, note))
        if code == 0:
            leased = True
            break
        if code != EXIT_HELD:
            print(f'[focus] lease {res} unavailable (exit {code}); continuing without it', file=sys.stderr, flush=True)
            break
        if not announced:
            print(f'[focus] waiting for {res}; another run holds it', file=sys.stderr, flush=True)
            announced = True
        if clock() >= deadline:
            raise FocusBusy(res)
        sleep(poll)
    _depth += 1
    os.environ[HELD_ENV] = CUED if cue else SILENT
    flag = None
    helper = None
    warned = False
    stop = threading.Event()
    previous = {}

    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    if threading.current_thread() is threading.main_thread():
        for signum in (signal.SIGTERM, signal.SIGHUP):
            previous[signum] = signal.signal(signum, terminate)
    try:
        if cue:
            fd, flag = tempfile.mkstemp(prefix='kuluu-focus-')
            os.close(fd)

            def show(text):
                Path(flag).write_text(text)

            show('HANDS OFF')
            helper = indicator(flag)
        if leased:
            def renew():
                while not stop.wait(30 * 60 / 3):
                    runner(lease_command('renew', res, ttl))
            threading.Thread(target=renew, daemon=True).start()
        if cue:
            if person_present(idle_seconds(), since_last_span()):
                warned = True
                heads_up(needs, note, show, idle_seconds, sleep)
                show('HANDS OFF')
            set_title('HANDS OFF - trial needs focus')
        yield
    finally:
        stop.set()
        _depth -= 1
        if outer:
            os.environ[HELD_ENV] = outer
        else:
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
            with contextlib.suppress(OSError):
                SPAN_END.touch()
            set_title('')
            if warned:
                notify('Done: the keyboard, mouse, and windows are free', note)
        if threading.current_thread() is threading.main_thread():
            for signum, handler in previous.items():
                signal.signal(signum, handler)


class LaunchHold:
    """Hold the cue while a client opens in front, not for the client's whole life.

    Call `opened(pid)` after the start. The hold ends when that process is frontmost, ends, or `limit` s pass.
    """

    def __init__(self, note, limit=60.0, front=None, alive=None, sleep=time.sleep, **options):
        import launch_focus
        import reference_stop
        self.front = front or launch_focus.front_pid
        self.alive = alive or reference_stop.pid_alive
        self.limit = limit
        self.sleep = sleep
        self.span = hold(note, needs='to open a game window in front', **options)
        self.lock = threading.Lock()
        self.open = False

    def __enter__(self):
        self.span.__enter__()
        self.open = True
        return self

    def opened(self, pid):
        def watch():
            deadline = time.monotonic() + self.limit
            while time.monotonic() < deadline and self.alive(pid) and self.front() != pid:
                self.sleep(0.25)
            self.close()
        self.watcher = threading.Thread(target=watch, daemon=True)
        self.watcher.start()

    def close(self):
        with self.lock:
            if self.open:
                self.open = False
                self.span.__exit__(None, None, None)

    def __exit__(self, *_error):
        self.close()


def notify(message, note='', run=subprocess.run):
    """Post one macOS notification; a failure never reaches the caller."""
    if sys.platform == 'darwin':
        with contextlib.suppress(Exception):
            run(notify_command(message + (f' ({note})' if note else '')), stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL, timeout=5)


def set_title(text, out=sys.stderr):
    if out.isatty():
        out.write(title_sequence(text))
        out.flush()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='cmd', required=True)
    h = sub.add_parser('hold', help='Run a command under the focus lease and cue.')
    h.add_argument('--note', default='')
    h.add_argument('--needs', help=f'what the command takes, such as "{DEFAULT_NEEDS}"; shows the cue')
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
        with hold(args.note, args.ttl, args.wait_timeout, cue=bool(args.needs), needs=args.needs or DEFAULT_NEEDS):
            return subprocess.call(command)
    except FocusBusy as busy:
        print(f'[focus] still held after the wait: {busy}', file=sys.stderr)
        return EXIT_BUSY


if __name__ == '__main__':
    sys.exit(main())
