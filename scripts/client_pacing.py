#!/usr/bin/env python3
"""Record the frame rate each launcher gave a client, and refuse a capture that needs more.

The launchers default to 15 FPS to save CPU. A capture tool calls `require` with the port or
socket of its client and the rate it needs; a client launched slower fails here, before the trial,
instead of in the capture verdict after it.

usage: client_pacing.py show <port or socket path>
"""
import hashlib
import json
import os
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(os.environ.get('KULUU_CLIENT_PACING_DIR', Path(tempfile.gettempdir()) / 'kuluu-client-pacing'))
# The rate of the reference baseline profile. Timing, motion, animation, particle, and audio evidence needs it.
TIMING_FPS = 30
HINT = ('Relaunch it with --timing (30 FPS), or with run-client.py --fps-cap N or run-reference.py '
        '--fps-divisor 1 (60 FPS) for a higher rate.')


def record_path(key):
    """Return the record file for a loopback port or a Unix socket path."""
    text = str(key)
    name = f'port-{text}' if text.isdigit() else 'sock-' + hashlib.sha1(text.encode()).hexdigest()[:16]
    return ROOT / f'{name}.json'


def record(key, side, fps):
    """Store the rate of the client the launcher is about to start on this port or socket."""
    ROOT.mkdir(parents=True, exist_ok=True)
    path = record_path(key)
    scratch = path.with_suffix(f'.{os.getpid()}.tmp')
    scratch.write_text(json.dumps({'side': side, 'fps': fps, 'time': time.time(), 'key': str(key)}))
    scratch.replace(path)


def launched_fps(key):
    """Return the recorded rate, or None for a client that no launcher recorded."""
    try:
        return json.loads(record_path(key).read_text())['fps']
    except (OSError, ValueError, KeyError):
        return None


def shortfall(key, need, what):
    """Return the refusal text when the client is known to run slower than `need`, else None."""
    fps = launched_fps(key)
    if fps is None or fps >= need or os.environ.get('KULUU_PACING_GUARD') == '0':
        return None
    return f'{what}: the client on {key} was launched at {fps:g} FPS and this capture needs {need:g}. {HINT}'


def require(clients, need, what):
    """Exit 2 with the cause when a client in `clients` (ports or socket paths, None skipped) is too slow."""
    problems = [text for key in clients if key is not None for text in [shortfall(key, need, what)] if text]
    if problems:
        sys.exit('\n'.join(problems) if len(problems) > 1 else problems[0])


if __name__ == '__main__':
    if len(sys.argv) != 3 or sys.argv[1] != 'show':
        sys.exit(__doc__)
    print(launched_fps(sys.argv[2]))
