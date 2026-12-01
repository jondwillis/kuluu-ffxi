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
import secrets
import shutil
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
        "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=59430;"
        f"UPDATE accounts SET login=CONCAT('{ACCOUNT_PREFIX}', login) WHERE CHAR_LENGTH(login) <= 14;"
        "DELETE FROM accounts_sessions;"
        # !inject and !cs need GM level 1. These are private copies of trial characters.
        "UPDATE chars SET gmlevel=GREATEST(gmlevel, 1);")
    print('seeded private database from a read-only xi-trial dump')


def wait_map(timeout=240):
    deadline = time.time() + timeout
    while time.time() < deadline:
        logs = subprocess.run(['docker', 'logs', '--tail', '400', f'{PROJECT}-map-1'],
                              capture_output=True, text=True)
        if MAP_READY_TEXT in (logs.stdout + logs.stderr):
            print('map server ready')
            return
        time.sleep(5)
    print(f'map server did not log "{MAP_READY_TEXT}" within {timeout} s; inspect docker logs', file=sys.stderr)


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


def cmd_zones(args):
    """Limit the zones the map server loads, to cut its memory use.

    The map server loads every zone whose zone_settings row points at its address. Rows that
    point elsewhere are skipped. A later `zones all` restores every zone. Run this while the
    database is up, then restart the map container. A skipped zone cannot be entered.
    """
    if args.zone_ids == ['all']:
        private_sql("UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=59430;")
        print('all zones assigned to the private map server')
        return
    ids = ','.join(str(int(zone)) for zone in args.zone_ids)
    private_sql("UPDATE zone_settings SET zoneip='127.0.0.2', zoneport=59430;"
                f"UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=59430 WHERE zoneid IN ({ids});")
    print(f'map server will load only zones {ids} after `docker compose -p {PROJECT} restart map`')


def cmd_status(args):
    compose('ps')
    if (STAGE / 'manifest.json').exists():
        print((STAGE / 'manifest.json').read_text())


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
    zones = sub.add_parser('zones', help="load only the listed zone ids ('all' restores every zone)")
    zones.add_argument('zone_ids', nargs='+')
    zones.set_defaults(func=cmd_zones)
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
    args = parser.parse_args()
    args.func(args)


if __name__ == '__main__':
    main()
