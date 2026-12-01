#!/usr/bin/env python3
"""Run the labelled synthetic trial provider: an isolated LSB server with fixture overlays.

The provider produces server input that the shared LSB trial server never sends:
event-script overlays on published actors and injected s2c packets.
It runs as Compose project `xi-survey` and never touches the shared `xi-trial` project,
except for a read-only database dump and read-only mesh volumes.
docs/synthetic-provider.md describes the recipe; scripts/synthetic-provider/registry.json lists the fixtures.

Typical use (take the `xi-survey-server` lease first):

    python3 scripts/synthetic_provider.py up            # stage fixtures, seed the database once, start
    python3 scripts/synthetic_provider.py creds survey3-ref-login.json /abs/out/ref.json
    python3 scripts/synthetic_provider.py place Surveythrr smithy-moogle-talk-1057
    python3 scripts/synthetic_provider.py inject-command std-message-324-master-level-sync
    python3 scripts/synthetic_provider.py down          # remove containers and the private database
"""

import argparse
import json
import os
from pathlib import Path
import hashlib
import re
import secrets
import shutil
import socket
import stat
import struct
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
PROVIDER = ROOT / 'scripts/synthetic-provider'
REGISTRY = PROVIDER / 'registry.json'
COMPOSE = PROVIDER / 'compose.yaml'
PROJECT = 'xi-survey'
# OrbStack mounts only internal-disk paths reliably, so staged files live under the home directory.
STAGE = Path(os.environ.get('XI_SURVEY_ROOT', Path.home() / 'kuluu-synthetic-provider'))
TRIAL_DB = 'xi-trial-database-1'
CREDENTIALS_ROOT = ROOT / 'reference/xi-on-anything/build/milestone-evidence'
# Private copies of trial accounts get this login prefix, so they never share a name with a leased
# shared-server account. LSB limits accounts.login to 16 characters.
ACCOUNT_PREFIX = 'xs'
MAP_READY_TEXT = 'ready to work'
# One place for the address the lock server is reached at. The compose file may publish ports on
# the tailnet address instead of loopback; set XI_SURVEY_HOST to match it.
LOCK_HOST = os.environ.get('XI_SURVEY_HOST', '127.0.0.1')
LOCK_ZONE_IP = os.environ.get('XI_SURVEY_HOST', '127.0.0.1')
AUTH_PORT = 59431
DATA_PORT = 59430
LOCK_RESOURCE = 'server:lock'
SHARED_MAP = 'xi-trial-map-1'
# Each map server holds about 2.7 GiB. Starting a second one needs that plus headroom for the VM.
MEMORY_FLOOR_GIB = 3.0
BASELINE_DIR = STAGE / 'baseline'
# Tables whose rows a trial can change. accounts_sessions is excluded: it changes on every login.
CHECKSUM_TABLES = ['accounts', 'chars', 'char_stats', 'char_look', 'char_jobs', 'char_inventory',
                   'char_vars', 'char_skills', 'zone_settings']
GAME_SERVICES = ['map', 'world', 'search', 'connect']


def load_registry():
    return json.loads(REGISTRY.read_text())


def fixture(registry, fixture_id):
    for item in registry['fixtures']:
        if item['id'] == fixture_id:
            return item
    raise SystemExit(f'unknown fixture: {fixture_id}')


def encode_packet(recipe):
    """Encode a packet recipe as raw s2c bytes with the standard 4-byte header.

    The header word holds the opcode in its low 9 bits and the size in 4-byte units in its high 7 bits.
    Bytes 2-3 (the sequence) stay zero; the map server fills them when it sends the packet.
    """
    size = recipe['size']
    opcode = int(recipe['opcode'], 16)
    if size % 4 or not 4 <= size <= 0x1FC or opcode > 0x1FF:
        raise ValueError(f'bad size {size} or opcode {opcode:#x}')
    data = bytearray(size)
    struct.pack_into('<H', data, 0, opcode | (size // 4) << 9)
    formats = {'u8': '<B', 'u16': '<H', 'i16': '<h', 'u32': '<I', 'i32': '<i', 'f32': '<f'}
    for field in recipe['fields']:
        offset = field['offset']
        if field['type'] == 'cstr':
            raw = field['value'].encode('ascii') + b'\0'
        elif field['type'] == 'bytes':
            raw = bytes.fromhex(field['value'])
        else:
            raw = struct.pack(formats[field['type']], field['value'])
        if offset < 4 or offset + len(raw) > size:
            raise ValueError(f"field {field['name']} does not fit in {size} bytes")
        data[offset:offset + len(raw)] = raw
    return bytes(data)


def injection_file(packet):
    """Pad the packet for CLuaBaseEntity::injectPacket.

    That function reads header byte 1 and then reads twice that many bytes. For an opcode at or above
    0x100 the low bit of byte 1 is the opcode's ninth bit, so it reads two bytes past the packet.
    Four zero bytes of padding keep the read complete; the header size still bounds the sent packet.
    """
    return packet + bytes(4)


def compose(*args, check=True, capture=False):
    env = os.environ.copy()
    env.update(read_env())
    env['XI_SURVEY_ROOT'] = str(STAGE)
    command = ['docker', 'compose', '-p', PROJECT, '-f', str(COMPOSE)]
    override = STAGE / 'overlays.compose.yaml'
    if override.exists():
        command += ['-f', str(override)]
    return subprocess.run(command + list(args), env=env, check=check, text=True,
                          capture_output=capture)


def read_env():
    path = STAGE / '.env'
    if not path.exists():
        return {}
    return dict(line.split('=', 1) for line in path.read_text().splitlines() if '=' in line)


def stage(registry):
    """Copy overlays and encoded packets to the staging root and write the overlay mounts."""
    STAGE.mkdir(parents=True, exist_ok=True)
    env_path = STAGE / '.env'
    if not env_path.exists():
        env_path.write_text(f'MARIADB_PASSWORD={secrets.token_hex(16)}\n'
                            f'MARIADB_ROOT_PASSWORD={secrets.token_hex(16)}\n')
        env_path.chmod(0o600)
    packets = STAGE / 'packets'
    overlays = STAGE / 'overlays'
    for directory in (packets, overlays):
        shutil.rmtree(directory, ignore_errors=True)
        directory.mkdir()
    mounts = []
    for item in registry['fixtures']:
        if 'packet' in item:
            (packets / f"{item['id']}.bin").write_bytes(injection_file(encode_packet(item['packet'])))
        for overlay in item.get('overlays', [item['overlay']] if 'overlay' in item else []):
            source = PROVIDER / overlay['file']
            target = overlays / item['id'] / source.name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
            mounts.append(f"      - {target}:{overlay['mount']}:ro")
    lines = ['# Generated by scripts/synthetic_provider.py stage. One read-only mount per Lua overlay.',
             'services:', '  map:', '    volumes:', *mounts]
    (STAGE / 'overlays.compose.yaml').write_text('\n'.join(lines) + '\n')
    (STAGE / 'manifest.json').write_text(json.dumps({
        'label': registry['label'],
        'fixtures': [{'id': f['id'], 'kind': f['kind']} for f in registry['fixtures']],
        'staged_at': time.strftime('%Y-%m-%dT%H:%M:%S%z'),
    }, indent=2) + '\n')
    print(f'staged {len(registry["fixtures"])} fixtures in {STAGE}')


# The database container keeps its root password in its own environment, so it never appears in
# host process arguments.
PRIVATE_MARIADB = ['docker', 'exec', '-i', f'{PROJECT}-database-1', 'sh', '-c',
                   'mariadb -uroot -p"$MARIADB_ROOT_PASSWORD" xidb']


def private_sql(statement, capture=False):
    return subprocess.run(PRIVATE_MARIADB, input=statement, check=True, text=True, capture_output=capture)


def wait_healthy(container, timeout=180):
    deadline = time.time() + timeout
    while time.time() < deadline:
        state = subprocess.run(['docker', 'inspect', '-f', '{{.State.Health.Status}}', container],
                               capture_output=True, text=True).stdout.strip()
        if state == 'healthy':
            return
        time.sleep(3)
    raise SystemExit(f'{container} did not become healthy')


def seed(force=False):
    """Fill the private database from a read-only dump of xi-trial, then apply private changes."""
    exists = subprocess.run(['docker', 'volume', 'inspect', f'{PROJECT}_database'],
                            capture_output=True).returncode == 0
    if exists and not force:
        print('private database volume exists; not reseeding (use seed --force after down)')
        return
    compose('up', '-d', 'database')
    wait_healthy(f'{PROJECT}-database-1')
    dump = STAGE / 'xi-trial-dump.sql'
    # Read-only: mariadb-dump with a consistent snapshot. xi-trial is never written.
    with dump.open('w') as out:
        subprocess.run(['docker', 'exec', TRIAL_DB, 'sh', '-c',
                        'mariadb-dump -uroot -p"$MARIADB_ROOT_PASSWORD" --single-transaction xidb'],
                       stdout=out, check=True)
    dump.chmod(0o600)
    with dump.open() as source:
        subprocess.run(PRIVATE_MARIADB, stdin=source, check=True)
    dump.unlink()
    private_sql(
        f"UPDATE zone_settings SET zoneip='{LOCK_ZONE_IP}', zoneport={DATA_PORT};"
        f"UPDATE accounts SET login=CONCAT('{ACCOUNT_PREFIX}', login) WHERE CHAR_LENGTH(login) <= 14;"
        "DELETE FROM accounts_sessions;"
        # !inject and !cs need GM level 1. These are private copies of trial characters.
        "UPDATE chars SET gmlevel=GREATEST(gmlevel, 1);")
    print('seeded private database from a read-only xi-trial dump')


def wait_map(timeout=240):
    """Wait for the map server's ready log line. Return whether it appeared."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        logs = subprocess.run(['docker', 'logs', '--tail', '400', f'{PROJECT}-map-1'],
                              capture_output=True, text=True)
        if MAP_READY_TEXT in (logs.stdout + logs.stderr):
            print('map server ready')
            return True
        time.sleep(5)
    print(f'map server did not log "{MAP_READY_TEXT}" within {timeout} s; inspect docker logs', file=sys.stderr)
    return False


def cmd_up(args):
    registry = load_registry()
    stage(registry)
    seed()
    compose('up', '-d')
    wait_map()


def cmd_creds(args):
    """Write a private credential file for the private copy of a trial account."""
    source = Path(args.source)
    if not source.is_absolute():
        source = CREDENTIALS_ROOT / source
    data = json.loads(source.read_text())
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, 'w') as handle:
        json.dump({'user': ACCOUNT_PREFIX + data['user'], 'password': data['password']}, handle)
    os.chmod(out, stat.S_IRUSR | stat.S_IWUSR)
    print(f'wrote {out} for private login {ACCOUNT_PREFIX}{data["user"]}')


def cmd_place(args):
    """Move an offline private character to a fixture's staging position."""
    staging = fixture(load_registry(), args.fixture).get('staging', {})
    if 'pos' not in staging:
        raise SystemExit(f'{args.fixture} has no staging position')
    x, y, z, rot = staging['pos']
    name = args.character.replace("'", '')
    private_sql(f"UPDATE chars SET pos_zone={staging['zone']}, pos_prevzone={staging['zone']}, "
                f"pos_x={x}, pos_y={y}, pos_z={z}, pos_rot={rot} WHERE charname='{name}';"
                f"SELECT charname, pos_zone, pos_x, pos_y, pos_z FROM chars WHERE charname='{name}';")


def cmd_inject_command(args):
    item = fixture(load_registry(), args.fixture)
    if 'packet' not in item:
        raise SystemExit(f'{args.fixture} is not a packet fixture')
    print(f"!inject synthetic/{item['id']}.bin")


def cmd_encode(args):
    item = fixture(load_registry(), args.fixture)
    print(encode_packet(item['packet']).hex())


def cmd_status(args):
    compose('ps')
    if (STAGE / 'manifest.json').exists():
        print((STAGE / 'manifest.json').read_text())


# ---- lock server lifecycle ----------------------------------------------------------------------
# The lock server is the exclusive xi-survey stack. A holder of the `server:lock` lease may stage
# fixtures and change the clock, characters and overlays; release resets the database to the
# baseline so the next holder starts clean. Every external call goes through a small module-level
# function so tests can replace it.

class LockError(SystemExit):
    """A lock step failed. The message is printed once and the exit status is nonzero."""


def run_cmd(command, **kwargs):
    return subprocess.run(command, text=True, **kwargs)


def lease_cli(*args):
    """Call scripts/lease.py. The CLI is the contract with the lease store."""
    return run_cmd([sys.executable, str(ROOT / 'scripts/lease.py'), *args])


def lease_acquire(owner, ttl, wait_timeout, note):
    command = ['acquire', LOCK_RESOURCE, '--owner', owner, '--ttl', ttl, '--wait',
               '--wait-timeout', wait_timeout]
    if note:
        command += ['--note', note]
    if lease_cli(*command).returncode:
        raise LockError(f'could not acquire {LOCK_RESOURCE}')


def lease_release(owner):
    """Release the lock lease. Return false when it was not held, which is not an error."""
    return lease_cli('release', LOCK_RESOURCE, '--owner', owner).returncode == 0


def restart_count(container=SHARED_MAP):
    """Return the container's RestartCount, or None when it cannot be read."""
    out = run_cmd(['docker', 'inspect', '-f', '{{.RestartCount}}', container], capture_output=True)
    try:
        return int(out.stdout.strip()) if out.returncode == 0 else None
    except ValueError:
        return None


_UNITS = {'b': 1, 'kib': 2**10, 'mib': 2**20, 'gib': 2**30, 'tib': 2**40,
          'kb': 1e3, 'mb': 1e6, 'gb': 1e9, 'tb': 1e12}


def parse_size(text):
    """Convert docker's '1.5GiB' style size into bytes."""
    match = re.fullmatch(r'\s*([\d.]+)\s*([A-Za-z]+)\s*', text)
    if not match or match.group(2).lower() not in _UNITS:
        raise ValueError(f'unreadable size: {text!r}')
    return float(match.group(1)) * _UNITS[match.group(2).lower()]


def available_memory_gib():
    """Estimate free VM memory as docker's MemTotal minus the sum of container usage.

    The estimate ignores page cache and non-container use, so it errs toward refusing to start.
    A real /proc/meminfo reading would need a container, which costs memory itself.
    """
    total = run_cmd(['docker', 'info', '-f', '{{.MemTotal}}'], capture_output=True, check=True)
    stats = run_cmd(['docker', 'stats', '--no-stream', '--format', '{{.MemUsage}}'],
                    capture_output=True, check=True)
    used = sum(parse_size(line.split('/')[0]) for line in stats.stdout.splitlines() if line.strip())
    return (float(total.stdout.strip()) - used) / 2**30


def memory_guard():
    """Refuse to start when starting would push the shared server toward OOM."""
    available = available_memory_gib()
    if available < MEMORY_FLOOR_GIB:
        raise LockError(f'refusing to start: {available:.1f} GiB available, floor is '
                        f'{MEMORY_FLOOR_GIB:.1f} GiB (shared server restart risk)')
    print(f'memory guard ok: {available:.1f} GiB available')


def start_stack():
    stage(load_registry())
    seed()
    compose('up', '-d')
    if not wait_map():
        raise LockError('map server did not become ready')


def login_probe(timeout=120):
    """Wait until the auth and data ports accept TCP connections.

    This is a stand-in for a real login. Replace this function with a client login check when one
    can run headless; lock acquire only depends on its true/false result.
    """
    deadline = time.time() + timeout
    pending = {AUTH_PORT, DATA_PORT}
    while pending and time.time() < deadline:
        for port in sorted(pending):
            try:
                socket.create_connection((LOCK_HOST, port), timeout=3).close()
                pending.discard(port)
            except OSError:
                pass
        if pending:
            time.sleep(2)
    return not pending


def stop_stack():
    compose('stop', check=False)


def lock_acquire(args):
    owner = args.owner
    lease_acquire(owner, args.ttl, args.wait_timeout, args.note)
    try:
        before = restart_count()
        memory_guard()
        began = time.time()
        start_stack()
        if not login_probe():
            raise LockError('login probe failed: auth/data ports did not accept connections')
        print(f'lock server start seconds: {time.time() - began:.1f}')
        after = restart_count()
        if before is not None and after is not None and after > before:
            raise LockError(f'{SHARED_MAP} RestartCount rose {before} -> {after}: '
                            'starting the lock server pushed the shared server into OOM')
    except BaseException:
        # A half-started stack must not hold memory or the lease after a failed acquire.
        stop_stack()
        lease_release(owner)
        raise
    print(f'{LOCK_RESOURCE} held by {owner}')


def table_checksum():
    """Hash CHECKSUM TABLE output over CHECKSUM_TABLES. It is canonical for the row contents."""
    out = private_sql('CHECKSUM TABLE ' + ', '.join(CHECKSUM_TABLES) + ';', capture=True).stdout
    rows = sorted(line.split('\t') for line in out.splitlines()
                  if '\t' in line and not line.startswith('Table\t'))
    if not rows:
        raise LockError('CHECKSUM TABLE returned no rows')
    return hashlib.sha256(json.dumps(rows).encode()).hexdigest()


def file_sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_private(path, text):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, 'w') as handle:
        handle.write(text)
    os.chmod(path, 0o600)


def baseline_files():
    return BASELINE_DIR / 'xidb.sql', BASELINE_DIR / 'baseline.sha256', BASELINE_DIR / 'baseline.tables.json'


def lock_baseline(args):
    """Dump the seeded private database once and record its checksums. Keep the files out of Git."""
    dump, sha_file, tables_file = baseline_files()
    if dump.exists() and not args.force:
        raise LockError(f'{dump} exists; use --force to replace the baseline')
    BASELINE_DIR.mkdir(parents=True, exist_ok=True)
    BASELINE_DIR.chmod(0o700)
    with dump.open('w') as out:
        run_cmd(['docker', 'exec', f'{PROJECT}-database-1', 'sh', '-c',
                 'mariadb-dump -uroot -p"$MARIADB_ROOT_PASSWORD" --single-transaction xidb'],
                stdout=out, check=True)
    dump.chmod(0o600)
    write_private(sha_file, f'{file_sha256(dump)}  {dump.name}\n')
    write_private(tables_file, json.dumps({'tables': CHECKSUM_TABLES, 'checksum': table_checksum()}) + '\n')
    print(f'baseline written to {BASELINE_DIR}')


def database_present():
    return run_cmd(['docker', 'volume', 'inspect', f'{PROJECT}_database'],
                   capture_output=True).returncode == 0


def restore_baseline():
    """Replace xidb with the baseline dump and verify the table checksum against the recorded value."""
    dump, sha_file, tables_file = baseline_files()
    if not (dump.exists() and sha_file.exists() and tables_file.exists()):
        raise LockError(f'no baseline in {BASELINE_DIR}; run `lock baseline` first')
    if sha_file.read_text().split()[0] != file_sha256(dump):
        raise LockError('baseline dump sha256 does not match baseline.sha256')
    # Writers must be down: the map server flushes character data on shutdown and on a timer.
    compose('stop', *GAME_SERVICES, check=False)
    compose('up', '-d', 'database')
    wait_healthy(f'{PROJECT}-database-1')
    root = PRIVATE_MARIADB[:-1] + [PRIVATE_MARIADB[-1].removesuffix(' xidb')]
    run_cmd(root, input='DROP DATABASE IF EXISTS xidb; CREATE DATABASE xidb;', check=True)
    with dump.open() as source:
        run_cmd(PRIVATE_MARIADB, stdin=source, check=True)
    expected = json.loads(tables_file.read_text())['checksum']
    actual = table_checksum()
    if actual != expected:
        raise LockError(f'baseline checksum mismatch after restore: {actual} != {expected}')
    print('database restored to baseline; checksum verified')


def clear_overlays():
    """Remove staged overlays so the next start stages the registry baseline again."""
    shutil.rmtree(STAGE / 'overlays', ignore_errors=True)
    (STAGE / 'overlays.compose.yaml').unlink(missing_ok=True)


def lock_release(args):
    """Reset, stop, release. Safe to run after a failed acquire or when nothing started.

    A failed reset keeps the lease held: the next holder must not inherit a dirty database.
    The !addtime offset is process state in the map server, not a database row, so stopping the
    stack clears it; the stop below is therefore required, not optional.
    """
    failure = None
    if database_present():
        try:
            restore_baseline()
        except (LockError, subprocess.CalledProcessError) as error:
            failure = error
    else:
        print('no private database; nothing to reset')
    clear_overlays()
    stop_stack()
    if failure is not None:
        print(f'lock release failed, lease {LOCK_RESOURCE} kept: {failure}', file=sys.stderr)
        raise LockError(1)
    if not lease_release(args.owner):
        print(f'{LOCK_RESOURCE} was not held by {args.owner}')
    print('lock server released')


def lock_status(args):
    lease_cli('list')
    compose('ps', check=False)
    dump, _, _ = baseline_files()
    print(f'baseline: {"present" if dump.exists() else "missing"} ({BASELINE_DIR})')


def add_lock_parser(sub):
    lock = sub.add_parser('lock', help='lease-bound lifecycle of the exclusive lock server')
    group = lock.add_subparsers(dest='lock_command', required=True)
    default_owner = os.environ.get('BEADS_ACTOR')

    def owned(p):
        p.add_argument('--owner', default=default_owner, required=default_owner is None)

    acquire = group.add_parser('acquire', help='take the lease, guard memory, start, probe login')
    owned(acquire)
    acquire.add_argument('--ttl', default='2h')
    acquire.add_argument('--wait-timeout', default='1h')
    acquire.add_argument('--note', default='')
    acquire.set_defaults(func=lock_acquire)
    release = group.add_parser('release', help='reset the database to baseline, stop, release')
    owned(release)
    release.set_defaults(func=lock_release)
    baseline = group.add_parser('baseline', help='record the baseline dump from the seeded database')
    baseline.add_argument('--force', action='store_true')
    baseline.set_defaults(func=lock_baseline)
    group.add_parser('status').set_defaults(func=lock_status)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('stage', help='copy overlays and packets to the staging root').set_defaults(
        func=lambda a: stage(load_registry()))
    seed_parser = sub.add_parser('seed', help='seed the private database from a read-only xi-trial dump')
    seed_parser.add_argument('--force', action='store_true')
    seed_parser.set_defaults(func=lambda a: seed(a.force))
    sub.add_parser('up', help='stage, seed if needed, and start the private server').set_defaults(func=cmd_up)
    sub.add_parser('stop', help='stop the containers and keep the database').set_defaults(
        func=lambda a: compose('stop'))
    sub.add_parser('down', help='remove the containers and the private database').set_defaults(
        func=lambda a: compose('down', '-v'))
    sub.add_parser('status').set_defaults(func=cmd_status)
    creds = sub.add_parser('creds', help='write a private credential file for a private account copy')
    creds.add_argument('source', help='trial credential file, relative to the reference credential root')
    creds.add_argument('out', help='absolute output path (mode 0600)')
    creds.set_defaults(func=cmd_creds)
    place = sub.add_parser('place', help="move an offline character to a fixture's staging position")
    place.add_argument('character')
    place.add_argument('fixture')
    place.set_defaults(func=cmd_place)
    inject = sub.add_parser('inject-command', help='print the GM command that injects a packet fixture')
    inject.add_argument('fixture')
    inject.set_defaults(func=cmd_inject_command)
    encode = sub.add_parser('encode', help='print the encoded packet as hex')
    encode.add_argument('fixture')
    encode.set_defaults(func=cmd_encode)
    sql = sub.add_parser('sql', help='run SQL on the private database only')
    sql.add_argument('statement')
    sql.set_defaults(func=lambda a: private_sql(a.statement))
    add_lock_parser(sub)
    args = parser.parse_args()
    args.func(args)


if __name__ == '__main__':
    main()
