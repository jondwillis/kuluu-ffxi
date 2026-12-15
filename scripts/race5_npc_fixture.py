#!/usr/bin/env python3
"""Put an equipped race-5 NPC with a natural patrol in front of Kuluu on a local server slot.

The subject is Zon-Fobun (id 17739841, index 65, Bastok Markets, zone 235), the NPC of the recorded
reference captures npc-patrol-*-v4..v9 (docs/remote-npc-motion-observations.md). The server image
3177d4f6 publishes it in /server/data/zones/bastok_markets/npcs.yaml with an equipped race-5 look,
and its Zon-Fobun.lua patrols between two nodes. It is static and unrenamed, so the rename overwrite
of kuluu-next-48rn does not touch its look. The fixture adds no entity and changes no world state:
it moves one offline character next to the patrol and checks what Kuluu publishes.

  plan                               print the fixture plan as JSON
  setup --slot N --character NAME    save the character's position row, then place it (offline only)
  check --key-drive HOST:PORT        sample Kuluu's entity table; exit 1 unless the predicate holds
  cleanup --slot N --character NAME  write the saved position row back (offline only)

setup and cleanup work only on a local slot (`synthetic_provider.py local N`), never on xi-trial.
"""

import argparse
import json
import math
import re
import socket
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROVIDER = ROOT / 'scripts/synthetic_provider.py'
ZONE = 235
NPC_ID = 17739841
ACT_INDEX = 65
RACE = 5
# head, body, hands, legs, feet, main, sub, ranged, as npcs.yaml and the v6 spawn packet carry them.
LOOK = (4114, 8210, 12288, 16402, 20498, 24576, 28672, 0)
# Zon-Fobun.lua path nodes as (x, height, y); the NPC waits 4000 ms at each.
ROUTE = ((-242.254, -2.0, 61.679), (-240.300, -2.0, 65.194))
NODE_WAIT_MS = 4000
# Readability's pose in the v6 capture, facing west at the route (rot 128).
STAND = (-236.0, -2.0, 64.0, 128)
NODE_TOLERANCE = 0.5
CHAR_COLUMNS = ('pos_zone', 'pos_prevzone', 'pos_x', 'pos_y', 'pos_z', 'pos_rot')


def plan():
    """The fixture identity, inputs and lifecycle as one JSON-ready dict."""
    return {
        'fixture': 'race5-npc-zon-fobun-235',
        'provenance': 'LSB-produced natural patrol on a local slot (not a synthetic provider fixture)',
        'subject': {'id': NPC_ID, 'act_index': ACT_INDEX, 'name': 'Zon-Fobun', 'zone': ZONE},
        'look': {'kind': 'equipped', 'race': RACE, 'face': 15, 'slots': list(LOOK)},
        'route': {'nodes': [list(n) for n in ROUTE], 'wait_ms': NODE_WAIT_MS, 'source': 'server Zon-Fobun.lua'},
        'stand': list(STAND),
        'input': 'none: the server patrol moves the NPC; the client stands still',
        'mutation': 'chars position row of the placed character on the local slot only; restored by cleanup',
        'cleanup': ['stop_client.py --key-drive PORT', f'{Path(__file__).name} cleanup --slot N --character NAME',
                    'synthetic_provider.py local N lock release'],
    }


def provider(slot, *args):
    """Run synthetic_provider.py on local slot `slot` and return its stdout."""
    if not isinstance(slot, int) or not 0 <= slot < 8:
        raise SystemExit('a local slot 0..7 is required; this fixture never runs on xi-trial')
    result = subprocess.run([sys.executable, str(PROVIDER), 'local', str(slot), *args],
                            capture_output=True, text=True)
    if result.returncode:
        raise SystemExit(f'synthetic_provider local {slot} {args[0]} failed: {result.stderr.strip()}')
    return result.stdout


def sql_rows(output):
    """Parse mariadb batch output (a header line, then tab-separated rows) into dicts."""
    lines = [line for line in output.splitlines() if line.strip()]
    if not lines:
        return []
    header = lines[0].split('\t')
    return [dict(zip(header, line.split('\t'))) for line in lines[1:]]


def safe_name(name):
    if not re.fullmatch(r'[A-Za-z]{3,15}', name):
        raise SystemExit(f'{name!r} is not a character name')
    return name


def require_offline(slot, name):
    rows = sql_rows(provider(slot, 'sql', 'SELECT COUNT(*) AS n FROM accounts_sessions s JOIN chars c '
                                          f"ON c.charid=s.charid WHERE c.charname='{name}';"))
    if not rows or rows[0]['n'] != '0':
        raise SystemExit(f'{name} is online on slot {slot}; the logout save would overwrite the row')


def read_position(slot, name):
    rows = sql_rows(provider(slot, 'sql', f"SELECT {','.join(CHAR_COLUMNS)} FROM chars WHERE charname='{name}';"))
    if len(rows) != 1:
        raise SystemExit(f'expected one character {name} on slot {slot}, found {len(rows)}')
    return rows[0]


def restore_statement(name, row):
    """The UPDATE that writes a saved position row back. Values are checked as numbers first."""
    values = []
    for column in CHAR_COLUMNS:
        text = row[column]
        float(text)
        values.append(f'{column}={text}')
    return f"UPDATE chars SET {', '.join(values)} WHERE charname='{name}';"


def place_statement(name):
    """The UPDATE that stands the character at STAND in zone 235, as `synthetic_provider.py place` does."""
    x, height, y, rot = STAND
    return (f"UPDATE chars SET pos_zone={ZONE}, pos_prevzone={ZONE}, pos_x={x}, pos_y={height}, pos_z={y}, "
            f"pos_rot={rot} WHERE charname='{name}';")


def state_path(args):
    return Path(args.state) if args.state else ROOT / f'build/race5-npc-fixture-slot{args.slot}-{args.character}.json'


def cmd_setup(args):
    name = safe_name(args.character)
    path = state_path(args)
    if path.exists():
        raise SystemExit(f'{path} exists: run cleanup first, or the saved original would be lost')
    require_offline(args.slot, name)
    original = read_position(args.slot, name)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({'slot': args.slot, 'character': name, 'original': original,
                                'saved_unix': time.time()}, indent=1) + '\n')
    provider(args.slot, 'sql', place_statement(name))
    placed = read_position(args.slot, name)
    if int(placed['pos_zone']) != ZONE:
        raise SystemExit(f'place left {name} in zone {placed["pos_zone"]}; the saved row is in {path}')
    print(json.dumps({'saved': str(path), 'original': original, 'placed': placed}))


def cmd_cleanup(args):
    name = safe_name(args.character)
    path = state_path(args)
    saved = json.loads(path.read_text())
    if saved['slot'] != args.slot or saved['character'] != name:
        raise SystemExit(f'{path} belongs to slot {saved["slot"]} character {saved["character"]}')
    require_offline(args.slot, name)
    provider(args.slot, 'sql', restore_statement(name, saved['original']))
    now = read_position(args.slot, name)
    if any(float(now[c]) != float(saved['original'][c]) for c in CHAR_COLUMNS):
        raise SystemExit(f'restore mismatch: {now} differs from {saved["original"]}; {path} kept')
    path.unlink()
    print(json.dumps({'restored': now}))


def key_drive_entities(stream, conn):
    conn.sendall(b'{"query":"entities"}\n')
    while True:
        line = stream.readline()
        if not line:
            raise SystemExit('key-drive closed the connection')
        reply = json.loads(line)
        if reply.get('query') == 'entities':
            return reply


def classify(samples):
    """Evaluate the equipped race-5 and movement predicate over subject samples.

    Each sample is the subject's entity entry, or None when the table lacked it. `pos` uses Kuluu's
    snapshot axes: x and y horizontal, z height.
    """
    seen = [s for s in samples if s is not None]
    result = {'samples': len(samples), 'present': len(seen)}
    if not seen:
        return {**result, 'equipped_race5': False, 'moving': False, 'pass': False}
    looks = {json.dumps(s.get('model'), sort_keys=True) for s in seen}
    model = seen[-1].get('model')
    equipped = (len(looks) == 1 and isinstance(model, dict) and model.get('race') == RACE
                and tuple(model.get('look') or ()) == LOOK and all(s.get('act_index') == ACT_INDEX for s in seen))
    points = [(s['pos']['x'], s['pos']['y']) for s in seen]
    path = sum(math.dist(a, b) for a, b in zip(points, points[1:]))
    nearest = [min(math.dist(p, (n[0], n[2])) for p in points) for n in ROUTE]
    distinct = len({(round(x, 3), round(y, 3)) for x, y in points})
    moving = distinct > 2 and path > 1.0
    return {**result, 'model': model, 'look_variants': len(looks), 'equipped_race5': equipped,
            'distinct_positions': distinct, 'path_yalms': round(path, 3),
            'nearest_to_nodes': [round(d, 3) for d in nearest], 'moving': moving,
            'reached_both_nodes': all(d <= NODE_TOLERANCE for d in nearest),
            'pass': equipped and moving and all(d <= NODE_TOLERANCE for d in nearest)}


def cmd_check(args):
    host, port = args.key_drive.rsplit(':', 1)
    conn = socket.create_connection((host, int(port)), timeout=10)
    stream = conn.makefile('r')
    rows, start = [], time.monotonic()
    while time.monotonic() - start < args.duration:
        reply = key_drive_entities(stream, conn)
        found = [e for e in reply.get('entities', []) if e.get('id') == NPC_ID]
        if len(found) > 1:
            raise SystemExit(f'{len(found)} entities share id {NPC_ID}')
        rows.append({'t': round(time.monotonic() - start, 3), 'status': reply.get('status'),
                     'subject': found[0] if found else None})
        time.sleep(args.interval)
    conn.close()
    verdict = classify([r['subject'] for r in rows])
    if args.out:
        Path(args.out).write_text(json.dumps({'plan': plan(), 'verdict': verdict, 'rows': rows}, indent=1) + '\n')
    print(json.dumps(verdict))
    return 0 if verdict['pass'] else 1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('plan', help='print the fixture plan as JSON')
    for name, func in (('setup', cmd_setup), ('cleanup', cmd_cleanup)):
        cmd = sub.add_parser(name)
        cmd.add_argument('--slot', type=int, required=True, help='local server slot from `local any lock acquire`')
        cmd.add_argument('--character', required=True)
        cmd.add_argument('--state', help='saved position file (default build/race5-npc-fixture-slotN-NAME.json)')
        cmd.set_defaults(func=func)
    check = sub.add_parser('check')
    check.add_argument('--key-drive', required=True, help='Kuluu FFXI_KEY_DRIVE address, HOST:PORT')
    check.add_argument('--duration', type=float, default=30.0, help='seconds to sample; a patrol leg and wait take about 9 s')
    check.add_argument('--interval', type=float, default=0.25)
    check.add_argument('--out', help='write the samples and verdict as JSON')
    check.set_defaults(func=cmd_check)
    args = parser.parse_args(argv)
    if args.command == 'plan':
        print(json.dumps(plan(), indent=1))
        return 0
    return args.func(args) or 0


if __name__ == '__main__':
    sys.exit(main())
