#!/usr/bin/env python3
"""Record the frame rate each launcher gave a client, and refuse a capture that needs more.

The launchers default to 15 FPS to save CPU. A capture tool calls `require` with the port or
socket of its client and the rate it needs; a client launched slower fails here, before the trial,
instead of in the capture verdict after it.

The launchers also record the client process per port. `stop_client.py` reads that record when `lsof` gives no answer.

usage: client_pacing.py show <port or socket path>
"""
import hashlib
import json
import os
import socket
import subprocess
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


def _write(path, fields):
    ROOT.mkdir(parents=True, exist_ok=True)
    scratch = path.with_suffix(f'.{os.getpid()}.tmp')
    scratch.write_text(json.dumps(fields))
    scratch.replace(path)


def record(key, side, fps):
    """Store the rate of the client the launcher is about to start on this port or socket."""
    _write(record_path(key), {'side': side, 'fps': fps, 'time': time.time(), 'key': str(key)})


def started(pid):
    """The start time of `pid` from `ps`, or an empty string. It survives `exec`, and a reused PID gets another one."""
    try:
        return subprocess.run(['ps', '-o', 'lstart=', '-p', str(pid)], capture_output=True, text=True,
                              env={**os.environ, 'LC_ALL': 'C', 'TZ': 'UTC0'}).stdout.strip()
    except OSError:
        return ''


def port_free(port):
    """True when nothing accepts connections on the local TCP port."""
    with socket.socket() as probe:
        probe.settimeout(1.0)
        return probe.connect_ex(('127.0.0.1', int(port))) != 0


def process_path(port):
    return ROOT / f'port-{int(port)}.process.json'


def record_process(port, side, pid):
    """Store which process is the client of this control port."""
    _write(process_path(port), {'side': side, 'pid': pid, 'started': started(pid), 'time': time.time()})


def recorded_process(port):
    """Return the process record of a port, or None."""
    try:
        fields = json.loads(process_path(port).read_text())
        return fields if fields['pid'] > 0 and fields['started'] and fields['side'] else None
    except (OSError, ValueError, KeyError, TypeError):
        return None


def launched_fps(key):
    """Return the recorded rate, or None for a client that no launcher recorded."""
    try:
        return json.loads(record_path(key).read_text())['fps']
    except (OSError, ValueError, KeyError):
        return None


def character_refusal(state, port, expected):
    """Why a control `state` reply is not from the client of `expected`, or None when it is."""
    player = state.get('player') if isinstance(state, dict) else None
    name = player.get('name') if isinstance(player, dict) else None
    if name and name.lower() == expected.lower():
        return None
    return (f'reference control port {port} answers for {name or "no in-zone character"}, not {expected}; '
            'it can be another session\'s client, so nothing was sent')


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
