"""Return keyboard focus to the user's app when a launched client takes it (macOS)."""
import os
import re
import subprocess
import sys
import time

ACTIVATE = ("ObjC.import('AppKit'); "
            "$.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}).activateWithOptions(0)")


def front_pid():
    """Return the frontmost application's process id, or None when it is unknown."""
    try:
        front = subprocess.run(['lsappinfo', 'front'], capture_output=True, text=True, timeout=2).stdout.strip()
        info = subprocess.run(['lsappinfo', 'info', '-only', 'pid', front], capture_output=True, text=True,
                              timeout=2).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    match = re.search(r'pid"?\s*=\s*(\d+)', info)
    return int(match.group(1)) if match else None


def keep_user_focus(seconds=20.0, interval=0.1):
    """Fork a watcher that reactivates the current frontmost app if this process takes focus.

    Call it immediately before `exec`. macOS activates an app bundle started from the frontmost
    terminal, and the launched program cannot refuse that. The watcher acts once, then exits.
    """
    if sys.platform != 'darwin':
        return
    previous = front_pid()
    client = os.getpid()
    if previous is None or previous == client or os.fork():
        return
    try:
        null = os.open(os.devnull, os.O_RDWR)
        for descriptor in (0, 1, 2):
            os.dup2(null, descriptor)
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            time.sleep(interval)
            if front_pid() == client:
                subprocess.run(['osascript', '-l', 'JavaScript', '-e', ACTIVATE.format(pid=previous)], timeout=5)
                break
    finally:
        os._exit(0)
