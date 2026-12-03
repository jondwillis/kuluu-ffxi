#!/usr/bin/env python3
"""List convex vertical obstacles in a zone's collision mesh for wall-slide trials.

Reads triangles from `ffxi-dat/examples/collision-triangles.rs` (zone
coordinates, read-only from the install), groups near-vertical faces into
connected components, fits a circle to each footprint and prints candidates
with a walk-in pose. Nothing from the game is written to the repository.

    python3 scripts/collision_obstacles.py ZONE [--triangles FILE] [--json OUT]

The rotation byte convention is an assumption (0 = +x, increasing toward -z,
256 per turn). Confirm it by walking the pose in Kuluu before a paired trial.
"""
import argparse
import json
import math
import os
import subprocess
import sys
from collections import defaultdict

VERTICAL_NY = 0.2  # |normal.y| below this counts as a vertical face
MIN_HEIGHT = 1.0
MIN_RADIUS = 2.5  # posts and railings are not trial sites
MAX_RADIUS = 15.0
MAX_RESIDUAL = 0.08  # rms fit error as a fraction of radius
MIN_ARC_DEG = 180.0
MIN_FACES = 8
STAND_OFF = 6.0
OFF_NORMAL_DEG = 35.0


def read_triangles(lines):
    tris = []
    for line in lines:
        f = line.split()
        if len(f) == 9:
            v = list(map(float, f))
            tris.append((tuple(v[0:3]), tuple(v[3:6]), tuple(v[6:9])))
    return tris


def normal_y(t):
    a, b, c = t
    u = [b[i] - a[i] for i in range(3)]
    w = [c[i] - a[i] for i in range(3)]
    n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]]
    m = math.sqrt(sum(x * x for x in n))
    return None if m < 1e-9 else n[1] / m


def components(tris):
    """Connected components of triangles that share a vertex (0.01 grid)."""
    parent = list(range(len(tris)))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    seen = {}
    for i, t in enumerate(tris):
        for v in t:
            key = (round(v[0] * 100), round(v[1] * 100), round(v[2] * 100))
            if key in seen:
                parent[find(i)] = find(seen[key])
            else:
                seen[key] = i
    groups = defaultdict(list)
    for i in range(len(tris)):
        groups[find(i)].append(i)
    return list(groups.values())


def fit_circle(points):
    """Kasa least squares on (x, z); returns (cx, cz, r, rms) or None."""
    n = len(points)
    mx = sum(p[0] for p in points) / n
    mz = sum(p[1] for p in points) / n
    suu = suv = svv = suuu = svvv = suvv = svuu = 0.0
    for x, z in points:
        u, v = x - mx, z - mz
        suu += u * u
        svv += v * v
        suv += u * v
        suuu += u * u * u
        svvv += v * v * v
        suvv += u * v * v
        svuu += v * u * u
    det = suu * svv - suv * suv
    if abs(det) < 1e-9:
        return None
    a = (suuu + suvv) / 2
    b = (svvv + svuu) / 2
    uc = (a * svv - b * suv) / det
    vc = (b * suu - a * suv) / det
    r = math.sqrt(max(uc * uc + vc * vc + (suu + svv) / n, 0.0))
    cx, cz = uc + mx, vc + mz
    rms = math.sqrt(sum((math.hypot(x - cx, z - cz) - r) ** 2 for x, z in points) / n)
    return cx, cz, r, rms


def arc_degrees(points, cx, cz):
    """Angular extent covered, 360 minus the largest empty gap."""
    ang = sorted(math.atan2(z - cz, x - cx) for x, z in points)
    gaps = [ang[i + 1] - ang[i] for i in range(len(ang) - 1)]
    gaps.append(ang[0] + 2 * math.pi - ang[-1])
    return 360.0 - math.degrees(max(gaps))


def rotation_byte(dx, dz):
    return round(math.atan2(-dz, dx) / (2 * math.pi) * 256) % 256


def walk_in_pose(cx, cz, r, floor_y, side_deg):
    """Stand STAND_OFF outside the surface, aim OFF_NORMAL_DEG off the normal."""
    a = math.radians(side_deg)
    sx = cx + (r + STAND_OFF) * math.cos(a)
    sz = cz + (r + STAND_OFF) * math.sin(a)
    inward = math.atan2(cz - sz, cx - sx)
    # A small obstacle cannot be hit from 35 degrees off the normal at this
    # distance, so cap the angle where the ray still reaches 0.7 of the radius.
    off = min(OFF_NORMAL_DEG, math.degrees(math.asin(0.7 * r / (r + STAND_OFF))))
    heading = inward + math.radians(off)
    # Aim point must still hit the circle: the chord stays within r.
    hx, hz = math.cos(heading), math.sin(heading)
    d = (sx - cx) * hx + (sz - cz) * hz
    miss = math.sqrt(max((sx - cx) ** 2 + (sz - cz) ** 2 - d * d, 0.0))
    return {
        "pos": [round(sx, 2), round(floor_y, 2), round(sz, 2)],
        "rotation": rotation_byte(hx, hz),
        "off_normal_deg": round(off, 1),
        "ray_miss_distance": round(miss, 2),
    }


class FloorIndex:
    """Upward-facing triangles bucketed on a 4 yalm grid."""

    def __init__(self, tris):
        self.cells = defaultdict(list)
        for t in tris:
            xs = [v[0] for v in t]
            zs = [v[2] for v in t]
            for gx in range(int(min(xs) // 4), int(max(xs) // 4) + 1):
                for gz in range(int(min(zs) // 4), int(max(zs) // 4) + 1):
                    self.cells[(gx, gz)].append(t)

    def heights(self, x, z):
        out = []
        for a, b, c in self.cells.get((int(x // 4), int(z // 4)), []):
            d = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2])
            if abs(d) < 1e-9:
                continue
            l1 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / d
            l2 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / d
            l3 = 1 - l1 - l2
            if min(l1, l2, l3) >= -1e-6:
                out.append(l1 * a[1] + l2 * b[1] + l3 * c[1])
        return out


def find_candidates(tris):
    walls, floors = [], []
    for t in tris:
        ny = normal_y(t)
        if ny is None:
            continue
        if abs(ny) < VERTICAL_NY:
            walls.append(t)
        elif abs(ny) > 0.7:
            floors.append(t)
    floor_index = FloorIndex(floors)
    found = []
    for comp in components(walls):
        if len(comp) < MIN_FACES:
            continue
        verts = {v for i in comp for v in walls[i]}
        ys = [v[1] for v in verts]
        height = max(ys) - min(ys)
        if height < MIN_HEIGHT:
            continue
        pts = sorted({(v[0], v[2]) for v in verts})
        fit = fit_circle(pts)
        if fit is None:
            continue
        cx, cz, r, rms = fit
        if not MIN_RADIUS <= r <= MAX_RADIUS or rms > MAX_RESIDUAL * r:
            continue
        arc = arc_degrees(pts, cx, cz)
        if arc < MIN_ARC_DEG:
            continue
        base_y, top_y = min(ys), max(ys)
        pose = None
        for side in range(0, 360, 15):
            cand = walk_in_pose(cx, cz, r, 0.0, side)
            sx, _, sz = cand["pos"]
            # Standable: a floor at the standing point within the wall's y span,
            # and the same floor level (+-0.5) 3 yalms closer to the wall.
            near = [
                h
                for h in floor_index.heights(sx, sz)
                if base_y - 1.0 <= h <= top_y + 1.0
            ]
            if not near:
                continue
            h0 = near[0]
            mx = sx + (cx - sx) / math.hypot(cx - sx, cz - sz) * 3.0
            mz = sz + (cz - sz) / math.hypot(cx - sx, cz - sz) * 3.0
            if not any(abs(h - h0) < 0.5 for h in floor_index.heights(mx, mz)):
                continue
            cand["pos"][1] = round(h0, 2)
            pose = cand
            break
        if pose is None:
            continue
        found.append(
            {
                "center": [round(cx, 2), round(cz, 2)],
                "radius": round(r, 2),
                "fit_rms": round(rms, 3),
                "arc_degrees": round(arc, 0),
                "y_range": [round(base_y, 2), round(top_y, 2)],
                "height": round(height, 2),
                "faces": len(comp),
                "walk_in": pose,
            }
        )
    found.sort(key=lambda c: (-c["radius"], c["fit_rms"]))
    return found


def write_png(path, tris, cands, size=1024):
    """Top-down map: grey wall faces, red candidate circles, green stand points."""
    import struct
    import zlib

    pts = [(v[0], v[2]) for t in tris for v in t]
    if not pts:
        return
    x0, x1 = min(p[0] for p in pts), max(p[0] for p in pts)
    z0, z1 = min(p[1] for p in pts), max(p[1] for p in pts)
    scale = (size - 1) / max(x1 - x0, z1 - z0, 1e-6)
    img = [bytearray(b"\xff" * (size * 3)) for _ in range(size)]

    def plot(x, z, rgb):
        i, j = int((z - z0) * scale), int((x - x0) * scale)
        if 0 <= i < size and 0 <= j < size:
            img[i][j * 3:j * 3 + 3] = bytes(rgb)

    for t in tris:
        ny = normal_y(t)
        if ny is not None and abs(ny) < VERTICAL_NY:
            for k in range(3):
                a, b = t[k], t[(k + 1) % 3]
                n = max(2, int(math.hypot(b[0] - a[0], b[2] - a[2]) * scale))
                for s in range(n + 1):
                    f = s / n
                    plot(a[0] + (b[0] - a[0]) * f, a[2] + (b[2] - a[2]) * f, (90, 90, 90))
    for c in cands:
        cx, cz = c["center"]
        for deg in range(0, 360):
            a = math.radians(deg)
            for r in (c["radius"], c["radius"] + 0.3):
                plot(cx + r * math.cos(a), cz + r * math.sin(a), (220, 0, 0))
        sx, _, sz = c["walk_in"]["pos"]
        for dx in range(-2, 3):
            for dz in range(-2, 3):
                plot(sx + dx / scale, sz + dz / scale, (0, 160, 0))
    raw = b"".join(b"\x00" + bytes(r) for r in img)

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def run_dump(zone, root):
    repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    cmd = [sys.executable, os.path.join(repo, "scripts", "cargo.py"), "run", "-q", "-p",
           "ffxi-dat", "--example", "collision-triangles", "--", str(zone)]
    if root:
        cmd.append(root)
    res = subprocess.run(cmd, cwd=repo, capture_output=True, text=True, check=True)
    return res.stdout.splitlines()


def main(argv=None):
    global MIN_RADIUS, MAX_RADIUS, MAX_RESIDUAL
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("zone", type=int)
    ap.add_argument("--triangles", help="read a saved dump instead of running the example")
    ap.add_argument("--root", help="install root (default: resolved install)")
    ap.add_argument("--min-radius", type=float, default=MIN_RADIUS)
    ap.add_argument("--max-radius", type=float, default=MAX_RADIUS)
    ap.add_argument("--max-residual", type=float, default=MAX_RESIDUAL,
                    help="rms fit error as a fraction of the radius")
    ap.add_argument("--json", help="also write the candidates here")
    ap.add_argument("--png", help="also write a top-down map with candidates marked")
    args = ap.parse_args(argv)
    MIN_RADIUS, MAX_RADIUS, MAX_RESIDUAL = args.min_radius, args.max_radius, args.max_residual
    if args.triangles:
        with open(args.triangles) as f:
            lines = f.read().splitlines()
    else:
        lines = run_dump(args.zone, args.root)
    tris = read_triangles(lines)
    cands = find_candidates(tris)
    if args.png:
        write_png(args.png, tris, cands)
    doc = {"zone": args.zone, "triangles": len(lines), "candidates": cands}
    text = json.dumps(doc, indent=1)
    if args.json:
        with open(args.json, "w") as f:
            f.write(text + "\n")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
