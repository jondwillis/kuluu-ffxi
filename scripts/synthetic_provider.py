#!/usr/bin/env python3
"""Run the labelled synthetic trial provider: an isolated LSB server with fixture overlays.

The provider produces server input that the shared LSB trial server never sends:
event-script overlays on published actors and injected s2c packets.
It runs as Compose project `xi-survey` and never touches the shared `xi-trial` project,
except for a read-only database dump and read-only mesh volumes.
docs/synthetic-provider.md describes the recipe; scripts/synthetic-provider/registry.json lists the fixtures.

The stack is the exclusive lock server. Its lifecycle is bound to the `server:lock` lease:

    python3 scripts/synthetic_provider.py lock acquire --note <bead>   # queue, lease, reset, start, probe
    python3 scripts/synthetic_provider.py creds survey3-ref-login.json /abs/out/ref.json
    python3 scripts/synthetic_provider.py place Surveythrr smithy-moogle-talk-1057
    python3 scripts/synthetic_provider.py inject-command std-message-324-master-level-sync
    python3 scripts/synthetic_provider.py lock release                 # reset to baseline, stop, free the lease

The docker steps need the host that runs OrbStack with `xi-trial`. On any other host the
lock, stage, seed, up, stop, down, status, place and sql commands run over ssh on that host.
KULUU_LOCK_SSH names the ssh target (default 100.83.177.9).
KULUU_LOCK_CLONE names the repository clone there (default /Volumes/Kuluu/src/kuluu).
KULUU_LOCK_NO_FORWARD=1 disables forwarding.

A host that does not run the shared servers can start a short-lived copy of the lock server for one hold:

    python3 scripts/synthetic_provider.py local lock acquire --note <bead>   # copy the baseline, start, probe
    python3 scripts/synthetic_provider.py local place Surveythrr <fixture>   # every command accepts `local`
    python3 scripts/synthetic_provider.py local lock release                 # remove containers, volume and files
    python3 scripts/synthetic_provider.py local lock reap                    # remove a stack whose lease is gone
    python3 scripts/synthetic_provider.py local lock idle-reap               # release stacks with no client for 20 min

The word `local` selects Compose project `xi-local` on loopback ports 57xxx and the host lease `local-server`.
Several local servers can run on one host, one per slot. `local 2 ...` selects slot 2: project `xi-local-2`,
ports raised by 20 and lease `local-server:2`. `local any lock acquire` takes the first free slot.
`local lock reap` without a slot reaps every slot.
`local any lock acquire --from NAME` starts from a saved snapshot, and `--from trial` from a read-only
copy of xi-trial. `local N snapshot save NAME` saves a slot's database for later holds on this host.
"""

import argparse
import datetime
import json
import math
import os
from pathlib import Path
import hashlib
import re
import shlex
import secrets
import shutil
import signal
import socket
import ssl
import stat
import struct
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fishing_fixture  # noqa: E402
from actor_guard import inherited_owner_problem  # noqa: E402
from checkout_root import link_beads, resolve  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
PROVIDER = ROOT / 'scripts/synthetic-provider'
REGISTRY = PROVIDER / 'registry.json'
COMPOSE = PROVIDER / 'compose.yaml'
# A local instance is a short-lived copy of the lock server on this host. `main` sets the variable
# for the `local` command word, before these names are bound.
LOCAL = os.environ.get('XI_SURVEY_LOCAL') == '1'
# Slots let one host run several local servers. Slot 0 keeps the original names and ports.
# The memory and disk guards, not this count, decide how many fit; the count bounds the port range.
LOCAL_SLOTS = 8
LOCAL_SLOT = int(os.environ.get('XI_LOCAL_SLOT', '0')) if LOCAL else 0
if not 0 <= LOCAL_SLOT < LOCAL_SLOTS:
    sys.exit(f'local slot {LOCAL_SLOT} is outside 0..{LOCAL_SLOTS - 1}')
SLOT_SUFFIX = f'-{LOCAL_SLOT}' if LOCAL_SLOT else ''
PORT_STEP = 10
PROJECT = f'xi-local{SLOT_SUFFIX}' if LOCAL else 'xi-survey'
# OrbStack mounts only internal-disk paths reliably, so staged files live under the home directory.
# A local release deletes its whole staging root, so that root has its own variable.
_LOCAL_BASE = Path(os.environ.get('XI_LOCAL_ROOT', Path.home() / 'kuluu-local-server'))
STAGE = (_LOCAL_BASE.with_name(_LOCAL_BASE.name + SLOT_SUFFIX) if LOCAL
         else Path(os.environ.get('XI_SURVEY_ROOT', Path.home() / 'kuluu-synthetic-provider')))
TRIAL_DB = 'xi-trial-database-1'
CREDENTIALS_ROOT = resolve('reference/xi-on-anything/build/milestone-evidence', ROOT)
# Private copies of trial accounts get this login prefix, so they never share a name with a leased
# shared-server account. LSB limits accounts.login to 16 characters.
ACCOUNT_PREFIX = 'xs'
MAP_READY_TEXT = 'ready to work'
# The login probe speaks the JSON auth protocol (vendor/server/src/login/auth_session.cpp
# LOGIN_ATTEMPT; the version must match SupportedXiloaderVersion in auth_session.h).
AUTH_LOGIN_ATTEMPT = 0x10
AUTH_LOGIN_SUCCESS = 0x01
XILOADER_VERSION = [2, 2, 0]
AUTH_REPLY_LIMIT = 65536
# Survey accounts that every baseline and trial copy holds, under the reference credential root.
PROBE_CREDENTIALS = ('survey-nat-login.json', 'survey-ref-login.json')
def _tailnet_host():
    try:
        return json.loads((ROOT / 'docs/trial-characters.json').read_text())['host']
    except (OSError, ValueError, KeyError):
        return '100.83.177.9'


# The compose file publishes ports on this address by default.
TAILNET_HOST = _tailnet_host()
# A local instance publishes only on loopback, so its clients need no relay.
DEFAULT_HOST = '127.0.0.1' if LOCAL else TAILNET_HOST
PORTS = ({name: port + PORT_STEP * LOCAL_SLOT
          for name, port in {'auth': 57431, 'data': 57430, 'view': 57001, 'search': 57002, 'db': 34509}.items()}
         if LOCAL else {'auth': 59431, 'data': 59430, 'view': 59001, 'search': 59002, 'db': 34409})
AUTH_PORT = PORTS['auth']
DATA_PORT = PORTS['data']
# The local lease is kept on this host (lease.py is_local); `server:lock` is shared by every host.
LOCK_RESOURCE = (f'local-server:{LOCAL_SLOT}' if LOCAL_SLOT else 'local-server') if LOCAL else 'server:lock'
# lease.py exits with this status when an acquire without --wait meets a held lease.
EXIT_LEASE_HELD = 3
# A local acquire exits with this status when its slot lease is held, so `local any` tries the next slot.
EXIT_SLOT_HELD = 75
# Static mesh data, copied once from the shared host and kept as a cache on this host.
LOCAL_MESHES = {'navmeshes': 'kuluu-local_navmeshes', 'ximeshes': 'kuluu-local_ximeshes'}
SHARED_CONTEXT = 'xi-trial'
# The stack's database image. It runs natively on every host, so it also unpacks the mesh copy.
# The emulated server image cannot write the copied files (tar: Function not implemented, 2026-12-02).
DATABASE_IMAGE = 'mariadb@sha256:99c125f103f5d081ebbc9ffe064e63daf7f688ac33a5f7f29af2d7260a96debf'
LOCAL_DISK_FLOOR_GIB = 5.0
SHARED_MAP = 'xi-trial-map-1'
# On the host that runs xi-trial, local slots mount its mesh volumes read-only instead of a copy.
SHARED_MESHES = {'navmeshes': 'xi-trial_navmeshes', 'ximeshes': 'xi-trial_ximeshes'}
# The memory guard cannot see Docker VM CPUs. An idle map server with all 300 zones used 83% of one
# core (mean of 5 minutes, 2026-12-15, amd64 image under Rosetta, peak 126%), so a local acquire refuses
# when the running map servers would need more than the VM has. A hold with `--zones` uses far less
# (3 zones: 3%, 30 zones: 24%), but the guard still counts a full server for it.
MAP_SERVER_CORES = 0.85
# A --lazy map server: 0.01 cores with no zone loaded and 0.04 with three (measured 2026-12-15).
LAZY_MAP_SERVER_CORES = 0.1
# A zone_settings port no map process serves. A zone on it is not loaded.
UNUSED_ZONE_PORT = 1
SERVER_TIMES = 'server-times.jsonl'
# Why a hold needs a private stack. The flow report counts these to show whether shared-first holds.
LOCAL_REASONS = ('time', 'weather', 'transport', 'restart', 'overlay', 'inject', 'db', 'empty-zone', 'zone-busy',
                 'fishing', 'other')
# Causes that start every zone. A lazy map server runs no ships, its weather is not checked, and it sends
# fishing messages without the zone's base number (LSB reads the bases before any zone loads).
FULL_REASONS = ('weather', 'transport', 'fishing')
LOCAL_IDLE_MINUTES = 20
# Saved slot databases live on this host, outside Git. Each holds the same three files as a baseline.
SNAPSHOT_ROOT = Path(os.environ.get('XI_LOCAL_SNAPSHOTS', Path.home() / 'kuluu-local-snapshots'))
SNAPSHOT_NAME = re.compile(r'[a-z0-9][a-z0-9._-]{0,39}')
# `--from` values that name a source rather than a snapshot.
FROM_SOURCES = ('baseline', 'trial')
# A second map server holds about 2.8 GiB. The floor adds the other services and headroom for the VM.
MEMORY_FLOOR_GIB = 4.5
FORWARDED_COMMANDS = {'lock', 'stage', 'seed', 'up', 'stop', 'down', 'status', 'sql', 'place', 'shim', 'render', 'crowd'}
DEFAULT_SSH = '100.83.177.9'
DEFAULT_CLONE = '/Volumes/Kuluu/src/kuluu'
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
    for field in recipe['fields']:
        offset = field['offset']
        raw = field_bytes(field)
        if offset < 4 or offset + len(raw) > size:
            raise ValueError(f"field {field['name']} does not fit in {size} bytes")
        data[offset:offset + len(raw)] = raw
    return bytes(data)


def field_bytes(field):
    """Encode the value of one recipe field."""
    if field['type'] == 'cstr':
        return field['value'].encode('ascii') + b'\0'
    if field['type'] == 'bytes':
        return bytes.fromhex(field['value'])
    formats = {'u8': '<B', 'u16': '<H', 'i16': '<h', 'u32': '<I', 'i32': '<i', 'f32': '<f'}
    return struct.pack(formats[field['type']], field['value'])


def injection_file(packet):
    """Pad the packet for CLuaBaseEntity::injectPacket.

    That function reads header byte 1 and then reads twice that many bytes. For an opcode at or above
    0x100 the low bit of byte 1 is the opcode's ninth bit, so it reads two bytes past the packet.
    Four zero bytes of padding keep the read complete; the header size still bounds the sent packet.
    """
    return packet + bytes(4)


def mesh_volumes():
    """Mesh volume names of this local stack. Acquire records the shared host's volumes in the staging root."""
    try:
        return json.loads((STAGE / 'meshes.json').read_text())
    except (OSError, ValueError):
        return LOCAL_MESHES


def local_compose_env():
    """Compose variables of a local instance: its ports, its private files, and the mesh cache volumes."""
    return {'XI_SURVEY_AUTH_PORT': str(PORTS['auth']), 'XI_SURVEY_DATA_PORT': str(PORTS['data']),
            'XI_SURVEY_VIEW_PORT': str(PORTS['view']), 'XI_SURVEY_SEARCH_PORT': str(PORTS['search']),
            'XI_SURVEY_DB_PORT': str(PORTS['db']), 'XI_SURVEY_PRIVATE': str(STAGE / 'private'),
            'XI_SURVEY_NAVMESHES': mesh_volumes()['navmeshes'], 'XI_SURVEY_XIMESHES': mesh_volumes()['ximeshes'],
            # A stack that outlives its holder must not come back when Docker restarts.
            'XI_SURVEY_RESTART': 'no'}


def compose(*args, check=True, capture=False):
    env = os.environ.copy()
    env.update(read_env())
    env['XI_SURVEY_ROOT'] = str(STAGE)
    env['XI_SURVEY_HOST'] = survey_host()
    if LOCAL:
        env.update(local_compose_env())
        # `down` must work after the staging root is gone; these values are then unused.
        env.setdefault('MARIADB_PASSWORD', 'unset')
        env.setdefault('MARIADB_ROOT_PASSWORD', 'unset')
    # Quiet progress keeps the checksum and probe lines readable; errors still reach stderr.
    command = ['docker', 'compose', '--progress', 'quiet', '-p', PROJECT, '-f', str(COMPOSE)]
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


def survey_host():
    """Return the address the lock server is reached at, resolved at use time.

    The process environment wins, then the staging .env, then the tailnet default.
    A local instance is always on loopback.
    """
    if LOCAL:
        return DEFAULT_HOST
    return os.environ.get('XI_SURVEY_HOST') or read_env().get('XI_SURVEY_HOST') or TAILNET_HOST


def shim_image():
    """The derived image tag that holds the shims, or None. It is opt-in per lock hold."""
    return os.environ.get('XI_SURVEY_SHIM_IMAGE') or None


def shim_image_lines():
    """Compose override that runs map and connect from the shim image instead of the pinned digest.

    Returns the extra map lines and the connect block. The connect server reads the lobby shim file.
    """
    image = shim_image()
    if not image:
        return [], []
    platform = os.environ.get('XI_SURVEY_SHIM_PLATFORM')
    extra = [f'    platform: {platform}'] if platform else []
    return ([f'    image: {image}', *extra],
            ['  connect:', f'    image: {image}', *extra, '    volumes:',
             '      - ${XI_SURVEY_ROOT}/packets:/server/synthetic:ro'])


def selected_settings(registry):
    """Return the settings fixtures named by XI_SURVEY_SETTINGS (comma-separated ids), in registry order.

    Settings are opt-in per lock hold: an unnamed fixture never changes the stock LSB settings.
    """
    wanted = [name for name in (os.environ.get('XI_SURVEY_SETTINGS') or '').split(',') if name]
    known = {f['id']: f for f in registry['fixtures'] if f.get('settings')}
    unknown = [name for name in wanted if name not in known]
    if unknown:
        raise ValueError(f'unknown settings fixture: {", ".join(unknown)}')
    return [known[name] for name in wanted]


def settings_lines(registry):
    """Compose lines that add the selected fixtures' XI_<FILE>_<KEY> variables to the map service.

    The LSB settings loader reads an XI_<FILE>_<KEY> variable over the file value for scalar settings.
    Table settings cannot be set this way.
    """
    env = {}
    for item in selected_settings(registry):
        env.update(item['settings'])
    return ['    environment:', *[f'      {key}: "{value}"' for key, value in env.items()]] if env else []


def selected_zones():
    """Return the zone ids a local hold loads, or None for all of them.

    The map process loads the zones whose zone_settings row holds its address, so a list lets the other rows
    point at an unused port. XI_SURVEY_ZONES (comma-separated ids) wins; stage keeps it in STAGE/zones.
    """
    text = os.environ.get('XI_SURVEY_ZONES')
    if text is None and (STAGE / 'zones').exists():
        text = (STAGE / 'zones').read_text()
    if not text or not text.strip():
        return None
    try:
        ids = sorted({int(part) for part in text.split(',') if part.strip()})
    except ValueError:
        raise ValueError(f'--zones takes comma-separated zone ids, got {text!r}') from None
    if not ids or ids[0] < 0 or ids[-1] > 0xFFFF:
        raise ValueError(f'--zones takes zone ids from 0 to 65535, got {text!r}')
    return ids


def lazy_zones():
    """True when the hold starts the map server with --lazy (zones load on first entry, never unload).

    XI_SURVEY_LAZY=1 wins; stage keeps it in STAGE/lazy. It excludes a zone list.
    """
    text = os.environ.get('XI_SURVEY_LAZY')
    if text is None and (STAGE / 'lazy').exists():
        text = (STAGE / 'lazy').read_text()
    lazy = (text or '').strip() == '1'
    if lazy and selected_zones():
        raise ValueError('--lazy and --zones exclude each other')
    return lazy


def zone_command_lines():
    """Compose lines that give the map process its address, so it loads only the selected zones.

    With --lazy the map keeps all zone rows and loads each zone when a player first enters it.
    """
    if lazy_zones():
        return ['    command: ["/server/xi_map", "--lazy"]']
    if not selected_zones():
        return []
    return [f'    command: ["/server/xi_map", "--ip", "{survey_host()}", "--port", "{DATA_PORT}"]']


def zone_address_sql():
    """SQL that points every zone at the map server, or the unselected ones at an unused port."""
    sql = f"UPDATE zone_settings SET zoneip='{survey_host()}', zoneport={DATA_PORT};"
    ids = selected_zones()
    if ids:
        sql += f" UPDATE zone_settings SET zoneport={UNUSED_ZONE_PORT} WHERE zoneid NOT IN ({','.join(map(str, ids))});"
    return sql


def stage(registry):
    """Copy overlays and encoded packets to the staging root and write the overlay mounts."""
    STAGE.mkdir(parents=True, exist_ok=True)
    env_path = STAGE / '.env'
    if not env_path.exists():
        env_path.write_text(f'MARIADB_PASSWORD={secrets.token_hex(16)}\n'
                            f'MARIADB_ROOT_PASSWORD={secrets.token_hex(16)}\n')
        env_path.chmod(0o600)
    if 'XI_SURVEY_HOST' not in read_env():
        text = env_path.read_text()
        env_path.write_text(text + ('' if text.endswith('\n') else '\n') + f'XI_SURVEY_HOST={DEFAULT_HOST}\n')
    packets = STAGE / 'packets'
    overlays = STAGE / 'overlays'
    shutil.rmtree(overlays, ignore_errors=True)
    overlays.mkdir()
    # The running map server bind-mounts this directory. Replacing it would leave the container on the
    # deleted copy, and every later `!inject` fails with "Cannot open file". So it is emptied in place.
    packets.mkdir(exist_ok=True)
    for entry in packets.iterdir():
        if entry.is_dir() and not entry.is_symlink():
            shutil.rmtree(entry)
        else:
            entry.unlink()
    mounts = []
    for item in registry['fixtures']:
        if 'packet' in item and not item.get('requires_base'):
            (packets / f"{item['id']}.bin").write_bytes(injection_file(encode_packet(item['packet'])))
        for overlay in item.get('overlays', [item['overlay']] if 'overlay' in item else []):
            source = PROVIDER / overlay['file']
            target = overlays / item['id'] / source.name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
            mounts.append(f"      - {target}:{overlay['mount']}:ro")
    map_image, connect_block = shim_image_lines()
    zones = selected_zones()
    if zones:
        (STAGE / 'zones').write_text(','.join(map(str, zones)))
    else:
        (STAGE / 'zones').unlink(missing_ok=True)
    if lazy_zones():
        (STAGE / 'lazy').write_text('1')
    else:
        (STAGE / 'lazy').unlink(missing_ok=True)
    lines = ['# Generated by scripts/synthetic_provider.py stage. One read-only mount per Lua overlay.',
             'services:', '  map:', *map_image, *zone_command_lines(), *settings_lines(registry), '    volumes:', *mounts, *connect_block]
    (STAGE / 'overlays.compose.yaml').write_text('\n'.join(lines) + '\n')
    (STAGE / 'manifest.json').write_text(json.dumps({
        'label': registry['label'],
        'shim_image': shim_image(),
        'settings': [f['id'] for f in selected_settings(registry)],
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
    privatize_trial_copy()
    print('seeded private database from a read-only xi-trial dump')


def privatize_trial_copy():
    """Turn a fresh copy of the xi-trial database into private accounts that cannot collide with leased ones."""
    private_sql(
        f"UPDATE zone_settings SET zoneip='{survey_host()}', zoneport={DATA_PORT};"
        f"UPDATE accounts SET login=CONCAT('{ACCOUNT_PREFIX}', login) WHERE CHAR_LENGTH(login) <= 14;"
        "DELETE FROM accounts_sessions;"
        # !inject and !cs need GM level 1. These are private copies of trial characters.
        "UPDATE chars SET gmlevel=GREATEST(gmlevel, 1);")


def seed_from_trial():
    """Replace xidb with a read-only, consistent dump of xi-trial, streamed through Docker context xi-trial.

    xi-trial is never written. Its accounts become the private `xs` copies, as in the lock baseline.
    """
    compose('stop', *GAME_SERVICES, check=False)
    compose('up', '-d', 'database')
    wait_healthy(f'{PROJECT}-database-1')
    root = PRIVATE_MARIADB[:-1] + [PRIVATE_MARIADB[-1].removesuffix(' xidb')]
    run_cmd(root, input='DROP DATABASE IF EXISTS xidb; CREATE DATABASE xidb;', check=True)
    source = subprocess.Popen(['docker', '--context', SHARED_CONTEXT, 'exec', TRIAL_DB, 'sh', '-c',
                               'mariadb-dump -uroot -p"$MARIADB_ROOT_PASSWORD" --single-transaction xidb'],
                              stdout=subprocess.PIPE)
    load = subprocess.run(PRIVATE_MARIADB, stdin=source.stdout)
    source.stdout.close()
    if source.wait() or load.returncode:
        raise LockError('could not copy the xi-trial database through Docker context xi-trial')
    privatize_trial_copy()
    print(f'database seeded from a read-only xi-trial dump; table checksum {table_checksum()}')


def utc_now():
    return datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')


def wait_map(timeout=240, since=None):
    """Wait for the map server's ready log line. Return whether it appeared.

    `since` is a UTC timestamp taken before compose up. It keeps lines from an earlier run of the
    same container from satisfying the wait.
    """
    deadline = time.time() + timeout
    while time.time() < deadline:
        command = ['docker', 'logs']
        if since:
            command += ['--since', since]
        logs = subprocess.run(command + ['--tail', '400', f'{PROJECT}-map-1'],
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
    since = utc_now()
    compose('up', '-d')
    wait_map(since=since)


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


# chars.eminence holds the Records of Eminence log as LSB 73e01519 saves it (roe.cpp SaveEminenceData):
# u16 active[31] at 0 (slot 30 is the timed record), 2 padding bytes, u32 progress[31] at 64, then the
# completion bits. LoadChar builds the active-record lookup from active[] at every zone-in, and only an
# active record runs xi.roe.onRecordTrigger. No Lua binding adds a record (only c2s 0x10C does).
EMINENCE_SIZE = 700
EMINENCE_PLAYER_SLOTS = 30
EMINENCE_PROGRESS_OFFSET = 64


def eminence_with_records(blob, records):
    """Return the chars.eminence blob with each record in `records` active at progress 0.

    A record that is already active keeps its slot and progress. A new one takes the first free player
    slot. A missing or short blob is padded with zero bytes.
    """
    data = bytearray((blob or b'')[:EMINENCE_SIZE].ljust(EMINENCE_SIZE, b'\0'))
    active = [int.from_bytes(data[2 * slot:2 * slot + 2], 'little') for slot in range(EMINENCE_PLAYER_SLOTS)]
    for record in records:
        if not 0 < record < 4096:
            raise SystemExit(f'record {record} is outside 1..4095')
        if record in active:
            continue
        if 0 not in active:
            raise SystemExit(f'no free Records of Eminence slot for record {record}')
        slot = active.index(0)
        active[slot] = record
        data[2 * slot:2 * slot + 2] = record.to_bytes(2, 'little')
        progress = EMINENCE_PROGRESS_OFFSET + 4 * slot
        data[progress:progress + 4] = bytes(4)
    return bytes(data)


def stage_eminence(name, records):
    """Make `records` active for an offline character. The next login loads them."""
    online = private_sql(f"SELECT COUNT(*) FROM accounts_sessions s JOIN chars c ON c.charid=s.charid "
                         f"WHERE c.charname='{name}';", capture=True).stdout.split()
    if online[-1:] != ['0']:
        # The zone-out save writes the in-memory log back over the row.
        raise SystemExit(f'{name} is online; log out before place stages Records of Eminence')
    rows = private_sql(f"SELECT HEX(eminence) FROM chars WHERE charname='{name}';", capture=True).stdout.split()
    if len(rows) < 2:
        raise SystemExit(f'no character {name}')
    blob = b'' if rows[-1] == 'NULL' else bytes.fromhex(rows[-1])
    return f"eminence=UNHEX('{eminence_with_records(blob, records).hex().upper()}'), "


def cmd_place(args):
    """Move an offline private character to a fixture's staging position.

    A `roe_active` list in the staging block also makes those Records of Eminence active.
    """
    staging = fixture(load_registry(), args.fixture).get('staging', {})
    if 'pos' not in staging:
        raise SystemExit(f'{args.fixture} has no staging position')
    x, y, z, rot = staging['pos']
    name = args.character.replace("'", '')
    records = staging.get('roe_active', [])
    eminence = stage_eminence(name, records) if records else ''
    private_sql(f"UPDATE chars SET {eminence}pos_zone={staging['zone']}, pos_prevzone={staging['zone']}, "
                f"pos_x={x}, pos_y={y}, pos_z={z}, pos_rot={rot} WHERE charname='{name}';"
                f"SELECT charname, pos_zone, pos_x, pos_y, pos_z FROM chars WHERE charname='{name}';")
    if records:
        print(f'Records of Eminence active at next login: {", ".join(map(str, records))}')


GM_LINE_LIMIT = 136  # The map server rejects longer GM chat lines (docs/synthetic-provider.md).


def inject_command(registry, fixture_ids, delay=None):
    """Return the GM lines that inject packet fixtures, in order.

    With `delay` (seconds) one `!exec` line schedules every injection on a player timer. Use it when
    the client must open a window first, because opening the window clears the data that arrives before it.
    """
    paths = []
    for fixture_id in fixture_ids:
        item = fixture(registry, fixture_id)
        if 'packet' not in item:
            raise SystemExit(f'{fixture_id} is not a packet fixture')
        if item.get('requires_base'):
            raise SystemExit(f'{fixture_id} only holds probe fields; render it over a captured packet with `render --base`')
        paths.append(f"synthetic/{item['id']}.bin")
    if delay is None:
        return [f'!inject {path}' for path in paths]
    calls = ''.join(f"p:injectPacket('{path}')" for path in paths)
    line = f'!exec player:timer({round(delay * 1000)},function(p){calls}end)'
    if len(line.encode()) > GM_LINE_LIMIT:
        raise SystemExit(f'{len(line.encode())}-byte GM line exceeds {GM_LINE_LIMIT}; split the fixtures over two timers')
    return [line]


def cmd_inject_command(args):
    for line in inject_command(load_registry(), args.fixture, args.delay):
        print(line)


PATCH_FORMATS = {'u8': '<B', 'u16': '<H', 'i16': '<h', 'u32': '<I', 'i32': '<i', 'f32': '<f'}


def parse_patch(text):
    """Parse OFFSET:TYPE=VALUE into (offset, type, value).

    OFFSET and integer VALUE accept 0x prefixes. Type `cstr` takes the rest of the text as ASCII and
    writes it with one terminating zero byte.
    """
    try:
        place, value = text.split('=', 1)
        offset, kind = place.split(':', 1)
        offset = int(offset, 0)
    except ValueError:
        raise SystemExit(f'bad --set {text!r}; use OFFSET:TYPE=VALUE, for example 4:u32=0x1000e')
    if kind == 'cstr':
        if not value.isascii():
            raise SystemExit(f'bad --set {text!r}; a cstr value must be ASCII')
        return offset, kind, value
    if kind not in PATCH_FORMATS:
        raise SystemExit(f'bad --set type {kind!r}; use cstr or one of {", ".join(PATCH_FORMATS)}')
    return offset, kind, float(value) if kind == 'f32' else int(value, 0)


def parse_bit(text):
    """Parse OFFSET:BIT=0|1 into (offset, bit, value)."""
    try:
        place, value = text.split('=', 1)
        offset, bit = (int(part, 0) for part in place.split(':', 1))
        value = int(value, 0)
    except ValueError:
        raise SystemExit(f'bad --bit {text!r}; use OFFSET:BIT=0|1, for example 0x2e:0=1')
    if not 0 <= bit <= 7 or value not in (0, 1):
        raise SystemExit(f'bad --bit {text!r}; BIT is 0..7 and the value is 0 or 1')
    return offset, bit, value


def parse_field(text):
    """Parse BITOFFSET:WIDTH=VALUE into (bit offset, width, value) for a packed action field.

    The bit offset counts from bit 0 of byte 0. Bits fill each byte from the least significant bit and a
    value runs low bit first, like `packBitsBE` in the LSB 0x028 action packet.
    """
    try:
        place, value = text.split('=', 1)
        offset, width = (int(part, 0) for part in place.split(':', 1))
        value = int(value, 0)
    except ValueError:
        raise SystemExit(f'bad --field {text!r}; use BITOFFSET:WIDTH=VALUE, for example 40:32=0x1000e')
    if offset < 0 or not 1 <= width <= 64 or not 0 <= value < 1 << width:
        raise SystemExit(f'bad --field {text!r}; WIDTH is 1..64 and VALUE must fit in it')
    return offset, width, value


def pack_bits(data, offset, width, value):
    """Write `width` bits of `value` at bit `offset` of `data`, low bit first within each byte."""
    if offset < 32 or offset + width > len(data) * 8:
        raise SystemExit(f'--field at bit {offset} width {width} does not fit in {len(data)} bytes')
    for i in range(width):
        pos = offset + i
        data[pos >> 3] = data[pos >> 3] & ~(1 << (pos & 7)) & 0xFF | (value >> i & 1) << (pos & 7)


def parse_base(text, recipe):
    """Decode a captured packet in hex and check that it has the opcode of the recipe.

    The size comes from the header word, so trailing bytes past the packet are dropped.
    """
    try:
        data = bytes.fromhex(''.join(text.split()))
    except ValueError:
        raise SystemExit('--base is not hex')
    if len(data) < 4:
        raise SystemExit('--base is shorter than a packet header')
    word = int.from_bytes(data[0:2], 'little')
    opcode, size = word & 0x1FF, (word >> 9) * 4
    if opcode != int(recipe['opcode'], 16):
        raise SystemExit(f"--base has opcode {opcode:#05x}, the fixture has {recipe['opcode']}")
    if size < 4 or size > len(data):
        raise SystemExit(f'--base header size {size} does not match {len(data)} captured bytes')
    return data[:size]


def overlay_probe_fields(data, recipe):
    """Write the recipe fields marked "probe" onto a captured packet.

    A field with "mask" changes only the masked bits and keeps the captured value of the others.
    """
    for field in recipe['fields']:
        if not field.get('probe'):
            continue
        offset, raw = field['offset'], field_bytes(field)
        if offset < 4 or offset + len(raw) > len(data):
            raise SystemExit(f"probe field {field['name']} does not fit in the {len(data)}-byte capture")
        if 'mask' in field:
            mask = field['mask'].to_bytes(len(raw), 'little')
            raw = bytes(old & ~m & 0xFF | new & m for old, new, m in zip(data[offset:offset + len(raw)], raw, mask))
        data[offset:offset + len(raw)] = raw


def render_packet(recipe, patches, base=None, bits=(), fields=()):
    """Encode a fixture recipe, then overwrite fields at run time.

    A static fixture cannot hold ids that the server assigns at login. This patches the encoded bytes.
    With `base`, a captured packet replaces the encoded recipe and only the probe fields of the recipe apply.
    """
    if base is None:
        data = bytearray(encode_packet(recipe))
    else:
        data = bytearray(base)
        overlay_probe_fields(data, recipe)
    for offset, kind, value in patches:
        raw = field_bytes({'type': kind, 'value': value})
        if offset < 4 or offset + len(raw) > len(data):
            raise SystemExit(f'--set at {offset} does not fit in {len(data)} bytes')
        data[offset:offset + len(raw)] = raw
    for offset, bit, value in bits:
        if not 4 <= offset < len(data):
            raise SystemExit(f'--bit at {offset} does not fit in {len(data)} bytes')
        data[offset] = data[offset] & ~(1 << bit) & 0xFF | value << bit
    for offset, width, value in fields:
        pack_bits(data, offset, width, value)
    return bytes(data)


def self_patches(unique_no, act_index, pos=None, direction=0):
    """Patches that make a General or Position 0x00D describe the live local player.

    The reference client resets the actor at ActIndex when the packet UniqueNo differs from the id it
    holds there, so both ids must be the live ones. `pos` is (x, y, z) in world axes; the packet stores x, z, y.
    """
    patches = [(4, 'u32', unique_no), (8, 'u16', act_index)]
    if pos is not None:
        x, y, z = pos
        patches += [(11, 'u8', direction), (12, 'f32', x), (16, 'f32', z), (20, 'f32', y)]
    return patches


def cmd_render(args):
    """Write a patched copy of a packet fixture into the staged packet directory and print its !inject line."""
    item = fixture(load_registry(), args.fixture)
    if 'packet' not in item:
        raise SystemExit(f'{args.fixture} is not a packet fixture')
    patches = [parse_patch(text) for text in args.set]
    if args.id is not None or args.index is not None:
        if args.id is None or args.index is None:
            raise SystemExit('--id and --index go together')
        pos = tuple(args.pos) if args.pos else None
        patches = self_patches(args.id, args.index, pos, args.dir) + patches
    if item.get('requires_base') and not args.base:
        raise SystemExit(f'{args.fixture} only holds probe fields; pass the captured packet with --base')
    base = parse_base(args.base, item['packet']) if args.base else None
    packet = render_packet(item['packet'], patches, base, [parse_bit(text) for text in args.bit],
                           [parse_field(text) for text in args.field])
    name = args.name or f"{item['id']}-rendered"
    out = Path(args.out) if args.out else STAGE / 'packets' / f'{name}.bin'
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(injection_file(packet))
    print(f'wrote {out}')
    print(f'!inject synthetic/{out.name}')


# Crowd of remote PCs (kuluu-next-gqop). LSB caps the PC spawn list at 32 within 45 yalms and the trial pool
# has few accounts, so a display-cap trial injects s2c 0x00D spawns for fake PCs into the viewer instead.
# Layout provenance: the packet offsets are the ones of the live-trialed 0x00D fixtures (pc-look-head-*),
# which follow the Kuluu decoder ffxi-proto/src/decode/entity.rs (body offsets + 4): PosHead UniqueNo 0,
# ActIndex 4, SendFlg 6, Dir 7, X 8, Z 12, Y 16, Speed 24, SpeedBase 25, Hpp 26, ServerStatus 27;
# GrapIDTbl 0x44; Name 0x56; SendFlg bits Pos 0x01, Status 0x02, Hp 0x04, Name 0x08, Look 0x10, Despawn 0x20.
CROWD_OPCODE = '0x00D'
CROWD_SIZE = 124
CROWD_SEND_SPAWN = 0x01 | 0x02 | 0x04 | 0x08 | 0x10
CROWD_SEND_DESPAWN = 0x20
CROWD_DIR = 'synthetic/crowd'
CROWD_MAX = 256  # PC indices 0x600..0x6FF
CROWD_HEADS = (0, 15)  # no head model, and the Bronze Cap model used by the pc-look fixtures
GOLDEN_ANGLE = 2.399963229728653


def crowd_look(n):
    """GrapIDTbl bytes for fake PC n: race 1..8 cycling, face by round, head alternating, other slots bare."""
    race = n % 8 + 1
    face = (n // 8) % 16
    head = CROWD_HEADS[(n // 2) % len(CROWD_HEADS)]
    slots = [face | race << 8, head] + [0] * 7
    return b''.join(struct.pack('<H', model | i << 12) for i, model in enumerate(slots))


def crowd_position(n, center, spacing):
    """Deterministic spiral position around `center` (x, y, z): returns (x, y, z, direction byte)."""
    cx, cy, cz = center
    radius = spacing * math.sqrt(n + 1)
    angle = n * GOLDEN_ANGLE
    heading = round((angle + math.pi) / (2 * math.pi) * 256) % 256  # faces the centre; sign convention unverified
    return cx + radius * math.cos(angle), cy, cz + radius * math.sin(angle), heading


def encode_crowd_pc(n, center=(0.0, 0.0, 0.0), spacing=1.5, id_base=900000, index_base=0x600, despawn=False):
    """Encode the 0x00D spawn (or despawn) of fake PC n. The packet carries the standard 4-byte header."""
    if not 0 <= n < CROWD_MAX or index_base + n > 0x6FF:
        raise ValueError(f'crowd member {n} outside the PC index range')
    data = bytearray(CROWD_SIZE)
    struct.pack_into('<H', data, 0, int(CROWD_OPCODE, 16) | CROWD_SIZE // 4 << 9)
    struct.pack_into('<IH', data, 4, id_base + n, index_base + n)
    if despawn:
        data[10] = CROWD_SEND_DESPAWN
        return bytes(data)
    x, y, z, heading = crowd_position(n, center, spacing)
    data[10] = CROWD_SEND_SPAWN
    data[11] = heading
    struct.pack_into('<fff', data, 12, x, y, z)  # the height is the second float, as in `!pos`
    data[28:32] = bytes((40, 40, 100, 0))  # speed, base speed, hp percent, server status
    data[72:90] = crowd_look(n)
    data[90:90 + 16] = f'Crowd{n + 1:03d}'.encode('ascii').ljust(16, b'\0')
    return bytes(data)


def crowd_inject_lines(count):
    """The two GM lines (spawn, despawn) that inject files c1..cN and d1..dN into the commanding client."""
    return [f"!exec for i=1,{count} do player:injectPacket('{CROWD_DIR}/{kind}'..i..'.bin')end" for kind in 'cd']


def cmd_crowd(args):
    """Write the crowd packet files into the staged packet directory and print the inject lines."""
    if not 1 <= args.count <= CROWD_MAX:
        raise SystemExit(f'--count must be 1..{CROWD_MAX}')
    out = Path(args.out) if args.out else STAGE / 'packets' / 'crowd'
    out.mkdir(parents=True, exist_ok=True)
    for n in range(args.count):
        for kind, despawn in (('c', False), ('d', True)):
            packet = encode_crowd_pc(n, tuple(args.center), args.spacing, args.id_base, args.index_base, despawn)
            (out / f'{kind}{n + 1}.bin').write_bytes(injection_file(packet))
    print(f'wrote {args.count} spawn and despawn packets in {out}')
    spawn, despawn = crowd_inject_lines(args.count)
    print(f'spawn:   {spawn}')
    print(f'despawn: {despawn}')


def cmd_encode(args):
    item = fixture(load_registry(), args.fixture)
    print(encode_packet(item['packet']).hex())


def cmd_status(args):
    compose('ps')
    if (STAGE / 'manifest.json').exists():
        print((STAGE / 'manifest.json').read_text())


# ---- shims -----------------------------------------------------------------------------------
# A shim changes how the lock server answers one client request. C++ patches and modules in
# scripts/synthetic-provider/lsb/ do the work; each reads a small file in /server/synthetic,
# so enabling and disabling need no restart. They exist only in the derived image that
# `build-image` makes. Stage with XI_SURVEY_SHIM_IMAGE=<tag> to run it. Without that image
# `shim enable` refuses, and the stock LSB answers every request.
SHIM_CONFIGS = {'region-info': 'region-info.cfg', 'lobby-error': 'lobby-error.cfg', 'fish-fight': 'fish-fight.cfg',
                'zone-map': 'zone-map.cfg', 'fish-result': 'fish-result.cfg'}
LSB_REVISION = '73e015192696e3208d0e3af46215db8fc79fb49c'
LSB_PATCHES = ['lsb/data_session_lobby_error.patch']
LSB_MODULES = ['lsb/synthetic_region_info.cpp', 'lsb/synthetic_fish_fight.cpp', 'lsb/synthetic_zone_map.cpp',
               'lsb/synthetic_fish_result.cpp']


def shim_config_path(kind):
    return STAGE / 'packets' / SHIM_CONFIGS[kind]


def shim_lines(kind):
    path = shim_config_path(kind)
    return path.read_text().split() if path.exists() else []


def shim_role(item):
    """The packet a region-info fixture replaces, as '0x05E' or '0x071-mode3'."""
    return item['serve']['replaces']


def zone_map_pair(item):
    """The (zone, map) pair that synthetic_zone_map.cpp reads from zone-map.cfg for a zone-map fixture."""
    zone, map_number = item['rewrite']['zone'], item['rewrite']['map_number']
    if not (0 < zone <= 0xFFFF and 0 < map_number <= 0xFFFF) or zone == map_number:
        raise SystemExit(f"{item['id']}: zone and map_number must be different ids in 1..65535")
    return zone, map_number


def zone_map_sub(item):
    """The optional ZoneSubNo (1000..1299) that keys the zone dialog and NPC name files instead of ZoneNo."""
    sub = item['rewrite'].get('zone_sub_no')
    if sub is not None and not 1000 <= sub <= 1299:
        raise SystemExit(f"{item['id']}: zone_sub_no must be in 1000..1299")
    return sub


def zone_map_enable(item):
    """Add the fixture's line to zone-map.cfg. A new line for the same zone replaces the old one."""
    zone, map_number = zone_map_pair(item)
    sub = zone_map_sub(item)
    path = shim_config_path('zone-map')
    lines = path.read_text().splitlines() if path.exists() else []
    keep = [line for line in lines if line.split()[:1] != [str(zone)]]
    entry = f'{zone} {map_number}' + (f' {sub}' if sub else '')
    path.write_text('\n'.join([*keep, entry]) + '\n')
    extra = f' and ZoneSubNo {sub} when LSB sends 0' if sub else ''
    return f's2c 0x00A with ZoneNo {zone} now carries MapNumber {map_number}{extra}; ZoneNo stays {zone}'


def shim_enable(args):
    registry = load_registry()
    item = fixture(registry, args.fixture)
    kind = item.get('shim')
    if not kind:
        raise SystemExit(f'{args.fixture} is not a shim fixture')
    require_holder(args.owner, False, 'enable a shim')
    manifest = STAGE / 'manifest.json'
    staged = json.loads(manifest.read_text()).get('shim_image') if manifest.exists() else None
    if not staged:
        raise SystemExit('the stack was staged without XI_SURVEY_SHIM_IMAGE; build-image, '
                         'then lock release and acquire with the variable set')
    (STAGE / 'packets').mkdir(parents=True, exist_ok=True)
    if kind == 'lobby-error':
        if not args.code or not 1 <= args.code <= 0xFFFF:
            raise SystemExit('--code 1..65535 is required for a lobby-error fixture')
        shim_config_path(kind).write_text(f'{args.code}\n')
        print(f'lobby select now answers loginErrors code {args.code} (FFXI-{3000 + args.code})')
        return
    if kind == 'fish-fight':
        # One fight fixture at a time: the module reads the first name only.
        shim_config_path(kind).write_text(f"{item['id']}.bin\n")
        print(f"every server 0x115 now carries the fields of {item['id']}")
        return
    if kind == 'zone-map':
        print(zone_map_enable(item))
        return
    keep = [name for name in shim_lines(kind)
            if shim_role(fixture(registry, name.removesuffix('.bin'))) != shim_role(item)]
    shim_config_path(kind).write_text('\n'.join([*keep, f"{item['id']}.bin"]) + '\n')
    print(f'c2s 0x05A now answers with: {", ".join([*keep, item["id"] + ".bin"])}')


def shim_disable(args):
    require_holder(args.owner, False, 'disable a shim')
    for kind in SHIM_CONFIGS:
        shim_config_path(kind).unlink(missing_ok=True)
    print('shims disabled; the stock LSB answers every request')


def shim_status(args):
    for kind in SHIM_CONFIGS:
        print(f'{kind}: {shim_lines(kind) or "off"}')


def build_image(args):
    """Build the shim image: LSB at the pinned revision plus the patches in scripts/synthetic-provider/lsb.

    The source is the git checkout named by XI_LSB_SOURCE. It defaults to build/lsb-server, a git-ignored
    shallow fetch of LandSandBoat/server at LSB_REVISION. vendor/server is a tracked partial copy without
    git history or Docker files, so it cannot build. A clone in a temporary directory takes the changes.
    The build runs the full LSB compile and takes long on an emulated amd64 host.
    """
    import tempfile
    tag = args.tag
    origin = Path(os.environ.get('XI_LSB_SOURCE') or resolve('build/lsb-server', ROOT))
    if not (origin / 'docker/ubuntu.Dockerfile').exists():
        raise SystemExit(f'{origin} is not an LSB checkout; fetch {LSB_REVISION} from '
                         'https://github.com/LandSandBoat/server into it, or set XI_LSB_SOURCE')
    with tempfile.TemporaryDirectory(prefix='xi-survey-build-') as work:
        source = Path(work) / 'server'
        run_cmd(['git', 'clone', '-q', str(origin), str(source)], check=True)
        run_cmd(['git', '-C', str(source), 'checkout', '-q', LSB_REVISION], check=True)
        patches, modules_to_add = ([], []) if getattr(args, 'stock', False) else (LSB_PATCHES, LSB_MODULES)
        for patch in patches:
            run_cmd(['git', '-C', str(source), 'apply', str(PROVIDER / patch)], check=True)
        for module in modules_to_add:
            target = source / 'modules/custom/cpp' / Path(module).name
            shutil.copy2(PROVIDER / module, target)
            with (source / 'modules/init.txt').open('a') as init:
                init.write(f'custom/cpp/{target.name}\n')
        # The label lets a command check that the staged image holds the module it needs.
        modules = ','.join(Path(module).name for module in modules_to_add)
        run_cmd(['docker', 'build', '--platform', getattr(args, 'platform', None) or 'linux/amd64', '-f', 'docker/ubuntu.Dockerfile',
                 '--target', 'service', '--label', f'{SHIM_MODULES_LABEL}={modules}', '-t', tag, '.'],
                cwd=source, check=True)
    print(f'built {tag}; stage with XI_SURVEY_SHIM_IMAGE={tag}')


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
    command = ['acquire', LOCK_RESOURCE, '--owner', owner, '--ttl', ttl]
    if not LOCAL:
        # Only the shared lock has a queue. A held local lease fails at once.
        command += ['--wait', '--wait-timeout', wait_timeout]
    if note:
        command += ['--note', note]
    code = lease_cli(*command).returncode
    if LOCAL and code == EXIT_LEASE_HELD:
        print(f'{LOCK_RESOURCE} is held', file=sys.stderr)
        raise SystemExit(EXIT_SLOT_HELD)
    if code:
        raise LockError(f'could not acquire {LOCK_RESOURCE}')


def lease_release(owner):
    """Release the lock lease. Return false when it was not held, which is not an error."""
    return lease_cli('release', LOCK_RESOURCE, '--owner', owner).returncode == 0


def lock_holder():
    """Return the current holder of the lock lease, or None when nobody holds it.

    This parses the `server:lock: held by <owner> ...` line of `lease.py list`.
    """
    out = run_cmd([sys.executable, str(ROOT / 'scripts/lease.py'), 'list'], capture_output=True)
    if out.returncode:
        # An unreadable lease store must not read as a free lock.
        raise LockError(f'cannot read {LOCK_RESOURCE} holder (lease.py list exit {out.returncode}); refusing')
    for line in (out.stdout or '').splitlines():
        match = re.match(rf'{re.escape(LOCK_RESOURCE)}: held by (\S+)', line)
        if match:
            return match.group(1)
    return None


def require_holder(owner, force, action):
    """Allow `action` only for the lock holder. --force also allows it when nobody holds the lock.

    Return true when `owner` holds the lock.
    """
    holder = lock_holder()
    if holder == owner:
        return True
    if holder is not None:
        raise LockError(f'{LOCK_RESOURCE} is held by {holder}, not {owner}; refusing to {action}')
    if not force:
        raise LockError(f'{LOCK_RESOURCE} is not held by {owner}; refusing to {action} '
                        '(an operator can use --force when no one holds the lock)'
                        + (f'. A local server with no logged-in client for {LOCAL_IDLE_MINUTES} min is released; '
                           'acquire again' if LOCAL else ''))
    return False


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

    The result is an estimate from docker stats. It ignores page cache and non-container use.
    A real /proc/meminfo reading would need a container, which costs memory itself.
    """
    total = run_cmd(['docker', 'info', '-f', '{{.MemTotal}}'], capture_output=True, check=True)
    stats = run_cmd(['docker', 'stats', '--no-stream', '--format', '{{.MemUsage}}'],
                    capture_output=True, check=True)
    used = sum(parse_size(line.split('/')[0]) for line in stats.stdout.splitlines() if line.strip())
    return (float(total.stdout.strip()) - used) / 2**30


def memory_guard():
    """Refuse to start when the estimate falls below the floor."""
    available = available_memory_gib()
    if available < MEMORY_FLOOR_GIB:
        raise LockError(f'refusing to start: {available:.1f} GiB available, floor is '
                        f'{MEMORY_FLOOR_GIB:.1f} GiB (shared server restart risk)')
    print(f'memory guard ok: {available:.1f} GiB available')


def ensure_zone_address():
    """Point every zone at the survey host. The map server binds only there, so clients must use it."""
    compose('up', '-d', 'database')
    wait_healthy(f'{PROJECT}-database-1')
    private_sql(zone_address_sql())


def start_stack(first_time=False):
    stage(load_registry())
    seed()
    ensure_zone_address()
    if first_time:
        # Right after seeding a fresh volume nothing else has written to it yet.
        write_baseline()
    since = utc_now()
    compose('up', '-d')
    if not wait_map(since=since):
        raise LockError('map server did not become ready')


def probe_credentials():
    """Return up to two private (user, password) pairs for the login probe. Neither value is printed.

    The survey credential files name the shared accounts, so the private prefix is added. Without
    them, files that `creds` wrote are used as they are.
    """
    found = []
    for name in PROBE_CREDENTIALS:
        try:
            data = json.loads((CREDENTIALS_ROOT / name).read_text())
            found.append((ACCOUNT_PREFIX + data['user'], data['password']))
        except (OSError, ValueError, KeyError, TypeError):
            continue
    if found:
        return found
    for path in sorted(resolve('build/synthetic-provider/creds', ROOT).glob('*.json')):
        try:
            data = json.loads(path.read_text())
            if data['user'].startswith(ACCOUNT_PREFIX):
                found.append((data['user'], data['password']))
        except (OSError, ValueError, KeyError, TypeError, AttributeError):
            continue
    return found[:len(PROBE_CREDENTIALS)]


def auth_reply(host, port, user, password, timeout=10):
    """Send one login attempt over TLS and return the decoded reply, or None when there is none."""
    # The server's certificate is self-signed, and only private trial accounts are sent.
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    request = {'command': AUTH_LOGIN_ATTEMPT, 'username': user, 'password': password,
               'version': XILOADER_VERSION}
    with socket.create_connection((host, port), timeout=timeout) as raw, context.wrap_socket(raw) as tls:
        tls.sendall(json.dumps(request).encode())
        data = b''
        while len(data) < AUTH_REPLY_LIMIT:
            chunk = tls.recv(4096)
            if not chunk:
                break
            data += chunk
            try:
                reply = json.loads(data)
            except ValueError:
                continue
            return reply if isinstance(reply, dict) else None
    return None


def login_probe(timeout=120):
    """Wait for the data port, then require a successful login on the auth port.

    A port that is not up yet is retried. A rejected login is not: the server locks an address out
    after repeated failures, which would block the trial's own clients.
    """
    accounts = probe_credentials()
    if not accounts:
        print('login probe: no survey credential file found', file=sys.stderr)
        return False
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        try:
            host = survey_host()
            socket.create_connection((host, DATA_PORT), timeout=3).close()
            results = []
            for user, password in accounts:
                reply = auth_reply(host, AUTH_PORT, user, password)
                if reply is None:
                    raise OSError('the auth port closed without a reply')
                if reply.get('result') == AUTH_LOGIN_SUCCESS:
                    print('login probe passed')
                    return True
                results.append(reply.get('result'))
            print(f'login probe: the server rejected the login, result codes {results}', file=sys.stderr)
            return False
        except OSError as error:
            last = error
            time.sleep(2)
    print(f'login probe: no login within {timeout} s; last error: {last}', file=sys.stderr)
    return False


def stop_stack():
    compose('stop', check=False)


def dirty_marker():
    return STAGE / 'lock.dirty'


def stack_running():
    out = run_cmd(['docker', 'ps', '-q', '--filter', f'label=com.docker.compose.project={PROJECT}'],
                  capture_output=True)
    return bool(out.stdout and out.stdout.strip())


def prepare_clean_state():
    """Restore the baseline when a previous holder left the stack running or dirty.

    Return true on the first-time path: no baseline and no database volume yet, so start_stack
    must record the baseline right after seeding.
    """
    if all(path.exists() for path in baseline_files()):
        if dirty_marker().exists() or stack_running():
            print('previous holder left the stack dirty; restoring the baseline')
            stop_stack()
            restore_baseline()
            dirty_marker().unlink(missing_ok=True)
        return False
    if database_present():
        raise LockError(f'no baseline in {BASELINE_DIR} but the private database volume exists; '
                        'inspect it, then run `lock baseline --force`')
    return True


def lock_acquire(args):
    owner = args.owner
    problem = inherited_owner_problem(owner)
    if problem:
        raise LockError(problem)
    # A second acquire by the holder would reset its own live trial. Extend with lease.py renew.
    if lock_holder() == owner:
        raise LockError(f'{owner} already holds {LOCK_RESOURCE}; extend it with '
                        f'lease.py renew {LOCK_RESOURCE} --owner {owner}')
    if getattr(args, 'settings', ''):
        # Validate before queueing, so a typo does not cost a lease. stage reads the variable at start.
        os.environ['XI_SURVEY_SETTINGS'] = args.settings
        selected_settings(load_registry())
    lease_acquire(owner, args.ttl, args.wait_timeout, args.note)
    try:
        first_time = prepare_clean_state()
        before = restart_count()
        if before is None:
            raise LockError(f'cannot read RestartCount of {SHARED_MAP}; refusing to start')
        memory_guard()
        began = time.time()
        start_stack(first_time)
        if not login_probe():
            raise LockError('login probe failed: no successful login on the auth port')
        print(f'lock server start seconds: {time.time() - began:.1f}')
        log_server('start', owner=owner, start_s=round(time.time() - began, 1))
        after = restart_count()
        if after is None or after > before:
            raise LockError(f'{SHARED_MAP} RestartCount is {after} after {before}: '
                            'starting the lock server may have pushed the shared server into OOM')
        dirty_marker().write_text('held\n')
    except BaseException:
        # A half-started stack must not hold memory or the lease after a failed acquire.
        try:
            stop_stack()
        finally:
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


def baseline_files(directory=None):
    directory = directory or BASELINE_DIR
    return directory / 'xidb.sql', directory / 'baseline.sha256', directory / 'baseline.tables.json'


def write_baseline(directory=None):
    """Dump the private database and record its checksums. This stops the game services.

    Files go to temporary names and are renamed together, so a failed dump keeps the old baseline.
    A snapshot uses the same files in its own directory.
    """
    directory = directory or BASELINE_DIR
    if not database_present():
        raise LockError(f'private database volume {PROJECT}_database is missing; seed it first')
    dump, sha_file, tables_file = baseline_files(directory)
    directory.mkdir(parents=True, exist_ok=True)
    directory.chmod(0o700)
    compose('stop', *GAME_SERVICES, check=False)
    ensure_zone_address()
    checksum = table_checksum()
    temp = dump.with_name(dump.name + '.tmp')
    sha_temp = sha_file.with_name(sha_file.name + '.tmp')
    tables_temp = tables_file.with_name(tables_file.name + '.tmp')
    try:
        with temp.open('w') as out:
            run_cmd(['docker', 'exec', f'{PROJECT}-database-1', 'sh', '-c',
                     'mariadb-dump -uroot -p"$MARIADB_ROOT_PASSWORD" --single-transaction xidb'],
                    stdout=out, check=True)
        temp.chmod(0o600)
        write_private(sha_temp, f'{file_sha256(temp)}  {dump.name}\n')
        write_private(tables_temp, json.dumps({'tables': CHECKSUM_TABLES, 'checksum': checksum}) + '\n')
    except BaseException:
        for leftover in (temp, sha_temp, tables_temp):
            leftover.unlink(missing_ok=True)
        raise
    temp.replace(dump)
    sha_temp.replace(sha_file)
    tables_temp.replace(tables_file)
    print(f'database saved to {directory}')


def lock_baseline(args):
    """Record the baseline from the seeded private database. Keep the files out of Git."""
    dump, _, _ = baseline_files()
    if dump.exists() and not args.force:
        raise LockError(f'{dump} exists; use --force to replace the baseline')
    require_holder(args.owner, args.force, 'write the baseline')
    write_baseline()


def database_present():
    return run_cmd(['docker', 'volume', 'inspect', f'{PROJECT}_database'],
                   capture_output=True).returncode == 0


def restore_baseline(directory=None):
    """Replace xidb with a baseline or snapshot dump and verify the table checksum against the recorded value."""
    directory = directory or BASELINE_DIR
    dump, sha_file, tables_file = baseline_files(directory)
    if not (dump.exists() and sha_file.exists() and tables_file.exists()):
        raise LockError(f'no saved database in {directory}; run `lock baseline` or `snapshot save` first')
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
    print(f'database restored from {directory}; checksum verified')


def clear_overlays():
    """Remove staged overlays so the next start stages the registry baseline again."""
    shutil.rmtree(STAGE / 'overlays', ignore_errors=True)
    (STAGE / 'overlays.compose.yaml').unlink(missing_ok=True)
    for name in SHIM_CONFIGS.values():
        (STAGE / 'packets' / name).unlink(missing_ok=True)


def lock_release(args):
    """Reset, stop, release. Safe to run after a failed acquire or when nothing started.

    Only the lease holder may release. --force lets an operator clean up an orphaned stack when
    nobody holds the lock; it never overrides another holder.
    A failed reset keeps the lease held: the next holder must not inherit a dirty database.
    The !addtime offset is process state in the map server, not a database row, so stopping the
    stack clears it; the stop below is therefore required, not optional.
    """
    held = require_holder(args.owner, args.force, 'release')
    failure = None
    if database_present():
        try:
            restore_baseline()
        except (LockError, subprocess.CalledProcessError) as error:
            failure = error
    else:
        print('no private database; nothing to reset')
    clear_overlays()
    running = stack_running()
    stop_stack()
    if running:
        log_server('stop', owner=args.owner)
    if failure is not None:
        print(f'lock release failed, lease {LOCK_RESOURCE} kept: {failure}', file=sys.stderr)
        raise LockError(1)
    dirty_marker().unlink(missing_ok=True)
    if held and not lease_release(args.owner):
        print(f'{LOCK_RESOURCE} was not held by {args.owner}')
    print('lock server released')


def lock_status(args):
    lease_cli('list')
    compose('ps', check=False)
    dump, _, _ = baseline_files()
    print(f'baseline: {"present" if dump.exists() else "missing"} ({BASELINE_DIR})')


# ---- local server ---------------------------------------------------------------------------------
# A local instance is the same stack on a host that does not run the shared servers. It exists for one
# hold: acquire copies the lock server's baseline and starts the stack; release removes the containers,
# the database volume and the staged files. Only the images and the mesh volumes stay, as a cache.

def docker_up():
    return run_cmd(['docker', 'info'], capture_output=True).returncode == 0


def ensure_docker(timeout=90):
    """Start OrbStack when the Docker daemon is down. Return true when this call started it."""
    if docker_up():
        return False
    if not shutil.which('orbctl'):
        raise LockError('the Docker daemon is not running and orbctl is not installed; start Docker first')
    run_cmd(['orbctl', 'start'], capture_output=True)
    deadline = time.time() + timeout
    while time.time() < deadline:
        if docker_up():
            return True
        time.sleep(2)
    raise LockError(f'the Docker daemon did not start within {timeout} s')


def docker_marker():
    """Present while this tool started the Docker daemon for the local stack, so removal stops it again."""
    return STAGE / 'started-docker'


def other_containers_running():
    out = run_cmd(['docker', 'ps', '-q'], capture_output=True)
    return out.returncode != 0 or bool(out.stdout.strip())


def started_marker():
    return STAGE / 'started-at'


def idle_seconds(now=None):
    """Seconds since this local stack last had a logged-in client, or None when that cannot be read.

    A stack with a session row is in use: 0. Otherwise the newest character save bounds the idle time.
    The stack's own age caps it, because the starting database carries old save times.
    """
    try:
        age = (now or time.time()) - float(started_marker().read_text())
        out = private_sql('SELECT (SELECT COUNT(*) FROM accounts_sessions), '
                          'COALESCE((SELECT TIMESTAMPDIFF(SECOND, MAX(lastupdate), NOW()) FROM chars), 999999999)',
                          capture=True)
        sessions, quiet = (int(value) for value in out.stdout.split()[-2:])
    except (OSError, ValueError, AttributeError, subprocess.SubprocessError):
        return None
    return 0 if sessions else round(max(0, min(age, quiet)))


def local_remove(owner='', **stop_fields):
    """Remove the local stack, its database volume and its staged files. Keep the images and the mesh cache.

    It also stops the Docker daemon when this tool started it and no other container runs.
    """
    stop_docker = docker_marker().exists()
    if docker_up():
        present = stack_present()
        if present and 'idle_s' not in stop_fields:
            stop_fields['idle_s'] = idle_seconds()
        compose('down', '-v', '--remove-orphans', check=False)
        if present:
            log_server('stop', owner=owner, **stop_fields)
    shutil.rmtree(STAGE, ignore_errors=True)
    if stop_docker and docker_up() and not other_containers_running():
        run_cmd(['orbctl', 'stop'], capture_output=True)


def local_leftover():
    """True when a local stack or its staged files exist. The staging root exists only during a hold.

    Containers can outlive the staging root, so both are checked.
    """
    return STAGE.exists() or stack_present()


def stack_present():
    """True when a container of this stack exists, running or stopped."""
    try:
        out = run_cmd(['docker', 'ps', '-aq', '--filter', f'label=com.docker.compose.project={PROJECT}'],
                      capture_output=True)
    except OSError:
        return False
    return out.returncode == 0 and bool(out.stdout.strip())


def log_server(event, **fields):
    """Append a stack start or stop to the flow log, so a survey can measure how long stacks stay up."""
    try:
        import flow_report
        flow_report.append_event(SERVER_TIMES, event=event, project=PROJECT, **fields)
    except Exception:  # The log must never fail a server command.
        pass


def on_shared_host():
    """True on the host whose Docker runs xi-trial. Local slots there share its meshes and its memory."""
    out = run_cmd(['docker', 'inspect', '-f', '{{.State.Running}}', TRIAL_DB], capture_output=True)
    return out.returncode == 0 and out.stdout.strip() == 'true'


def running_map_servers():
    """Running map servers as (all zones or a zone list, lazy)."""
    out = run_cmd(['docker', 'ps', '--no-trunc', '--filter', 'name=-map-1', '--format', '{{.Command}}'],
                  capture_output=True)
    lines = out.stdout.splitlines() if out.returncode == 0 else []
    lazy = sum('--lazy' in line for line in lines)
    return len(lines) - lazy, lazy


def zone_mode(args):
    """How a local hold loads zones: 'subset' (--zones), 'full' (every zone), or 'lazy' (at first entry).

    Lazy is the default. --full, or a cause in FULL_REASONS, starts every zone; --lazy overrides the cause.
    """
    full, lazy = getattr(args, 'full', False), getattr(args, 'lazy', False)
    if getattr(args, 'zones', ''):
        if full or lazy:
            raise ValueError('--zones excludes --full and --lazy')
        return 'subset'
    if full and lazy:
        raise ValueError('--full and --lazy exclude each other')
    if full or (not lazy and getattr(args, 'why', None) in FULL_REASONS):
        return 'full'
    return 'lazy'


def cpu_guard():
    """Refuse to start when the running map servers and this one would need more cores than the Docker VM has."""
    cpus = float(run_cmd(['docker', 'info', '-f', '{{.NCPU}}'], capture_output=True, check=True).stdout.strip())
    full, lazy = running_map_servers()
    mine = LAZY_MAP_SERVER_CORES if lazy_zones() else MAP_SERVER_CORES
    need = full * MAP_SERVER_CORES + lazy * LAZY_MAP_SERVER_CORES + mine
    if need > cpus:
        raise LockError(f'refusing to start: map servers would need {need:.1f} of {cpus:.0f} Docker VM cores')
    print(f'cpu guard ok: map servers need {need:.1f} of {cpus:.0f} Docker VM cores')


def disk_guard():
    free = shutil.disk_usage(Path.home()).free / 2**30
    if free < LOCAL_DISK_FLOOR_GIB:
        raise LockError(f'refusing to start: {free:.1f} GiB of disk free, floor is {LOCAL_DISK_FLOOR_GIB:.1f} GiB')


def shared_ssh():
    return os.environ.get('KULUU_LOCK_SSH') or DEFAULT_SSH


def fetch_private(shared=False):
    """Copy the lock server's baseline and TLS pair from the shared host, and map.lua from this clone.

    The baseline already holds the private `xs` accounts, so a local hold never uses a shared account.
    On the shared host itself the files are copied from its home directory instead of over ssh.
    """
    private = STAGE / 'private'
    for directory in (STAGE, private, BASELINE_DIR):
        directory.mkdir(parents=True, exist_ok=True)
        directory.chmod(0o700)
    sources = {BASELINE_DIR: [f'kuluu-synthetic-provider/baseline/{path.name}' for path in baseline_files()],
               private: ['kuluu-trial/login.cert', 'kuluu-trial/login.key']}
    for target, paths in sources.items():
        if shared:
            try:
                for path in paths:
                    shutil.copy2(Path.home() / path, target)
            except OSError as error:
                raise LockError(f'could not copy {error.filename}; this host needs a lock baseline') from None
            continue
        remote = [f'{shared_ssh()}:{path}' for path in paths]
        if run_cmd(['scp', '-q', '-o', 'BatchMode=yes', *remote, str(target)]).returncode:
            raise LockError(f'could not copy {", ".join(remote)}; the shared host needs a lock baseline')
    for path in (*baseline_files(), private / 'login.cert', private / 'login.key'):
        path.chmod(0o600)
    shutil.copy2(ROOT / 'scripts/trial-server/map.lua', private / 'map.lua')
    pin = resolve('artifacts/network/login.cert', ROOT)
    if pin.exists() and pin.read_bytes() != (private / 'login.cert').read_bytes():
        raise LockError(f'{pin} differs from the shared host certificate; Kuluu would refuse the local server')


def ensure_meshes(shared=False):
    """Fill the mesh cache volumes from the shared map container when this host has none yet.

    On the shared host, record its own mesh volumes instead. The stack mounts them read-only.
    """
    if shared:
        (STAGE / 'meshes.json').write_text(json.dumps(SHARED_MESHES) + '\n')
        return
    for kind, volume in LOCAL_MESHES.items():
        if run_cmd(['docker', 'volume', 'inspect', volume], capture_output=True).returncode == 0:
            continue
        print(f'copying {kind} from the shared host into volume {volume} (once per host)')
        run_cmd(['docker', 'volume', 'create', volume], capture_output=True, check=True)
        # `docker cp <container>:<dir> -` writes a tar stream. The database image unpacks it into the volume.
        source = subprocess.Popen(['docker', '--context', SHARED_CONTEXT, 'cp', f'{SHARED_MAP}:/server/{kind}', '-'],
                                  stdout=subprocess.PIPE)
        unpack = subprocess.run(['docker', 'run', '--rm', '-i', '--user', 'root', '--entrypoint', 'tar',
                                 '-v', f'{volume}:/server/{kind}', DATABASE_IMAGE, '-x', '-C', '/server'],
                                stdin=source.stdout)
        source.stdout.close()
        if source.wait() or unpack.returncode:
            run_cmd(['docker', 'volume', 'rm', volume], capture_output=True)
            raise LockError(f'could not copy {kind} from Docker context {SHARED_CONTEXT}')


def local_acquire(args):
    owner = args.owner
    problem = inherited_owner_problem(owner)
    if problem:
        raise LockError(problem)
    if lock_holder() == owner:
        # The holder is about to use the stack, so its idle time starts again.
        if stack_present():
            started_marker().write_text(f'{time.time():.0f}\n')
        # Exit as a held slot, so `local any` moves on to the next slot.
        print(f'{owner} already holds {LOCK_RESOURCE}; extend it with '
              f'lease.py renew {LOCK_RESOURCE} --owner {owner}', file=sys.stderr)
        raise SystemExit(EXIT_SLOT_HELD)
    if getattr(args, 'settings', ''):
        os.environ['XI_SURVEY_SETTINGS'] = args.settings
        selected_settings(load_registry())
    # A new hold takes its zone list from its own arguments only. The slot's stage directory can still hold
    # the zones file of an earlier or current hold, and reading it would refuse a lazy acquire.
    os.environ['XI_SURVEY_ZONES'] = getattr(args, 'zones', '') or ''
    if os.environ['XI_SURVEY_ZONES']:
        selected_zones()
    try:
        mode = zone_mode(args)
    except ValueError as error:
        raise SystemExit(f'error: {error}') from None
    os.environ['XI_SURVEY_LAZY'] = '1' if mode == 'lazy' else '0'
    lazy_zones()
    source = getattr(args, 'source', 'baseline')
    snapshot = None if source in FROM_SOURCES else snapshot_dir(source)
    if snapshot and not baseline_files(snapshot)[0].exists():
        raise LockError(f'no snapshot {source!r} on this host; see `local snapshot list`')
    why = getattr(args, 'why', None) or 'other'
    lease_acquire(owner, args.ttl, args.wait_timeout, args.note)
    try:
        started = ensure_docker()
        shared = on_shared_host()
        # A holder that died can leave a stack behind. Keep its marker, so this hold still stops Docker.
        started = started or docker_marker().exists()
        if local_leftover():
            print('removing the stack a previous holder left')
            compose('down', '-v', '--remove-orphans', check=False)
            shutil.rmtree(STAGE, ignore_errors=True)
        disk_guard()
        fetch_private(shared)
        if started:
            docker_marker().write_text('started by synthetic_provider.py\n')
        ensure_meshes(shared)
        memory_guard()
        cpu_guard()
        began = time.time()
        stage(load_registry())
        if source == 'trial':
            seed_from_trial()
        else:
            restore_baseline(snapshot)
        ensure_zone_address()
        since = utc_now()
        compose('up', '-d')
        if not wait_map(since=since):
            raise LockError('map server did not become ready')
        if not login_probe():
            raise LockError('login probe failed: no successful login on the auth port')
        print(f'local server start seconds: {time.time() - began:.1f}')
        STAGE.mkdir(parents=True, exist_ok=True)
        started_marker().write_text(f'{time.time():.0f}\n')
        log_server('start', owner=owner, start_s=round(time.time() - began, 1), why=why, zones=mode)
    except BaseException:
        try:
            local_remove()
        finally:
            lease_release(owner)
        raise
    ports = f"{PORTS['auth']},{PORTS['data']},{PORTS['view']}"
    print(f'{LOCK_RESOURCE} held by {owner}; launch clients with --server-ports {ports} '
          f"(Kuluu: {ports},{PORTS['search']})")
    print(f'local slot {LOCAL_SLOT}: run later commands as `synthetic_provider.py local {LOCAL_SLOT} ...`')
    print(f'a slot with no logged-in client for {LOCAL_IDLE_MINUTES} min is released; acquire again when that happens')
    if mode == 'lazy':
        print('zones load at first entry; ships and transports do not run. If a trial needs them, release and '
              'acquire with --full, and record it: friction.py add --kind lazy-server')


def local_release(args):
    """Remove the local stack and free the lease. --force cleans up when nobody holds the lease."""
    held = require_holder(args.owner, args.force, 'release')
    local_remove(args.owner)
    if held and not lease_release(args.owner):
        print(f'{LOCK_RESOURCE} was not held by {args.owner}')
    print('local server removed')


def local_reap(args):
    """Remove a local stack whose lease is gone, because its holder died or its time ended."""
    if not local_leftover():
        return
    holder = lock_holder()
    if holder is not None:
        print(f'{LOCK_RESOURCE} is held by {holder}; nothing to reap')
        return
    print(f'removing the local stack in {STAGE}: no lease holds it')
    started = ensure_docker()
    if started:
        docker_marker().write_text('started by synthetic_provider.py\n')
    local_remove()


def local_idle_reap(args):
    """Release this slot when it has had no logged-in client for the idle limit, whoever holds it."""
    if not docker_up() or not stack_present():
        return
    idle = idle_seconds()
    limit = args.minutes * 60
    if idle is None or idle < limit:
        return
    holder = lock_holder()
    print(f'{LOCK_RESOURCE}: no logged-in client for {idle / 60:.0f} min; releasing it'
          + (f' from {holder}' if holder else ''))
    local_remove(holder or '', idle_s=idle, reaped='idle')
    if holder:
        lease_release(holder)


def snapshot_dir(name):
    if not SNAPSHOT_NAME.fullmatch(name) or name in FROM_SOURCES:
        raise LockError(f'bad snapshot name {name!r}: use 1 to 40 of a-z 0-9 . _ -, not {" or ".join(FROM_SOURCES)}')
    return SNAPSHOT_ROOT / name


def snapshot_save(args):
    """Save this slot's database as a named snapshot. Clients must log out first: the game services restart."""
    target = snapshot_dir(args.name)
    if baseline_files(target)[0].exists() and not args.force:
        raise LockError(f'snapshot {args.name!r} exists; use --force to replace it')
    require_holder(args.owner, False, 'save a snapshot')
    SNAPSHOT_ROOT.mkdir(parents=True, exist_ok=True)
    SNAPSHOT_ROOT.chmod(0o700)
    write_baseline(target)
    since = utc_now()
    compose('up', '-d')
    if not wait_map(since=since):
        raise LockError('map server did not become ready after the snapshot')
    print(f'snapshot {args.name!r} saved; start a slot from it with `local any lock acquire --from {args.name}`')


def snapshot_list(args):
    names = sorted(path.name for path in SNAPSHOT_ROOT.glob('*') if baseline_files(path)[0].exists())
    for name in names:
        dump = baseline_files(SNAPSHOT_ROOT / name)[0]
        saved = datetime.datetime.fromtimestamp(dump.stat().st_mtime).strftime('%Y-%m-%d %H:%M')
        print(f'{name:40} {dump.stat().st_size / 2**20:7.1f} MiB  {saved}')
    print(f'{len(names)} snapshots in {SNAPSHOT_ROOT}')


def snapshot_delete(args):
    target = snapshot_dir(args.name)
    if not target.exists():
        raise LockError(f'no snapshot {args.name!r}')
    shutil.rmtree(target)
    print(f'snapshot {args.name!r} deleted')


def add_snapshot_parser(sub):
    snapshot = sub.add_parser('snapshot', help="save, list or delete this host's local slot snapshots")
    group = snapshot.add_subparsers(dest='snapshot_command', required=True)
    owner = os.environ.get('BEADS_ACTOR')
    save = group.add_parser('save', help="dump this slot's database; the game services restart")
    save.add_argument('name')
    save.add_argument('--owner', default=owner, required=owner is None)
    save.add_argument('--force', action='store_true', help='replace an existing snapshot')
    save.set_defaults(func=snapshot_save)
    group.add_parser('list').set_defaults(func=snapshot_list)
    delete = group.add_parser('delete')
    delete.add_argument('name')
    delete.set_defaults(func=snapshot_delete)


FISHING_STOCK_MOB = 17186819  # Land_Crab_fished, West Ronfaure (zone 100)
FISHING_STOCK_RARITY, FISHING_STOCK_AREAID = 1000, 0
FISHING_FORCE_RARITY, FISHING_FORCE_AREAID = 60000, 1


def fishing_zone_range(mobid):
    """Return the zone id whose mob id range holds `mobid` (zone id times 4096 above 0x01000000)."""
    return (mobid - 0x1000000) // 4096


def fishing_stage_statements(mode, mobid, rarity=None, areaid=None):
    """Return the SQL that forces (apply) or restores (revert) one fishing_mob row.

    Apply sets a rarity that outweighs the fish rows plus a nonzero fishing area. Revert writes the
    given values, which default to the stock row.
    """
    if not isinstance(mobid, int) or mobid < 0x1000000:
        raise ValueError(f'mobid {mobid!r} is not a zone mob id')
    if mode == 'apply':
        rarity = FISHING_FORCE_RARITY if rarity is None else rarity
        areaid = FISHING_FORCE_AREAID if areaid is None else areaid
    elif mode == 'revert':
        rarity = FISHING_STOCK_RARITY if rarity is None else rarity
        areaid = FISHING_STOCK_AREAID if areaid is None else areaid
    else:
        raise ValueError(f'unknown mode {mode!r}')
    if not (isinstance(rarity, int) and 0 <= rarity <= 65535 and isinstance(areaid, int) and 0 <= areaid <= 255):
        raise ValueError('rarity must be 0..65535 and areaid 0..255')
    return [f'UPDATE fishing_mob SET rarity={rarity}, areaid={areaid} WHERE mobid={mobid};']


def parse_fishing_row(text):
    """Parse `mariadb -N` output of SELECT rarity,areaid into (rarity, areaid), or None when no row."""
    for line in text.splitlines():
        fields = line.split()
        if len(fields) == 2 and all(f.isdigit() for f in fields):
            return int(fields[0]), int(fields[1])
    return None


def fishing_saved_path(mobid):
    return STAGE / 'private' / f'fishing-mob-{mobid}.json'


def fishing_mob_row(args):
    """Stage or revert one fishing_mob row's rarity and area, then restart the map.

    LSB reads the rarity only for NM rows, and area 1 limits the row to one fishing area, so on a plain
    row such as the stock Land_Crab this target does not make a monster hook more likely. The
    `monster` target does.
    """
    mobid = args.mobid
    saved = fishing_saved_path(mobid)
    rarity = areaid = None
    if args.mode == 'revert' and not args.dry_run and not args.stock and saved.exists():
        rarity, areaid = json.loads(saved.read_text())
    statements = fishing_stage_statements(args.mode, mobid, rarity, areaid)
    restart = f'docker compose -p {PROJECT} restart map'
    if args.dry_run:
        print('\n'.join(statements + [restart]))
        return
    if args.mode == 'apply':
        row = parse_fishing_row(private_sql(f'SELECT rarity,areaid FROM fishing_mob WHERE mobid={mobid};',
                                            capture=True).stdout)
        if row is None:
            sys.exit(f'no fishing_mob row for mobid {mobid}; nothing staged')
        if not saved.exists():
            write_private(saved, json.dumps(list(row)))
    private_sql('\n'.join(statements))
    print(f'{args.mode}: {statements[0]}')
    if not args.no_restart:
        compose('restart', 'map')
        print('map restarted; relog both clients, then check GetMobByID before casting')
    if args.mode == 'revert' and saved.exists():
        saved.unlink()



FISHING_TARGETS = ('mob-row', 'monster', 'rodbreak', 'prep')
FISHING_ZONE = 100  # West Ronfaure; its five fishing_mob rows are crabs of level 10 to 40
FISHING_ROD, FISHING_BROKEN_ROD, FISHING_BAIT = 17391, 485, 17396  # Willow Fishing Rod, its broken rod, Little Worm
SHIM_MODULES_LABEL = 'kuluu.shim.modules'


def fishing_guard(args):
    """Refuse every write outside a local slot. The shared trial server and the lock server never qualify."""
    if args.dry_run:
        return
    if not (LOCAL and PROJECT.startswith('xi-local')):
        sys.exit('fishing-stage runs only on a local slot: use `local N fishing-stage ...`')


def fishing_save(path, state):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    write_private(path, json.dumps(state))


def fishing_sql(statements, args, note):
    """Print the statements on a dry run; otherwise run them on the slot database."""
    if args.dry_run:
        print(f'-- {note}')
        print('\n'.join(statements))
        return
    if statements:
        private_sql('\n'.join(statements))
    print(f'{note}: {len(statements)} statements')


def fishing_restart(args, why):
    if args.dry_run:
        print(f'docker compose -p {PROJECT} restart map')
    elif not args.no_restart:
        compose('restart', 'map')
        print(f'map restarted ({why}); log the clients in again')


def fishing_characters(names):
    """Look up each character as {'name', 'charid', 'quests' (hex)}. Exit if one is missing or logged in."""
    found = []
    for name in names:
        fishing_fixture.char_name(name)
        text = private_sql("SELECT c.charid AS charid, HEX(c.quests) AS quests, "
                           "(s.charid IS NOT NULL) AS online FROM chars c LEFT JOIN accounts_sessions s "
                           f"ON s.charid = c.charid WHERE c.charname = '{name}';", capture=True).stdout
        rows = fishing_fixture.parse_rows(text, ('charid', 'quests', 'online'))
        if not rows:
            sys.exit(f'no character {name} on this slot')
        row = rows[0]
        if row['online'] != '0':
            sys.exit(f'{name} is logged in; LSB saves quests and items at logout. Log out, then run again')
        found.append({'name': name, 'charid': int(row['charid']),
                      'quests': '' if row['quests'] == 'NULL' else row['quests']})
    return found


def fishing_monster(args):
    """Make every fishing_mob row of a zone a quest NM that the named characters have accepted.

    The rows and the quest blobs go back on revert. LSB loads fishing_mob at map start, so both
    directions restart the map.
    """
    zone = args.zone
    saved = STAGE / 'private' / f'fishing-monster-zone{zone}.json'
    log, quest = fishing_fixture.parse_quest(args.quest)
    if args.mode == 'revert':
        if args.dry_run and not saved.exists():
            print(f'-- revert reads {saved}; nothing is saved there')
            return
        if not saved.exists():
            sys.exit(f'nothing to revert: {saved} does not exist')
        state = json.loads(saved.read_text())
        if not args.dry_run:
            fishing_characters([c['name'] for c in state['chars']])  # refuses a logged-in character
        statements = fishing_fixture.monster_revert_statements(state['rows'])
        statements += [f"UPDATE chars SET quests=UNHEX('{c['quests']}') WHERE charid={c['charid']};"
                       for c in state['chars']]
        fishing_sql(statements, args, f'restore {len(state["rows"])} fishing_mob rows in zone {zone}')
        fishing_restart(args, 'fishing_mob reloads at start')
        if not args.dry_run:
            saved.unlink()
        return
    if not args.char and not args.dry_run:
        sys.exit('--char NAME is required: the quest must be accepted by the fishing character')
    statements = fishing_fixture.monster_apply_statements(zone, log, quest, args.mob_level)
    if args.dry_run:
        statements += [f"UPDATE chars SET quests=<quests with {log}:{quest} current> WHERE charname='{name}';"
                       for name in args.char]
        fishing_sql([fishing_fixture.monster_select(zone)] + statements, args, f'stage zone {zone} as quest NMs')
        fishing_restart(args, 'fishing_mob reloads at start')
        return
    if saved.exists():
        sys.exit(f'{saved} exists: a monster stage is already applied. Revert it first')
    rows = fishing_fixture.parse_rows(private_sql(fishing_fixture.monster_select(zone), capture=True).stdout,
                                      fishing_fixture.MONSTER_COLUMNS)
    if not rows:
        sys.exit(f'no enabled fishing_mob rows in zone {zone}; nothing staged')
    chars = fishing_characters(args.char)
    for char in chars:
        blob = fishing_fixture.quest_accept(bytes.fromhex(char['quests']), log, quest)
        statements.append(f"UPDATE chars SET quests=UNHEX('{blob.hex().upper()}') WHERE charid={char['charid']};")
    fishing_save(saved, {'zone': zone, 'quest': [log, quest], 'rows': rows,
                         'chars': [{k: c[k] for k in ('name', 'charid', 'quests')} for c in chars]})
    fishing_sql(statements, args, f'staged {len(rows)} rows in zone {zone} as quest {log}:{quest} NMs')
    fishing_restart(args, 'fishing_mob reloads at start')
    print('before each cast, despawn the fished crabs: a caught quest NM engages and stays alive')


def shim_image_modules(image):
    """The module file names that `build-image` recorded in the image label, or an empty set."""
    shown = run_cmd(['docker', 'image', 'inspect', '-f', '{{json .Config.Labels}}', image],
                    capture_output=True)
    if shown.returncode != 0:
        return set()
    labels = json.loads(shown.stdout or 'null') or {}
    return {name for name in labels.get(SHIM_MODULES_LABEL, '').split(',') if name}


def fishing_rodbreak(args):
    """Turn on or off the rod-break shim. It needs the image that build-image made with that module."""
    path = shim_config_path('fish-result')
    if args.mode == 'revert':
        if args.dry_run:
            print(f'rm -f {path}')
            return
        path.unlink(missing_ok=True)
        print('fish-result shim off: the stock lose, snap and break roll is back')
        return
    if args.dry_run:
        print(f'echo rodbreak > {path}')
        return
    manifest = STAGE / 'manifest.json'
    image = json.loads(manifest.read_text()).get('shim_image') if manifest.exists() else None
    module = 'synthetic_fish_result.cpp'
    if not image:
        sys.exit('the slot runs the stock image. Build one: build-image xi-survey-shim:<tag>, then '
                 'release the slot and acquire it again with XI_SURVEY_SHIM_IMAGE=<tag>')
    if module not in shim_image_modules(image):
        sys.exit(f'{image} has no {module}; build a new tag with build-image and acquire the slot with it')
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('rodbreak\n')
    print('fish-result shim on: every won fight ends in a rod break until revert')


def fishing_prep(args):
    """Free inventory slots, fill the equipped bait to 99 and add spare bait and rods; revert undoes it."""
    if not args.char:
        sys.exit('--char NAME is required')
    name = fishing_fixture.char_name(args.char[0])
    saved = STAGE / 'private' / f'fishing-prep-{name}.json'
    if args.mode == 'revert':
        if args.dry_run and not saved.exists():
            print(f'-- revert reads {saved}; nothing is saved there')
            return
        if not saved.exists():
            sys.exit(f'nothing to revert: {saved} does not exist')
        state = json.loads(saved.read_text())
        if not args.dry_run:
            fishing_characters([name])
        statements = fishing_fixture.inventory_revert_statements(state['charid'], state, FISHING_BROKEN_ROD)
        if state.get('rod_slot') is not None:
            statements.append(f"UPDATE char_inventory SET itemId={state['rod']}, quantity=1 "
                              f"WHERE charid={state['charid']} AND location=0 AND slot={state['rod_slot']} "
                              f"AND itemId={FISHING_BROKEN_ROD};")
        fishing_sql(statements, args, f'restore the inventory of {name}')
        if not args.dry_run:
            saved.unlink()
        return
    if args.dry_run:
        print(f'-- prep reads the inventory of {name}, frees {args.free} slots, sets the equipped bait to '
              f'{fishing_fixture.BAIT_STACK}, adds {args.spare_stacks} x {fishing_fixture.BAIT_STACK} item '
              f'{args.bait} and {args.spare_rods} x item {args.rod}; it saves {saved} for revert')
        return
    if saved.exists():
        sys.exit(f'{saved} exists: prep is already applied. Revert it first')
    charid = fishing_characters([name])[0]['charid']
    text = private_sql(f'SELECT inventory FROM char_storage WHERE charid={charid};', capture=True).stdout
    sizes = [line for line in text.splitlines() if line.strip().isdigit()]
    if not sizes:
        sys.exit(f'no char_storage row for {name}')
    rows = fishing_fixture.parse_rows(private_sql(
        'SELECT slot, itemId, quantity, bazaar, HEX(signature) AS sig, HEX(extra) AS extra FROM char_inventory '
        f'WHERE charid={charid} AND location=0 AND slot>0 ORDER BY slot;', capture=True).stdout,
        fishing_fixture.INVENTORY_COLUMNS)
    equip = fishing_fixture.parse_rows(private_sql(
        f'SELECT slotid, equipslotid FROM char_equip WHERE charid={charid} AND containerid=0;',
        capture=True).stdout, ('slotid', 'equipslotid'))
    slots = {int(row['equipslotid']): int(row['slotid']) for row in equip}
    by_slot = {int(row['slot']): row for row in rows}
    ammo = slots.get(fishing_fixture.SLOT_AMMO)
    ammo = ammo if ammo in by_slot and int(by_slot[ammo]['itemId']) == args.bait else None
    rod_slot = slots.get(fishing_fixture.SLOT_RANGED)
    rod_slot = rod_slot if rod_slot in by_slot and int(by_slot[rod_slot]['itemId']) == args.rod else None
    try:
        removed, inserted = fishing_fixture.inventory_plan(int(sizes[0]), rows, set(slots.values()), args.bait,
                                                           args.rod, args.free, args.spare_stacks, args.spare_rods)
    except ValueError as error:
        sys.exit(str(error))
    fishing_save(saved, {'charid': charid, 'removed': removed, 'inserted': inserted, 'rod': args.rod,
                         'rod_slot': rod_slot, 'ammo_slot': ammo,
                         'ammo_quantity': int(by_slot[ammo]['quantity']) if ammo else None})
    fishing_sql(fishing_fixture.inventory_apply_statements(charid, removed, inserted, ammo), args,
                f'prep {name}: removed {len(removed)} items, added {len(inserted)} spares'
                + ('' if ammo else '; no equipped bait, so equip one of the spare stacks'))


def cmd_fishing_stage(args):
    """Stage or revert a fishing fixture on the local slot database. See fishing_fixture.py for the reasons."""
    fishing_guard(args)
    target = getattr(args, 'target', 'mob-row')
    {'mob-row': fishing_mob_row, 'monster': fishing_monster, 'rodbreak': fishing_rodbreak,
     'prep': fishing_prep}[target](args)

SYNMOB_DEFAULT_POOL = 2385  # Leech: a plain, passive, level-agnostic base pool
SYNMOB_ID_BASE = 990000  # group and pool id are this plus the zone id; synmob.lua uses the same base


SYNRACE_ACT_INDEX = 1015  # race mob R uses act index 1015 + R; synmob.lua uses the same base
SYNRACE_MARK = '  # synmob race mobs'


def synmob_race_line(race, gear=()):
    """Return the GM line that spawns race mob `race` (1..8) with up to eight slot words head..ranged.

    Each word carries its slot tag in the top nibble, as in scripts/globals/garrison_data.lua.
    """
    if not (isinstance(race, int) and 1 <= race <= 8):
        raise ValueError(f'race {race!r} is not 1..8')
    if len(gear) > 8 or not all(isinstance(g, int) and 0 <= g <= 0xFFFF for g in gear):
        raise ValueError('gear is at most eight 16-bit slot words')
    return '!synmob ' + ','.join([f'r{race}'] + [f'{word:x}' for word in gear])


def synmob_race_zone_data(text, zone, face=1):
    """Return a zone's mobs.yaml `text` with one scripted level 1 mob for each player race. Idempotent.

    A dynamic entity cannot carry gear: the server marks it renamed, and each later update writes its name
    over look words 1 to 3 of a spawn packet that still waits in the queue. A zone mob is never renamed.
    """
    if not (isinstance(face, int) and 0 <= face <= 0xFF):
        raise ValueError(f'face {face!r} is not a byte')
    text = re.sub(rf'{SYNRACE_MARK} begin\n.*?{SYNRACE_MARK} end\n', '', text, flags=re.S)
    if text.count('\nspawns:\n') != 1:
        raise ValueError('mobs.yaml has no single spawns section')
    base = 0x1000000 | zone << 12 | SYNRACE_ACT_INDEX
    if any(f'  {base + race}:' in text for race in range(1, 9)):
        raise ValueError(f'zone {zone} already uses act indexes {SYNRACE_ACT_INDEX + 1}..{SYNRACE_ACT_INDEX + 8}')
    templates = ''.join(
        f'  Synrace_{race}:\n    id:      356\n    species: humes\n    attributes:\n'
        '      combat:\n        skill: great_axe\n'
        f'      render:\n        look:\n          type: equipped\n          race: {race}\n          face: {face}\n'
        '        entity_flags: 129\n        hitbox:       12\n'
        '      spawn:\n        type: [scripted]\n\n' for race in range(1, 9))
    spawns = ''.join(f'  {base + race}:\n    template: Synrace_{race}\n    at:       [1.000, 1.000, 1.000, 0]\n'
                     '    level:    [1, 1]\n' for race in range(1, 9))
    block = f'{SYNRACE_MARK} begin\n%s{SYNRACE_MARK} end\n'
    return text.replace('\nspawns:\n', '\n' + block % templates + 'spawns:\n' + block % spawns)


def zone_data_path(listing, zone):
    """Pick the zone's mobs.yaml from `path:  <mob id>:` lines, one or more for each file."""
    for line in listing.splitlines():
        path, _, key = line.partition(':')
        if int(key.strip(' :')) >> 12 & 0xFFF == zone:
            return path
    raise ValueError(f'the map image has no mob data for zone {zone}')


def seed_race_mobs(zone, face):
    """Add the race mobs to the zone data inside the slot's map container. The lock release drops the container."""
    container = f'{PROJECT}-map-1'
    listing = run_cmd(['docker', 'exec', container, 'sh', '-c',
                       "grep -HoE -m1 '^  [0-9]{8}:' /server/data/zones/*/mobs.yaml"],
                      capture_output=True, check=True).stdout
    path = zone_data_path(listing, zone)
    stock = run_cmd(['docker', 'exec', container, 'cat', path], capture_output=True, check=True).stdout
    with tempfile.TemporaryDirectory() as tmp:
        staged = Path(tmp) / 'mobs.yaml'
        staged.write_text(synmob_race_zone_data(stock, zone, face))
        staged.chmod(0o644)
        run_cmd(['docker', 'cp', str(staged), f'{container}:{path}'], capture_output=True, check=True)
    return path


def synmob_statements(zone, model, pool=SYNMOB_DEFAULT_POOL):
    """Return the SQL that gives `zone` one mob group whose pool copies `pool` with model id `model`.

    Existing rows from an earlier run are replaced. The pool copy keeps the stock pool unchanged.
    """
    if not (isinstance(zone, int) and 0 < zone < 1024):
        raise ValueError(f'zone {zone!r} is not a zone id')
    if not (isinstance(model, int) and 0 <= model <= 0xFFFF):
        raise ValueError(f'model {model!r} is not a 16-bit model id')
    if not (isinstance(pool, int) and 0 < pool < SYNMOB_ID_BASE):
        raise ValueError(f'pool {pool!r} is not a stock mob_pools id')
    row_id = SYNMOB_ID_BASE + zone
    # modelid is binary(20): two zero bytes, the model id little endian, then sixteen zero bytes.
    blob = (b'\0\0' + model.to_bytes(2, 'little') + bytes(16)).hex().upper()
    return [
        f'DELETE FROM mob_groups WHERE groupid={row_id};',
        f'DELETE FROM mob_pools WHERE poolid={row_id};',
        f'CREATE TEMPORARY TABLE synmob_pool SELECT * FROM mob_pools WHERE poolid={pool};',
        f"UPDATE synmob_pool SET poolid={row_id}, name='Synmob', packet_name='Synmob', modelid=UNHEX('{blob}'), "
        'aggro=1;',
        'INSERT INTO mob_pools SELECT * FROM synmob_pool;',
        'DROP TEMPORARY TABLE synmob_pool;',
        'INSERT INTO mob_groups (groupid,poolid,zoneid,name,respawntime,spawntype,dropid,HP,MP,allegiance) '
        f"VALUES ({row_id},{row_id},{zone},'Synmob',0,0,0,0,0,0);",
    ]


def parse_synmob_pos(text):
    """Parse `x,y,z` into three floats."""
    parts = text.split(',')
    if len(parts) != 3:
        raise ValueError(f'position {text!r} is not x,y,z')
    return tuple(float(part) for part in parts)


def fixture_sql_staging(registry, fixture_id):
    """Return the registry `sql_staging` statements of a fixture. Exit when the fixture has none."""
    statements = fixture(registry, fixture_id).get('sql_staging') or []
    if not statements:
        raise SystemExit(f'fixture {fixture_id} has no sql_staging')
    return list(statements)


def stage_fixture_target_error(local, project, holder, owner):
    """Return why stage-fixture must refuse this target, or None. Only a local slot held by `owner` qualifies."""
    if not (local and project.startswith('xi-local')):
        return 'stage-fixture runs only on a local slot: use `local N stage-fixture ...`'
    if holder != owner:
        return f'{LOCK_RESOURCE} is held by {holder or "nobody"}, not {owner}; refusing to stage'
    return None


def cmd_stage_fixture(args):
    """Apply a fixture's registry sql_staging to the held local slot database, then restart its map service."""
    statements = fixture_sql_staging(load_registry(), args.fixture)
    if args.dry_run:
        print('\n'.join(statements + [f'docker compose -p {PROJECT} restart map']))
        return
    error = stage_fixture_target_error(LOCAL, PROJECT, lock_holder() if LOCAL else None, args.owner)
    if error:
        sys.exit(error)
    private_sql(';\n'.join(statements) + ';')
    print(f'{args.fixture}: applied {len(statements)} sql_staging statements')
    if not args.no_restart:
        compose('restart', 'map')
        if not wait_map(since=utc_now()):
            sys.exit('map server did not become ready after the restart')
        print('map restarted; log the clients in again')


def cmd_synmob(args):
    """Seed a chosen model or the player-race mobs on a local slot, restart the map, and print the GM lines."""
    if not LOCAL and not args.dry_run:
        sys.exit('synmob runs only on a local slot: use `local N synmob ...`')
    race = getattr(args, 'race', None)
    if race is not None:
        statements = []
        lines = [synmob_race_line(race, [int(w, 0) for w in (args.gear or '').split(',') if w])]
    elif args.model is None:
        sys.exit('synmob needs --model or --race')
    else:
        statements = synmob_statements(args.zone, args.model, args.pool)
        lines = ['!synmob']
    if args.pos:
        x, y, z = parse_synmob_pos(args.pos)
        lines.insert(0, f'!pos {x:g} {y:g} {z:g} {args.zone}')
    lines.insert(0, f'!zone {args.zone}')
    restart = f'docker compose -p {PROJECT} restart map'
    if args.dry_run:
        print('\n'.join(statements + [restart]))
    else:
        if race is not None:
            print(f'seeded race mobs r1 to r8 with face {args.face} in {seed_race_mobs(args.zone, args.face)}')
        else:
            private_sql('\n'.join(statements))
            print(f'seeded group {SYNMOB_ID_BASE + args.zone} with model {args.model} from pool {args.pool}')
        if not args.no_restart:
            compose('restart', 'map')
            if not wait_map(since=utc_now()):
                sys.exit('map server did not become ready after the restart')
    print('Then relog both clients and run these GM lines, then chase and kill the mob; `!synmob off` removes it:')
    print('\n'.join(lines))


def local_status(args):
    lease_cli('list')
    if docker_up():
        compose('ps', check=False)
    print(f'local stack files: {"present" if local_leftover() else "none"} ({STAGE})')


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
    acquire.add_argument('--settings', default='',
                         help='comma-separated settings fixture ids to stage for this hold (registry kind settings-overlay)')
    if LOCAL:
        acquire.add_argument('--why', required=True, choices=LOCAL_REASONS,
                             help='what needs a private stack; work off this list belongs on the shared server')
        acquire.add_argument('--zones', default='',
                             help='comma-separated zone ids this hold loads; the map server then idles near '
                                  'one core less than with all 300 (measured, see MAP_SERVER_CORES)')
        acquire.add_argument('--lazy', action='store_true',
                             help='the default: xi_map --lazy loads a zone at its first entry and keeps it loaded; '
                                  'no ships or transports run. Pass it to override a cause that starts every zone')
        acquire.add_argument('--full', action='store_true',
                             help='start every zone, as the shared server does; the default for --why '
                                  + ' and '.join(FULL_REASONS))
        acquire.add_argument('--from', dest='source', default='baseline',
                             help='start from the lock baseline (default), a snapshot name, or `trial`: '
                                  'a read-only copy of xi-trial')
    acquire.set_defaults(func=local_acquire if LOCAL else lock_acquire)
    release = group.add_parser('release', help='reset the database to baseline, stop, release')
    owned(release)
    release.add_argument('--force', action='store_true',
                         help='clean up an orphaned stack when no one holds the lock')
    release.set_defaults(func=local_release if LOCAL else lock_release)
    if LOCAL:
        group.add_parser('reap', help='remove a local stack whose lease is gone').set_defaults(func=local_reap)
        idle = group.add_parser('idle-reap', help='release a local stack that no client has used for the idle limit')
        idle.add_argument('--minutes', type=float, default=LOCAL_IDLE_MINUTES)
        idle.set_defaults(func=local_idle_reap)
    else:
        baseline = group.add_parser('baseline', help='record the baseline dump from the seeded database')
        owned(baseline)
        baseline.add_argument('--force', action='store_true')
        baseline.set_defaults(func=lock_baseline)
    group.add_parser('status').set_defaults(func=local_status if LOCAL else lock_status)


def forward_command(argv):
    """Build the ssh command that runs this script with `argv` on the host that runs xi-trial."""
    target = os.environ.get('KULUU_LOCK_SSH') or DEFAULT_SSH
    clone = os.environ.get('KULUU_LOCK_CLONE') or DEFAULT_CLONE
    # NO_FORWARD stops the remote copy from forwarding back if its own docker check fails.
    prefix = 'KULUU_LOCK_NO_FORWARD=1 '
    if os.environ.get('BEADS_ACTOR'):
        prefix += f'BEADS_ACTOR={shlex.quote(os.environ["BEADS_ACTOR"])} '
    remote = (f'cd {shlex.quote(clone)} && {prefix}python3 scripts/synthetic_provider.py '
              + ' '.join(shlex.quote(arg) for arg in argv))
    # -tt gives the remote command a terminal, so a closed local session sends it SIGHUP.
    return ['ssh', '-tt', target, remote]


def should_forward(argv):
    if LOCAL or os.environ.get('KULUU_LOCK_NO_FORWARD') == '1' or not argv or argv[0] not in FORWARDED_COMMANDS:
        return False
    try:
        return run_cmd(['docker', 'inspect', TRIAL_DB], capture_output=True).returncode != 0
    except OSError:
        return True


def local_dispatch(argv):
    """Run a `local [SLOT|any] ...` command. The instance names are bound at import, so run again with them set."""
    slot = None
    if argv[:1] and (argv[0].isdigit() or argv[0] == 'any'):
        slot, argv = argv[0], argv[1:]
    script = [sys.executable, str(Path(__file__).resolve()), *argv]

    def env(n):
        return {**os.environ, 'XI_SURVEY_LOCAL': '1', 'XI_LOCAL_SLOT': str(n)}

    if slot is None and argv[:2] in (['lock', 'reap'], ['lock', 'idle-reap']):
        sys.exit(max(subprocess.run(script, env=env(n)).returncode for n in range(LOCAL_SLOTS)))
    if slot == 'any':
        if argv[:2] != ['lock', 'acquire']:
            sys.exit('`local any` works only with `lock acquire`; name the slot for other commands')
        if '--help' not in argv and '-h' not in argv:
            for n in range(LOCAL_SLOTS):  # free the slots that nobody uses before this hold takes a new one
                subprocess.run([*script[:2], 'lock', 'idle-reap'], env=env(n))
        for n in range(LOCAL_SLOTS):
            code = subprocess.run(script, env=env(n)).returncode
            if code != EXIT_SLOT_HELD:
                sys.exit(code)
        sys.exit(f'every local slot 0..{LOCAL_SLOTS - 1} is held on this host')
    os.execve(sys.executable, script, env(slot or 0))


def main():
    link_beads(ROOT)
    if sys.argv[1:2] == ['local']:
        local_dispatch(sys.argv[2:])
    if LOCAL and sys.argv[1:2] in (['seed'], ['up']):
        sys.exit('a local server starts only through `local lock acquire`')
    if should_forward(sys.argv[1:]):
        sys.exit(subprocess.run(forward_command(sys.argv[1:])).returncode)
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
    inject = sub.add_parser('inject-command', help='print the GM commands that inject packet fixtures')
    inject.add_argument('fixture', nargs='+')
    inject.add_argument('--delay', type=float, help='schedule the injections after this many seconds with one !exec timer')
    inject.set_defaults(func=cmd_inject_command)
    render = sub.add_parser('render', help='write a fixture with run-time ids or fields patched in')
    render.add_argument('fixture')
    render.add_argument('--id', type=lambda v: int(v, 0), help='UniqueNo (offset 4) of the live actor')
    render.add_argument('--index', type=lambda v: int(v, 0), help='ActIndex (offset 8) of the live actor')
    render.add_argument('--pos', type=float, nargs=3, metavar=('X', 'Y', 'Z'), help='live position for the Position block')
    render.add_argument('--dir', type=lambda v: int(v, 0), default=0, help='direction byte at offset 11')
    render.add_argument('--set', action='append', default=[], help='OFFSET:TYPE=VALUE patch, repeatable; TYPE cstr writes ASCII text and a zero byte')
    render.add_argument('--bit', action='append', default=[], help='OFFSET:BIT=0|1 single-bit patch, repeatable')
    render.add_argument('--field', action='append', default=[], help='BITOFFSET:WIDTH=VALUE packed-field patch for bit-packed packets such as 0x028, repeatable')
    render.add_argument('--base', help='captured packet in hex; replaces the recipe, then probe fields and patches apply')
    render.add_argument('--name', help='output name under the staged packet directory (default FIXTURE-rendered)')
    render.add_argument('--out', help='write to this absolute path instead')
    render.set_defaults(func=cmd_render)
    crowd = sub.add_parser('crowd', help='write 0x00D spawn packets for N fake PCs and print the inject lines')
    crowd.add_argument('--count', type=int, default=48, help='number of fake PCs (default 48)')
    crowd.add_argument('--center', type=float, nargs=3, default=(0.0, 0.0, 0.0), metavar=('X', 'Y', 'Z'),
                       help="the viewer's position in world axes; the crowd spirals around it")
    crowd.add_argument('--spacing', type=float, default=1.5, help='spiral radius step in yalms (default 1.5)')
    crowd.add_argument('--id-base', type=lambda v: int(v, 0), default=900000, help='UniqueNo of the first fake PC')
    crowd.add_argument('--index-base', type=lambda v: int(v, 0), default=0x600, help='ActIndex of the first fake PC')
    crowd.add_argument('--out', help='write to this absolute directory instead of the staged packet directory')
    crowd.set_defaults(func=cmd_crowd)
    encode = sub.add_parser('encode', help='print the encoded packet as hex')
    encode.add_argument('fixture')
    encode.set_defaults(func=cmd_encode)
    synmob = sub.add_parser('synmob', help='seed a killable dynamic mob with a chosen model on a local slot')
    synmob.add_argument('--zone', type=int, required=True)
    synmob.add_argument('--model', type=int, help='monster model id; use --race for a player-race look')
    synmob.add_argument('--race', type=int, 
                        help='seed one mob for each player race and print the line for this one: 1..8 Hume M/F, '
                             'Elvaan M/F, Taru M/F, Mithra, Galka')
    synmob.add_argument('--face', type=int, default=1, help='face byte of every race mob')
    synmob.add_argument('--gear', help='up to eight comma separated slot words head..ranged for the printed --race line; write hex as 0x6042')
    synmob.add_argument('--pool', type=int, default=SYNMOB_DEFAULT_POOL, help='stock mob_pools id to copy')
    synmob.add_argument('--pos', help='x,y,z for the !pos line the tool prints')
    synmob.add_argument('--dry-run', action='store_true', help='print the SQL and restart command only')
    synmob.add_argument('--no-restart', action='store_true')
    synmob.set_defaults(func=cmd_synmob)
    staged = sub.add_parser('stage-fixture', help="apply a fixture's registry sql_staging to a held local slot, restart map")
    staged.add_argument('fixture')
    staged.add_argument('--owner', default=os.environ.get('BEADS_ACTOR'), required=os.environ.get('BEADS_ACTOR') is None)
    staged.add_argument('--dry-run', action='store_true', help='print the SQL and restart command only')
    staged.add_argument('--no-restart', action='store_true')
    staged.set_defaults(func=cmd_stage_fixture)
    sql = sub.add_parser('sql', help='run SQL on the private database only')
    sql.add_argument('statement')
    sql.set_defaults(func=lambda a: private_sql(a.statement))
    fish = sub.add_parser('fishing-stage', help='stage or revert a fishing result fixture on a local slot')
    fish.add_argument('mode', choices=['apply', 'revert'])
    fish.add_argument('target', nargs='?', default='mob-row', choices=FISHING_TARGETS,
                      help='mob-row: one row rarity and area (legacy); monster: quest NM rows, needs --char; '
                           'rodbreak: the fish-result shim; prep: inventory and bait, needs --char')
    fish.add_argument('--mobid', type=int, default=FISHING_STOCK_MOB)
    fish.add_argument('--char', action='append', default=[], help='character name, repeatable for monster')
    fish.add_argument('--zone', type=int, default=FISHING_ZONE)
    fish.add_argument('--quest', default='%d:%d' % fishing_fixture.DEFAULT_QUEST, help='LOG:QUEST for monster')
    fish.add_argument('--mob-level', type=int, default=10)
    fish.add_argument('--bait', type=int, default=FISHING_BAIT)
    fish.add_argument('--rod', type=int, default=FISHING_ROD)
    fish.add_argument('--free', type=int, default=10, help='empty slots left after prep')
    fish.add_argument('--spare-stacks', type=int, default=2)
    fish.add_argument('--spare-rods', type=int, default=3)
    fish.add_argument('--dry-run', action='store_true', help='print the SQL and restart command only')
    fish.add_argument('--no-restart', action='store_true')
    fish.add_argument('--stock', action='store_true', help='revert to the stock values, not the saved row')
    fish.set_defaults(func=cmd_fishing_stage)
    shim = sub.add_parser('shim', help='enable, disable or list server-side shims (needs the shim image)')
    shim_sub = shim.add_subparsers(dest='shim_command', required=True)
    owner = os.environ.get('BEADS_ACTOR')
    enable = shim_sub.add_parser('enable', help='answer a client request with a shim fixture')
    enable.add_argument('fixture')
    enable.add_argument('--code', type=int, help='loginErrors code for a lobby-error fixture')
    enable.add_argument('--owner', default=owner, required=owner is None)
    enable.set_defaults(func=shim_enable)
    disable = shim_sub.add_parser('disable', help='restore the stock answers')
    disable.add_argument('--owner', default=owner, required=owner is None)
    disable.set_defaults(func=shim_disable)
    shim_sub.add_parser('status').set_defaults(func=shim_status)
    build = sub.add_parser('build-image', help='build the derived LSB image that holds the shims')
    build.add_argument('tag', help='image tag, for example xi-survey-shim:73e01519')
    build.add_argument('--platform', default='linux/amd64', help='target platform; the stack images are amd64')
    build.add_argument('--stock', action='store_true', help='build the pinned revision without shim patches or modules')
    build.set_defaults(func=build_image)
    add_lock_parser(sub)
    if LOCAL:
        add_snapshot_parser(sub)
    args = parser.parse_args()
    # Turn SIGTERM and SIGHUP into SystemExit, so a killed lock acquire still stops its stack and releases.
    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, lambda number, frame: sys.exit(128 + number))
    args.func(args)


if __name__ == '__main__':
    main()
