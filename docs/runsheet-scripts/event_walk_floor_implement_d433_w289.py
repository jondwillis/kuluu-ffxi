#!/usr/bin/env python3
"""Count the constant 0x1F walk goals of each event that have no zone floor under them.

The input is the output of `event_walk_scan_implement_d433_w289.py`. A goal has a
floor when a collision triangle of the zone model, or of a scene map that the event
loads, crosses its column from 2 yalms
above the goal to the zone's downward reach under it. This is an approximation of
`kuluu/src/view_native/event_ground.rs`: it takes faces of either winding, ignores
the door and lift boxes that stop a hold, and tests goals only, not the steps
between them. A floorless goal marks a walk to check on screen, not a failure.

    python3 docs/runsheet-scripts/event_walk_floor_implement_d433_w289.py \
        --game build/game-installs/30261102_0 --walks build/<actor>/walks.json \
        --output build/<actor>/floor.json
"""
import argparse
import json
import math
import re
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts'))

from event_dat_flag_scan import Install

CELL = 8.0
WORLD_LIMIT = 5000.0
START_ABOVE, DOWN = 2.0, 50.0
# kuluu-render-gfx/src/dat_mzb.rs `RemoteGroundWindow::for_zone`.
DOWN_BY_ZONE = {42: 3.0, 185: 7.0, 186: 7.0, 187: 3.0, 188: 4.8}
SHORT_START = {149: 0.5}


def key_table():
    source = (ROOT / 'ffxi-dat/src/mmb/keys.rs').read_text()
    body = source.split('KEY_TABLE: [u8; 256] = [', 1)[1].split('];', 1)[0]
    return [int(value, 16) for value in re.findall(r'0x[0-9A-Fa-f]{2}', body)]


def u32(data, at):
    return struct.unpack_from('<I', data, at)[0]


def mzb_chunk(data):
    at = 0
    while at + 16 <= len(data):
        value = u32(data, at + 4)
        size = ((value >> 7) & 0x7FFFF) * 16
        if size < 16:
            return None
        if value & 0x7F == 0x1C:
            return bytearray(data[at + 16:at + size])
        at += size
    return None


def decrypt(body, keys):
    """The collision part of `ffxi_dat::mzb::decrypt`; placement names stay encrypted."""
    if body[3] < 27:
        return body
    count = u32(body, 0) & 0x00FFFFFF
    key, step, position = keys[body[7] ^ 0xFF], 0, 0
    while position < count:
        piece = ((key >> 4) & 7) + 16
        if key & 1 and position + piece < count:
            for at in range(8 + position, min(8 + position + piece, len(body))):
                body[at] ^= 0xFF
        step += 1
        key += step
        position += piece
    return body


def placements(body):
    """(matrix offset, mesh offset) of every placement in the collision grid."""
    table = u32(body, 8)
    if not table:
        return set()
    grid = u32(body, table + 0x10)
    cells = (body[0x0C] * (body[0x0E] // 4)) * (body[0x0D] * (body[0x0F] // 4))
    found = set()
    if not grid:
        return found
    for cell in range(cells):
        entry = u32(body, grid + cell * 4)
        if not entry or entry >= len(body):
            continue
        words = []
        while entry + 4 <= len(body) and u32(body, entry) and len(words) < 4096:
            words.append(u32(body, entry))
            entry += 4
        for i in range(1, len(words) - 1, 2):
            matrix, mesh = words[i], words[i + 1]
            if matrix + 64 <= len(body) and mesh + 16 <= len(body):
                found.add((matrix, mesh))
    return found


def triangles(body):
    meshes = {}
    for matrix, mesh in placements(body):
        if mesh not in meshes:
            vertices, normals, indices, count = *struct.unpack_from('<III', body, mesh), struct.unpack_from('<H', body, mesh + 12)[0]
            points = [struct.unpack_from('<fff', body, vertices + 12 * i) for i in range((normals - vertices) // 12)]
            faces = []
            for i in range(count):
                a, b, c = struct.unpack_from('<HHH', body, indices + 8 * i)
                faces.append((a & 0x7FFF, b & 0x3FFF, c & 0x3FFF))
            meshes[mesh] = points, faces
        points, faces = meshes[mesh]
        m = struct.unpack_from('<16f', body, matrix)
        placed = [(m[0] * x + m[4] * y + m[8] * z + m[12],
                   m[1] * x + m[5] * y + m[9] * z + m[13],
                   m[2] * x + m[6] * y + m[10] * z + m[14]) for x, y, z in points]
        for face in faces:
            if max(face) < len(placed):
                yield tuple(placed[i] for i in face)


class Floor:
    def __init__(self, tris):
        self.cells = {}
        self.count = 0
        for tri in tris:
            self.count += 1
            xs, zs = [v[0] for v in tri], [v[2] for v in tri]
            # A placement with a corrupt matrix would fill the grid without end.
            if not all(math.isfinite(v) and abs(v) < WORLD_LIMIT for v in xs + zs):
                continue
            for gx in range(math.floor(min(xs) / CELL), math.floor(max(xs) / CELL) + 1):
                for gz in range(math.floor(min(zs) / CELL), math.floor(max(zs) / CELL) + 1):
                    self.cells.setdefault((gx, gz), []).append(tri)

    def heights(self, x, z):
        for (ax, ay, az), (bx, by, bz), (cx, cy, cz) in self.cells.get((math.floor(x / CELL), math.floor(z / CELL)), ()):
            area = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz)
            if abs(area) < 1e-9:
                continue
            u = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / area
            v = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / area
            if u >= -1e-6 and v >= -1e-6 and u + v <= 1 + 1e-6:
                yield u * ay + v * by + (1 - u - v) * cy

    def under(self, x, z, y, zone):
        """Height grows downward."""
        above, down = SHORT_START.get(zone, START_ABOVE), DOWN_BY_ZONE.get(zone, DOWN)
        return any(y - above <= h < y + down for h in self.heights(x, z))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--game', required=True)
    ap.add_argument('--walks', required=True)
    ap.add_argument('--output', required=True)
    ap.add_argument('zones', nargs='*', type=int)
    args = ap.parse_args()
    install, keys, floors, out = Install(args.game), key_table(), {}, []

    def load(file_id):
        floor = floors.pop(file_id, None)
        if floor is None:
            path = install.resolve(file_id)
            body = mzb_chunk(path.read_bytes()) if path else None
            floor = Floor(triangles(decrypt(body, keys)) if body else ())
            print(file_id, floor.count, flush=True)
        floors[file_id] = floor
        # A zone model takes hundreds of megabytes here, so only the latest few stay.
        if len(floors) > 4:
            del floors[next(iter(floors))]
        return floor

    for walk in json.loads(Path(args.walks).read_text()):
        zone = walk['zone']
        if zone >= 1000 or (args.zones and zone not in args.zones):
            continue
        # While a scene map is loaded the host answers from its model, so a goal needs a floor in one of them.
        files = [zone + 100 if zone < 256 else zone + 83635]
        files += [m + 100 if m < 600 else m + 83191 for m in walk['maps']]
        models = [floor for floor in map(load, files) if floor.count]
        goals = [(actor, goal) for actor, found in walk['walkers'].items() for goal in found if None not in goal]
        missing = [(actor, goal) for actor, goal in goals
                   if models and not any(floor.under(goal[0], goal[1], goal[2], zone) for floor in models)]
        out.append({'zone': zone, 'event': walk['event'], 'maps': walk['maps'], 'walkers': len(walk['walkers']),
                    'goals': len(goals), 'floorless': missing})
    Path(args.output).write_text(json.dumps(out) + '\n')
    print(f"{len(out)} events, {sum(bool(e['floorless']) for e in out)} with a floorless goal")


if __name__ == '__main__':
    main()
