#!/usr/bin/env python3
"""Stage PlayOnline handle and content tables for the reference host and answer its POL requests.

  pol_stub.py run --fixture scripts/pol-stub/one-slot.json --log LOG.jsonl -- HOST_COMMAND...
  pol_stub.py env --fixture FIXTURE        print the FFXI_POL_* exports as shell lines
  pol_stub.py validate FIXTURE...          check fixtures and exit

The reference host (host64 --pol-status stdio) reads three environment variables at start:
  FFXI_POL_HANDLES   64 handle records of 0x28 bytes, hex (slot 173).
  FFXI_POL_CONTENTS  64 content records of 0x68 bytes, hex (slot 177).
  FFXI_POL_STATUS    "<handle> <chr> <mode> <openstat> <class> <member id hex> <member key hex>".
The host then prints one stdout line per PlayOnline request:
  [pol-req] begin <id> <verb> <data hex>
and reads one stdin line per answer:
  pol-req <id> <result> [<payload hex>]
A result above 0 is done; a result below 0 is the error the game slot returns.
The host fails a request with -260 after 100 s or when stdin closes.

`run` sets the variables, adds `--pol-status stdio` to the host command when absent,
answers each request from the fixture, and logs each request as one JSON line.
Other host stdout lines pass through unchanged. The stub exits with the host.
The host command can be `python3 scripts/run-reference.py ... --pol-status stdio`;
that launcher replaces its own process with the app and keeps these pipes.

docs/pol-stub-handle-research-20261202.md gives the record layouts and their provenance.
Fixtures hold synthetic values only. Never store a session value, authCode or password in one.
"""
import argparse
import json
import os
import signal
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

HANDLE_COUNT = 64
HANDLE_SIZE = 0x28
CONTENT_COUNT = 64
CONTENT_SIZE = 0x68
HANDLE_NAME_MAX = 15  # FFXiMain copies at most 15 characters and terminates at +0xf.
HANDLE_SLOTS = 8
STATUS_FIELDS = ('handle', 'chr', 'mode', 'openstat', 'friendauth', 'class')
STATUS_REPLY_SIZE = 16 + 0x34  # session value V and authCode; any other size keeps the host's V.
MESSAGE_HEADER_SIZE = 0x48
PAYLOAD_MAX = 0x4000
REQUEST_PREFIX = '[pol-req] begin '
DEFAULT_REPLIES = {
    'status': {'result': 1},
    'contentlist': {'result': 1, 'table': 'fixture'},
    'msglist': {'result': 1},
    'msgread': {'result': 1},
    'msgdelete': {'result': 1},
}


class FixtureError(ValueError):
    """A fixture that does not describe valid tables."""


def _int(value, name, low, high):
    if isinstance(value, bool) or not isinstance(value, int) or not low <= value <= high:
        raise FixtureError(f'{name}: integer {low}..{high} expected, got {value!r}')
    return value


def _hex_bytes(value, name):
    try:
        return bytes.fromhex(value)
    except (TypeError, ValueError) as error:
        raise FixtureError(f'{name}: hex string expected') from error


def _apply_patch(record, patch, name):
    """Write raw bytes at record offsets: {"0x1c": "01000000"}. For unknown fields only."""
    for offset_text, data_hex in (patch or {}).items():
        try:
            offset = int(offset_text, 0)
        except ValueError as error:
            raise FixtureError(f'{name}.patch: offset {offset_text!r} is not an integer') from error
        data = _hex_bytes(data_hex, f'{name}.patch[{offset_text}]')
        if offset < 0 or offset + len(data) > len(record):
            raise FixtureError(f'{name}.patch: {offset_text} + {len(data)} bytes leaves the record')
        record[offset:offset + len(data)] = data


def encode_handle(entry, name='handle'):
    """One 0x28-byte handle record."""
    record = bytearray(HANDLE_SIZE)
    q0 = _int(entry.get('q0', 0), f'{name}.q0', 0, (1 << 64) - 1)
    if entry.get('valid', True):
        q0 |= 1
    struct.pack_into('<Q', record, 0, q0)
    text = entry.get('name', '')
    if not isinstance(text, str):
        raise FixtureError(f'{name}.name: string expected')
    raw = text.encode('ascii', 'strict') if text.isascii() else None
    if raw is None or len(raw) > HANDLE_NAME_MAX:
        raise FixtureError(f'{name}.name: at most {HANDLE_NAME_MAX} ASCII characters')
    record[8:8 + len(raw)] = raw
    online = _int(entry.get('online', 0), f'{name}.online', 0, 3)
    flags = _int(entry.get('status_flags', 0), f'{name}.status_flags', 0, 0x3f)
    d18 = _int(entry.get('d18_high', 0), f'{name}.d18_high', 0, 0xffffff)
    struct.pack_into('<I', record, 0x18, online | flags << 2 | d18 << 8)
    struct.pack_into('<I', record, 0x1c, _int(entry.get('d1c', 0), f'{name}.d1c', 0, 0xffffffff))
    slots = entry.get('slots', [])
    if not isinstance(slots, list) or len(slots) > HANDLE_SLOTS:
        raise FixtureError(f'{name}.slots: list of at most {HANDLE_SLOTS} entries expected')
    for k, content in enumerate(slots):
        if content is not None:
            record[0x20 + k] = 1 | _int(content, f'{name}.slots[{k}]', 0, CONTENT_COUNT - 1) << 1
    _apply_patch(record, entry.get('patch'), name)
    return bytes(record)


def pack_character(char_id, world):
    """The content record's d[4]: char id low 16 bits, world, then char id bits 16..23."""
    return (char_id & 0xffff) | (world & 0xff) << 16 | ((char_id >> 16) & 0xff) << 24


def encode_content(entry, name='content'):
    """One 0x68-byte content record."""
    record = bytearray(CONTENT_SIZE)
    record[0] = 1 if entry.get('valid', True) else 0
    struct.pack_into('<H', record, 2, _int(entry.get('type', 1), f'{name}.type', 0, 0xffff))
    char_id = _int(entry.get('char_id', 0), f'{name}.char_id', 0, 0xffffff)
    world = _int(entry.get('world', 0), f'{name}.world', 0, 0xff)
    struct.pack_into('<I', record, 4, pack_character(char_id, world))
    struct.pack_into('<I', record, 8, _int(entry.get('content_id', 0), f'{name}.content_id', 0, 0xffffffff))
    struct.pack_into('<I', record, 0xc, _int(entry.get('d0c', 0), f'{name}.d0c', 0, 0xffffffff))
    handle = entry.get('handle')
    q10 = 0
    if handle is not None:
        q10 = 0x8000 | _int(handle, f'{name}.handle', 0, HANDLE_COUNT - 1) << 16
    struct.pack_into('<Q', record, 0x10, q10)
    _apply_patch(record, entry.get('patch'), name)
    return bytes(record)


def _table(entries, count, size, encode, label):
    if not isinstance(entries, list):
        raise FixtureError(f'{label}: list expected')
    table = bytearray(count * size)
    seen = set()
    for n, entry in enumerate(entries):
        if not isinstance(entry, dict):
            raise FixtureError(f'{label}[{n}]: object expected')
        index = _int(entry.get('index'), f'{label}[{n}].index', 0, count - 1)
        if index in seen:
            raise FixtureError(f'{label}: index {index} given twice')
        seen.add(index)
        table[index * size:(index + 1) * size] = encode(entry, f'{label}[{index}]')
    return bytes(table)


def encode_handles(entries):
    return _table(entries, HANDLE_COUNT, HANDLE_SIZE, encode_handle, 'handles')


def encode_contents(entries):
    return _table(entries, CONTENT_COUNT, CONTENT_SIZE, encode_content, 'contents')


def encode_status(status):
    """The FFXI_POL_STATUS line, or None to leave the variable unset."""
    if status is None:
        return None
    if not isinstance(status, dict):
        raise FixtureError('status: object or null expected')
    fields = [_int(status.get(key, -1), f'status.{key}', -2, 0x3ff)
              for key in ('handle', 'chr', 'mode', 'openstat', 'class')]
    ids = []
    for key in ('member_id', 'member_key'):
        value = status.get(key, '0')
        try:
            ids.append(f'{int(value, 16):x}')
        except (TypeError, ValueError) as error:
            raise FixtureError(f'status.{key}: hex string expected') from error
    return ' '.join(str(v) for v in fields + ids)


def load_fixture(path):
    """Read a fixture and return it with its encoded environment."""
    fixture = json.loads(Path(path).read_text())
    if not isinstance(fixture, dict):
        raise FixtureError('fixture: object expected')
    env = {}
    handles = fixture.get('handles', 'host-default')
    if handles != 'host-default':
        env['FFXI_POL_HANDLES'] = encode_handles(handles).hex()
    contents = fixture.get('contents', 'host-default')
    if contents != 'host-default':
        env['FFXI_POL_CONTENTS'] = encode_contents(contents).hex()
    status = encode_status(fixture.get('status'))
    if status is not None:
        env['FFXI_POL_STATUS'] = status
    replies = {verb: dict(reply) for verb, reply in DEFAULT_REPLIES.items()}
    for verb, reply in (fixture.get('replies') or {}).items():
        if not isinstance(reply, dict):
            raise FixtureError(f'replies.{verb}: object expected')
        replies.setdefault(verb, {}).update(reply)
    for verb, reply in replies.items():
        result = _int(reply.get('result', 1), f'replies.{verb}.result', -(1 << 31), (1 << 31) - 1)
        if result == 0:
            raise FixtureError(f'replies.{verb}.result: 0 means busy; the host waits for a nonzero result')
        payload = _hex_bytes(reply.get('payload_hex', ''), f'replies.{verb}.payload_hex')
        if len(payload) > PAYLOAD_MAX:
            raise FixtureError(f'replies.{verb}.payload_hex: more than {PAYLOAD_MAX:#x} bytes')
        if verb == 'status' and payload and len(payload) != STATUS_REPLY_SIZE:
            raise FixtureError(f'replies.status.payload_hex: empty or {STATUS_REPLY_SIZE:#x} bytes')
        _int(reply.get('delay_ms', 0), f'replies.{verb}.delay_ms', 0, 99_000)
    table = replies['contentlist'].get('table', 'fixture')
    if table not in ('fixture', 'none'):
        raise FixtureError("replies.contentlist.table: 'fixture' or 'none' expected")
    return fixture, env, replies


def parse_request(line):
    """Parse a host request line into (id, verb, data), or None for any other line."""
    text = line.rstrip('\r\n')
    if not text.startswith(REQUEST_PREFIX):
        return None
    parts = text[len(REQUEST_PREFIX):].split(' ')
    if len(parts) not in (2, 3):
        return None
    try:
        request_id = int(parts[0])
        data = bytes.fromhex(parts[2]) if len(parts) == 3 else b''
    except ValueError:
        return None
    if request_id < 0 or not parts[1]:
        return None
    return request_id, parts[1], data


def decode_request(verb, data):
    """Readable request fields for the log."""
    if verb == 'status' and len(data) == 24:
        return dict(zip(STATUS_FIELDS, struct.unpack('<6i', data)))
    if verb == 'msglist' and len(data) == 2:
        return {'cap': struct.unpack('<H', data)[0]}
    if verb in ('msgread', 'msgdelete') and len(data) == MESSAGE_HEADER_SIZE:
        return {'body_bytes': struct.unpack_from('<I', data, 0x38)[0]}
    return {}


def format_answer(request_id, result, payload=b''):
    """The stdin line the host reads for one request."""
    line = f'pol-req {request_id} {result}'
    if payload:
        line += ' ' + payload.hex()
    return line + '\n'


def answer_for(verb, replies, env):
    """(result, payload, delay seconds) for one request verb."""
    reply = replies.get(verb, {'result': 1})
    payload = bytes.fromhex(reply.get('payload_hex', ''))
    if verb == 'contentlist' and not payload and reply.get('table', 'fixture') == 'fixture' \
            and 'FFXI_POL_CONTENTS' in env:
        payload = bytes.fromhex(env['FFXI_POL_CONTENTS'])
    return reply.get('result', 1), payload, reply.get('delay_ms', 0) / 1000


class Stub:
    """Answer host requests and log them; one instance per host process."""

    def __init__(self, replies, env, host_stdin, log, clock=time.monotonic):
        self.replies, self.env, self.host_stdin, self.log = replies, env, host_stdin, log
        self.clock, self.start = clock, clock()
        self.lock = threading.Lock()
        self.count = 0

    def _send(self, request_id, result, payload):
        with self.lock:
            try:
                self.host_stdin.write(format_answer(request_id, result, payload))
                self.host_stdin.flush()
            except (BrokenPipeError, ValueError):
                pass

    def handle(self, line):
        """Answer a request line and return True, or return False for any other line."""
        request = parse_request(line)
        if request is None:
            return False
        request_id, verb, data = request
        result, payload, delay = answer_for(verb, self.replies, self.env)
        self.count += 1
        record = {
            'n': self.count, 'wall': round(time.time(), 3), 'elapsed': round(self.clock() - self.start, 3),
            'id': request_id, 'slot': request_id & 7, 'gen': request_id >> 4, 'verb': verb,
            'data_hex': data.hex(), 'decoded': decode_request(verb, data),
            'reply': {'result': result, 'payload_bytes': len(payload), 'delay_ms': int(delay * 1000)},
        }
        if verb not in self.replies:
            record['unknown_verb'] = True
        with self.lock:
            self.log.write(json.dumps(record) + '\n')
            self.log.flush()
        if delay:
            threading.Timer(delay, self._send, (request_id, result, payload)).start()
        else:
            self._send(request_id, result, payload)
        return True


def run(args):
    _, env, replies = load_fixture(args.fixture)
    command = list(args.command)
    if command and command[0] == '--':
        command = command[1:]
    if not command:
        print('pol_stub: no host command after --', file=sys.stderr)
        return 2
    if '--pol-status' not in command:
        command += ['--pol-status', 'stdio']
    child_env = dict(os.environ)
    for key in ('FFXI_POL_HANDLES', 'FFXI_POL_CONTENTS', 'FFXI_POL_STATUS'):
        child_env.pop(key, None)
    child_env.update(env)
    log_path = Path(args.log)
    log_path.parent.mkdir(parents=True, exist_ok=True)
    with log_path.open('a') as log:
        log.write(json.dumps({'event': 'start', 'wall': round(time.time(), 3), 'fixture': str(args.fixture),
                              'env': {k: (len(v) if k != 'FFXI_POL_STATUS' else v) for k, v in env.items()},
                              'command0': Path(command[0]).name}) + '\n')
        log.flush()
        host = subprocess.Popen(command, env=child_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                text=True, bufsize=1)

        def forward(signum, _frame):
            if host.poll() is None:
                host.send_signal(signum)
        previous = {signum: signal.signal(signum, forward) for signum in (signal.SIGINT, signal.SIGTERM)}
        stub = Stub(replies, env, host.stdin, log)
        try:
            for line in host.stdout:
                if not stub.handle(line):
                    sys.stdout.write(line)
                    sys.stdout.flush()
            code = host.wait()
        finally:
            for signum, handler in previous.items():
                signal.signal(signum, handler)
        log.write(json.dumps({'event': 'exit', 'wall': round(time.time(), 3), 'code': code,
                              'requests': stub.count}) + '\n')
    host.stdout.close()
    with stub.lock:
        try:
            host.stdin.close()
        except (BrokenPipeError, OSError):
            pass
    return code if code >= 0 else 128 - code


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    sub = ap.add_subparsers(dest='action', required=True)
    p_run = sub.add_parser('run', help='spawn the host and answer its POL requests')
    p_run.add_argument('--fixture', required=True, type=Path)
    p_run.add_argument('--log', required=True, help='JSON lines request log (appended)')
    p_run.add_argument('command', nargs=argparse.REMAINDER, help='-- HOST_COMMAND...')
    p_env = sub.add_parser('env', help='print the FFXI_POL_* exports')
    p_env.add_argument('--fixture', required=True, type=Path)
    p_val = sub.add_parser('validate', help='check fixtures')
    p_val.add_argument('fixtures', nargs='+', type=Path)
    args = ap.parse_args(argv)
    try:
        if args.action == 'run':
            return run(args)
        if args.action == 'env':
            _, env, _ = load_fixture(args.fixture)
            for key in ('FFXI_POL_HANDLES', 'FFXI_POL_CONTENTS', 'FFXI_POL_STATUS'):
                print(f"export {key}='{env[key]}'" if key in env else f'unset {key}')
            return 0
        for path in args.fixtures:
            load_fixture(path)
            print(f'{path}: ok')
        return 0
    except (FixtureError, OSError, json.JSONDecodeError) as error:
        print(f'pol_stub: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    raise SystemExit(main())
