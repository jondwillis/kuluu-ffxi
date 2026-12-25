"""Run `lsof`, or touch a share mount, with a deadline that holds while a network share is hung.

`lsof` then blocks in an uninterruptible state: it ignores SIGKILL, so `subprocess.run` waits on it for ever.
Each call here kills the child at the deadline and does not wait for it. A stuck child stays until the share
answers. Every `lsof` call in `scripts/` goes through `lsof`, and each caller states what it does on NoAnswer.
"""
import subprocess
import sys
from collections import namedtuple

COMMAND = ['lsof']
WAIT = 30.0
MOUNT_WAIT = 10.0
# A missing or unreadable path is an answer too; only a call that never returns means a hung share.
PROBE = [sys.executable, '-c', 'import os, sys\ntry:\n    os.statvfs(sys.argv[1])\n    os.listdir(sys.argv[1])\n'
                               'except OSError:\n    pass\n']

Result = namedtuple('Result', 'stdout stderr returncode')


class NoAnswer(Exception):
    """The child gave no answer: it passed the deadline, or it could not start."""


def _bounded(argv, wait):
    try:
        process = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   text=True)
    except OSError as error:
        raise NoAnswer(f'{argv[0]}: {error}') from None
    try:
        stdout, stderr = process.communicate(timeout=wait)
    except subprocess.TimeoutExpired:
        # No wait() after the kill: a child stuck in the kernel never ends.
        process.kill()
        process.stdout.close()
        process.stderr.close()
        raise NoAnswer(f'{argv[0]} gave no answer in {wait:g} s') from None
    return Result(stdout, stderr, process.returncode)


def lsof(*args, wait=None):
    """Run `lsof` with `args`; raise NoAnswer after `wait` seconds (default WAIT)."""
    return _bounded([*COMMAND, *args], WAIT if wait is None else wait)


_answers = {}


def answers(path, wait=None):
    """Whether the filesystem at `path` answers within `wait` seconds. Asked once per path and process."""
    key = str(path)
    if key not in _answers:
        try:
            _bounded([*PROBE, key], MOUNT_WAIT if wait is None else wait)
            _answers[key] = True
        except NoAnswer:
            _answers[key] = False
    return _answers[key]
