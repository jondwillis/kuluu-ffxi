#!/usr/bin/env python3
"""Launch, drive and stop a headless Kuluu partner on a local server slot.

A partner is a Kuluu session without a window. It logs one character in with `play --headless`
and serves the agent socket, so a script can send party, alliance, chat and GM lines for it.
Use it for the extra members of a party or alliance that a leased pair cannot fill.
Credentials come from a private file (`synthetic_provider.py local N creds <source> <out>`), never from argv.

  headless_partner.py launch --credentials /abs/c.json --character Lobbyrone \\
      --server-ports 57441,57440,57011,57012 --socket /tmp/h1.sock
  headless_partner.py send --socket /tmp/h1.sock --chat '!pos 147 -49.7 116 100' --read 2
  headless_partner.py send --socket /tmp/h1.sock --json '{"cmd":"party_respond","accept":true}'
  headless_partner.py stop --socket /tmp/h1.sock
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import ssl
import stat
import subprocess
import sys
import time

from checkout_root import resolve  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
MAX_SOCKET_PATH = 103
GM_LINE_BYTES = 120


def check_socket_path(path):
    if len(os.fsencode(path)) > MAX_SOCKET_PATH:
        raise ValueError(f'socket path is {len(os.fsencode(path))} bytes; the limit is {MAX_SOCKET_PATH}. Use a short path such as /tmp/h1.sock')
    return str(path)


def pid_file(socket_path):
    return Path(f'{socket_path}.pid')


def build_command(executable, ports, socket_path, character):
    """argv for a headless play session; the credentials stay in the environment."""
    if len(ports) != 4 or not all(p.isdigit() and 0 < int(p) < 65536 for p in ports):
        raise ValueError('--server-ports needs auth,data,view,search ports')
    auth, data, view, search = ports
    return [str(executable), '--server', '127.0.0.1', '--auth-port', auth, '--data-port', data,
            '--view-port', view, '--search-port', search, '--agent-listen', check_socket_path(socket_path),
            'play', '--character', character, '--headless', '--mute']


def build_env(base, credentials, game, certificate):
    """Environment with the pinned server certificate, game path and private credential file."""
    if stat.S_IMODE(Path(credentials).stat().st_mode) & 0o077:
        raise ValueError('credential file must be private (chmod 600)')
    der = ssl.PEM_cert_to_DER_cert(Path(certificate).read_text())
    public_pem = subprocess.run(['openssl', 'x509', '-in', str(certificate), '-pubkey', '-noout'],
                                check=True, capture_output=True).stdout
    spki = subprocess.run(['openssl', 'pkey', '-pubin', '-outform', 'DER'], input=public_pem,
                          check=True, capture_output=True).stdout
    env = dict(base)
    env['FFXI_DAT_PATH'] = str(Path(game).resolve())
    env['KULUU_CERT_SPKI'] = spki.hex()
    env['KULUU_CERT_SHA256'] = hashlib.sha256(der).hexdigest()
    env['KULUU_CREDENTIALS_FILE'] = str(Path(credentials).resolve())
    env.pop('KULUU_CHARACTER', None)
    env.pop('FFXI_AGENT_LISTEN', None)
    return env


def default_game():
    return ROOT / json.loads((ROOT / 'reference/baseline.json').read_text())['game']


def chat_message(text, kind=0):
    if len(text.encode()) > GM_LINE_BYTES:
        raise ValueError(f'chat line is {len(text.encode())} bytes, over {GM_LINE_BYTES}')
    return {'cmd': 'chat', 'kind': kind, 'text': text}


def send_lines(socket_path, messages, read=0.0, pause=3.0):
    """Send messages on a fresh connection (the socket serves one peer) and return the JSON lines read."""
    client = socket.socket(socket.AF_UNIX)
    client.settimeout(10)
    client.connect(check_socket_path(socket_path))
    try:
        for index, message in enumerate(messages):
            client.sendall((json.dumps(message) + '\n').encode())
            if index + 1 < len(messages):
                time.sleep(pause)
        buffer, end = b'', time.monotonic() + read
        client.settimeout(0.2)
        while time.monotonic() < end:
            try:
                data = client.recv(1 << 20)
            except socket.timeout:
                continue
            if not data:
                break
            buffer += data
    finally:
        client.close()
    rows = []
    for line in buffer.split(b'\n'):
        try:
            rows.append(json.loads(line))
        except ValueError:
            continue
    return rows


def process_command(pid):
    result = subprocess.run(['ps', '-p', str(pid), '-o', 'command='], capture_output=True, text=True)
    return result.stdout.strip()


def stop(socket_path):
    """SIGTERM the partner that this socket's pid file names, after checking the process owns the socket."""
    record = pid_file(check_socket_path(socket_path))
    pid = int(record.read_text())
    command = process_command(pid)
    if socket_path not in command or '--headless' not in command:
        raise RuntimeError(f'pid {pid} is not the headless partner for {socket_path}: {command!r}')
    os.kill(pid, signal.SIGTERM)
    record.unlink()
    return pid


def launch(args):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from host_capacity import admit, adopt
    command = build_command(args.executable.resolve(), args.server_ports.split(','), args.socket, args.character)
    env = build_env(os.environ, args.credentials, args.game or default_game(), args.certificate)
    if Path(args.socket).exists():
        raise RuntimeError(f'{args.socket} exists; stop the old partner or pick another path')
    admit('headless')
    log = open(args.log or f'{args.socket}.log', 'ab')
    process = subprocess.Popen(command, env=env, stdout=log, stderr=log, start_new_session=True, cwd=ROOT)
    pid_file(args.socket).write_text(str(process.pid))
    adopt(process.pid, 'headless')
    deadline = time.monotonic() + args.wait
    while time.monotonic() < deadline:
        if process.poll() is not None:
            pid_file(args.socket).unlink()
            raise RuntimeError(f'partner exited with {process.returncode}; read {log.name}')
        if Path(args.socket).exists():
            print(f'partner {args.character} pid {process.pid} socket {args.socket} log {log.name}')
            return
        time.sleep(0.5)
    raise RuntimeError(f'no agent socket after {args.wait} s; partner pid {process.pid} still runs, read {log.name}')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='action', required=True)
    up = sub.add_parser('launch')
    up.add_argument('--credentials', type=Path, required=True)
    up.add_argument('--character', required=True)
    up.add_argument('--server-ports', required=True, help='auth,data,view,search from the local acquire')
    up.add_argument('--socket', required=True)
    up.add_argument('--executable', type=Path, default=ROOT / 'target/debug/kuluu')
    up.add_argument('--certificate', type=Path, default=resolve('artifacts/network/login.cert', ROOT))
    up.add_argument('--game', type=Path, default=None)
    up.add_argument('--log', default=None)
    up.add_argument('--wait', type=float, default=90.0)
    tell = sub.add_parser('send')
    tell.add_argument('--socket', required=True)
    tell.add_argument('--chat', action='append', default=[], help='say-channel line, for example a GM command')
    tell.add_argument('--json', action='append', default=[], help='one agent command as JSON')
    tell.add_argument('--read', type=float, default=1.0)
    tell.add_argument('--pause', type=float, default=3.0, help='seconds between lines (GM lines need 3 s)')
    down = sub.add_parser('stop')
    down.add_argument('--socket', required=True)
    args = parser.parse_args()
    if args.action == 'launch':
        launch(args)
    elif args.action == 'send':
        messages = [chat_message(text) for text in args.chat] + [json.loads(text) for text in args.json]
        for row in send_lines(args.socket, messages, args.read, args.pause):
            print(json.dumps(row))
    else:
        print(f'sent SIGTERM to partner pid {stop(args.socket)}')


if __name__ == '__main__':
    main()
