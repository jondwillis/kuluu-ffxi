#!/usr/bin/env python3
"""Search a zone for an isolated LOD-switching placement and a flat 62 yalm approach line.

Reads `ffxi-dat/examples/zone-lod-placements.rs` (placements) and
`ffxi-dat/examples/collision-triangles.rs` (floor) from the install. Nothing from the game is
written to the repository (kuluu-next-dwfc.8.1).

    python3 scripts/lod_route_search.py ZONE [--root INSTALL] [--top 5]

A candidate is a placement that uses LOD rendering, resolves to two or more distinct meshes, and
has a switch distance (near or mid) inside the walk range. A line qualifies when no other
placement lies within CLEAR yalms of the segment and the floor is found and flat along it.
"""
import argparse, math, os, subprocess, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import collision_obstacles as co  # noqa: E402

EX = Path(__file__).resolve().parent.parent / "target/debug/examples"
START, END = 62.0, 18.0
CLEAR = 15.0
FLAT = 0.6
RANGE = (24.0, 56.0)  # switch distance must fall inside the walk, with room for camera offset


def run(tool, zone, root):
    cmd = [str(EX / tool), str(zone)] + ([root] if root else [])
    return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout.splitlines()


def seg_dist(px, pz, ax, az, bx, bz):
    dx, dz = bx - ax, bz - az
    t = max(0.0, min(1.0, ((px - ax) * dx + (pz - az) * dz) / (dx * dx + dz * dz)))
    return math.hypot(px - (ax + t * dx), pz - (az + t * dz))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("zone", type=int)
    ap.add_argument("--root")
    ap.add_argument("--top", type=int, default=5)
    ap.add_argument("--min-size", type=float, default=6.0, help="smallest model extent in yalms")
    ap.add_argument("--clear", type=float, default=CLEAR, help="yalms of empty space beside the line")
    a = ap.parse_args()
    lines = run("zone-lod-placements", a.zone, a.root)
    file_line = lines[0]
    pl = []
    for l in lines[1:]:
        f = l.split("\t")
        pl.append(dict(name=f[0].strip(), lod=int(f[1]), pos=tuple(map(float, f[2:5])),
                       near=float(f[5]), mid=float(f[6]), far=float(f[7]), levels=int(f[9]),
                       size=tuple(map(float, f[11:14]))))
    tris = co.read_triangles(run("collision-triangles", a.zone, a.root))
    floors = [t for t in tris if (co.normal_y(t) or 0) > 0.7]
    index = co.FloorIndex(floors)
    print(file_line)
    out = []
    for i, p in enumerate(pl):
        sw = [d for d in (p["near"], max(p["near"], p["mid"])) if RANGE[0] <= d <= RANGE[1]]
        if not p["lod"] or p["levels"] < 2 or not sw or not max(p["size"]) >= a.min_size:
            continue
        tx, ty, tz = p["pos"]
        others = [q["pos"] for j, q in enumerate(pl) if j != i]
        for deg in range(0, 360, 15):
            ar = math.radians(deg)
            sx, sz = tx + START * math.cos(ar), tz + START * math.sin(ar)
            ex, ez = tx + END * math.cos(ar), tz + END * math.sin(ar)
            if any(seg_dist(q[0], q[2], sx, sz, tx, tz) < a.clear for q in others):
                continue
            hs, ok = [], True
            for k in range(0, 63, 2):
                x, z = tx + (START - k + END * 0) * math.cos(ar), tz + (START - k) * math.sin(ar)
                near_h = [h for h in index.heights(x, z) if abs(h - ty) < 12] or index.heights(x, z)
                if not near_h:
                    ok = False
                    break
                hs.append(min(near_h, key=lambda h: abs(h - (hs[-1] if hs else ty))))
            if not ok or max(hs) - min(hs) > FLAT:
                continue
            rot = co.rotation_byte(tx - sx, tz - sz)
            out.append((max(hs) - min(hs), p, deg, (sx, hs[0], sz), rot, sw))
    out.sort(key=lambda r: (-r[1]["levels"], r[0]))
    seen = set()
    n = 0
    for rng, p, deg, (sx, sy, sz), rot, sw in out:
        key = (p["name"], deg // 90)
        if key in seen:
            continue
        seen.add(key)
        print(f"{p['name']}\tlevels={p['levels']}\tpos=({p['pos'][0]:.2f},{p['pos'][1]:.2f},{p['pos'][2]:.2f})"
              f"\tsize=({p['size'][0]:.0f},{p['size'][1]:.0f},{p['size'][2]:.0f})\tnear={p['near']:g} mid={p['mid']:g} far={p['far']:g}\tfloor_range={rng:.2f}"
              f"\t!pos {sx:.2f} {sy:.2f} {sz:.2f} {a.zone} {rot}\tbearing_deg={deg}")
        n += 1
        if n >= a.top:
            break
    print(f"#considered {len(out)} lines")


main()
