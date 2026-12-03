#!/usr/bin/env python3
"""List zone effect generators with safe standing poses for survey trials.

Runs `ffxi-dat/examples/zone-generators.rs` (generator chunks of the zone DAT,
zone coordinates) and `collision-triangles.rs`, then picks for each selected
emitter a standing point on walkable ground that faces the emitter. Output has
file id and sha256 provenance and one `!pos` line per emitter. Nothing from the
game is written to the repository.

    python3 scripts/emitter_poses.py ZONE [--name wta2 --name wat7] [--kind 0x2C]
        [--dirs wata] [--generators FILE] [--triangles FILE] [--json OUT]

The rotation byte uses the convention of collision_obstacles.py (0 = +x,
increasing toward -z, 256 per turn). Confirm it in Kuluu before a paired trial.
"""
import argparse
import json
import math
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_obstacles as co  # noqa: E402

RINGS = (6.0, 8.0, 10.0, 12.0, 4.0, 14.0)
MAX_DY = 6.0  # a standing floor must lie within this of the emitter y
FLAT = 0.5  # floor must stay this level at the probe points


def read_generators(lines):
    """Return (file_info, generators). Duplicate (path, position) rows collapse."""
    info, gens, seen = None, [], set()
    for line in lines:
        f = line.rstrip("\n").split("\t")
        if f[0] == "#FILE":
            info = {"file_id": int(f[1]), "path": f[2], "sha256": f[3]}
        elif len(f) == 8:
            g = {
                "path": f[0], "name": f[1], "mesh": f[2], "kind": int(f[3], 16),
                "pos": [float(f[4]), float(f[5]), float(f[6])],
            }
            key = (g["path"], tuple(g["pos"]))
            g["copies"] = 1
            if key in seen:
                for h in gens:
                    if (h["path"], tuple(h["pos"])) == key:
                        h["copies"] += 1
                continue
            seen.add(key)
            gens.append(g)
    return info, gens


def select(gens, names=(), kinds=(), dirs=()):
    out = []
    for g in gens:
        parts = g["path"].split("/")
        if names and g["name"] not in names:
            continue
        if kinds and g["kind"] not in kinds:
            continue
        if dirs and not any(d in parts[:-1] for d in dirs):
            continue
        out.append(g)
    return out


def standing_pose(floor_index, ex, ey, ez):
    """Best walkable point 4 to 14 yalms from the emitter, facing it."""
    best = None
    for ring in RINGS:
        for deg in range(0, 360, 15):
            a = math.radians(deg)
            sx, sz = ex + ring * math.cos(a), ez + ring * math.sin(a)
            hs = [h for h in floor_index.heights(sx, sz) if abs(h - ey) <= MAX_DY]
            if not hs:
                continue
            h0 = min(hs, key=lambda h: abs(h - ey))
            probes = [(sx + dx, sz + dz) for dx, dz in
                      ((1.5, 0), (-1.5, 0), (0, 1.5), (0, -1.5))]
            probes.append((sx + (ex - sx) / ring * 3.0, sz + (ez - sz) / ring * 3.0))
            if not all(any(abs(h - h0) < FLAT for h in floor_index.heights(px, pz))
                       for px, pz in probes):
                continue
            score = (abs(h0 - ey), ring)
            if best is None or score < best[0]:
                best = (score, {
                    "pos": [round(sx, 2), round(h0, 2), round(sz, 2)],
                    "rotation": co.rotation_byte(ex - sx, ez - sz),
                    "distance": ring,
                    "floor_minus_emitter_y": round(h0 - ey, 2),
                })
    return best[1] if best else None


def pos_line(pose, zone):
    x, y, z = pose["pos"]
    return f"!pos {x} {y} {z} {zone} {pose['rotation']}"


def build(zone, info, gens, tris):
    floors = [t for t in tris if (co.normal_y(t) is not None and abs(co.normal_y(t)) > 0.7)]
    index = co.FloorIndex(floors)
    rows = []
    for g in gens:
        ex, ey, ez = g["pos"]
        under = [round(h, 2) for h in index.heights(ex, ez)]
        pose = standing_pose(index, ex, ey, ez)
        rows.append({
            **g,
            "kind_hex": f"0x{g['kind']:02X}",
            "floor_under_emitter": under,
            "stand": pose,
            "pos_line": pos_line(pose, zone) if pose else None,
        })
    return {"zone": zone, "source": info, "emitters": rows}


def run_example(example, zone, root):
    repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    cmd = [sys.executable, os.path.join(repo, "scripts", "cargo.py"), "run", "-q", "-p",
           "ffxi-dat", "--example", example, "--", str(zone)]
    if root:
        cmd.append(root)
    return subprocess.run(cmd, cwd=repo, capture_output=True, text=True,
                          check=True).stdout.splitlines()


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("zone", type=int)
    ap.add_argument("--name", action="append", default=[], help="generator chunk name")
    ap.add_argument("--kind", action="append", default=[], help="setup kind byte, e.g. 0x2C")
    ap.add_argument("--dirs", action="append", default=[], help="parent directory name")
    ap.add_argument("--root", help="install root (default: resolved install)")
    ap.add_argument("--generators", help="saved zone-generators output")
    ap.add_argument("--triangles", help="saved collision-triangles output")
    ap.add_argument("--json", help="also write the result here")
    args = ap.parse_args(argv)
    if args.generators:
        with open(args.generators) as f:
            glines = f.read().splitlines()
    else:
        glines = run_example("zone-generators", args.zone, args.root)
    if args.triangles:
        with open(args.triangles) as f:
            tlines = f.read().splitlines()
    else:
        tlines = run_example("collision-triangles", args.zone, args.root)
    info, gens = read_generators(glines)
    gens = select(gens, set(args.name), {int(k, 0) for k in args.kind}, set(args.dirs))
    doc = build(args.zone, info, gens, co.read_triangles(tlines))
    text = json.dumps(doc, indent=1)
    if args.json:
        with open(args.json, "w") as f:
            f.write(text + "\n")
    for e in doc["emitters"]:
        print(f"{e['name']:5} {e['kind_hex']} {e['pos']} -> {e['pos_line']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
