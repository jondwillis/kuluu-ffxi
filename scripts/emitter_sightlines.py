#!/usr/bin/env python3
"""Choose standing poses with a clear chase-camera view of a zone emitter.

Reads the zone generators, the collision mesh and the drawn (visual) mesh
through the ffxi-dat examples `zone-generators`, `collision-triangles` and
`zone-visual-triangles`. For each selected emitter it samples walkable standing
points, places the chase camera behind the player, and ray-casts from the eye
to the emitter. Nothing from the game is written to the repository.

    python3 scripts/emitter_sightlines.py ZONE --name br00 [--band 30 40] [--aim DX DY DZ]
        [--at X Y Z] [--root INSTALL] [--top 5] [--prefer-sky] [--json OUT]

Coordinates are zone (MZB) coordinates, the same as `!pos x height z`. Height
is y and negative y is up. The rotation byte is 0 east (+x), 64 south (-z),
128 west, 192 north (compass readback in
docs/effects-particle-paired-observations-survey-131d-w10-20261205.json).

An emitter origin can sit on a wall or floor face, so every ray to it ends in
that face. `--aim` moves the target into open air in front of the face.

Camera model (kuluu-render ChaseCamera, scripts/camera_view.py): the eye sits
`--standoff` yalms behind the anchor horizontally and looks at the anchor. The
anchor is `--anchor` yalms above the feet. Pitch uses the reference sign:
0 is level and negative looks down. A downward pitch raises the eye by
standoff x tan(-pitch). An upward pitch lowers it by at most 0.978 yalms.

A pose passes when:
- the floor is a collision floor, level within 0.5 yalm, with 2.4 yalms of headroom;
- the anchor-to-eye segment misses the collision mesh, so camera collision keeps the eye;
- the eye-to-emitter segment misses both meshes (rays stop 0.15 yalm short);
- the emitter sits off the player's body line by `--min-offset` degrees or more;
- the emitter lies inside the frame margins at the chosen pitch.
"""
import argparse
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_obstacles as co  # noqa: E402
import emitter_poses as ep  # noqa: E402

TAU = 2 * math.pi
CELL = 2.0
UP = -1.0  # zone y grows downward
EYE_FLOOR_BELOW_ANCHOR = 0.978  # ChaseCamera::EYE_FLOOR_BELOW_ANCHOR
HEADROOM = 2.4
BODY_RADIUS = 0.6
BODY_HEIGHT = 2.2
END_MARGIN = 0.15
FLAT = 0.5
V_HALF = math.radians(18.0)  # default vertical fov is 57.5 degrees; keep a wide margin
H_HALF = math.radians(28.0)
SAMPLE_OFFSETS = ((0.0, 0.0), (0.4, 0.0), (-0.4, 0.0), (0.0, 0.4), (0.0, -0.4))
SKY_REACH = 80.0


class TriGrid:
    """Triangles bucketed by their x/z bounds on a CELL grid."""

    def __init__(self, tris):
        self.tris = tris
        self.cells = {}
        for i, t in enumerate(tris):
            xs = [v[0] for v in t]
            zs = [v[2] for v in t]
            for gx in range(math.floor(min(xs) / CELL), math.floor(max(xs) / CELL) + 1):
                for gz in range(math.floor(min(zs) / CELL), math.floor(max(zs) / CELL) + 1):
                    self.cells.setdefault((gx, gz), []).append(i)

    def cells_on(self, a, b):
        """Grid cells crossed by the x/z projection of segment a-b (2D DDA)."""
        x, z = a[0] / CELL, a[2] / CELL
        dx, dz = (b[0] - a[0]) / CELL, (b[2] - a[2]) / CELL
        gx, gz = math.floor(x), math.floor(z)
        ex, ez = math.floor(b[0] / CELL), math.floor(b[2] / CELL)
        sx = 1 if dx > 0 else -1
        sz = 1 if dz > 0 else -1
        tdx = abs(1 / dx) if dx else math.inf
        tdz = abs(1 / dz) if dz else math.inf
        tx = ((gx + (sx > 0)) - x) / dx if dx else math.inf
        tz = ((gz + (sz > 0)) - z) / dz if dz else math.inf
        yield gx, gz
        for _ in range(abs(ex - gx) + abs(ez - gz)):
            if tx < tz:
                gx, tx = gx + sx, tx + tdx
            else:
                gz, tz = gz + sz, tz + tdz
            yield gx, gz

    def first_hit(self, a, b):
        """Fraction along a-b of the nearest triangle hit, or None."""
        d = [b[i] - a[i] for i in range(3)]
        seen, best = set(), None
        for cell in self.cells_on(a, b):
            for i in self.cells.get(cell, ()):
                if i in seen:
                    continue
                seen.add(i)
                t = segment_hit(a, d, self.tris[i])
                if t is not None and (best is None or t < best):
                    best = t
        return best

    def blocked(self, a, b):
        d = [b[i] - a[i] for i in range(3)]
        seen = set()
        for cell in self.cells_on(a, b):
            for i in self.cells.get(cell, ()):
                if i not in seen:
                    seen.add(i)
                    if segment_hit(a, d, self.tris[i]) is not None:
                        return True
        return False


def segment_hit(o, d, tri):
    """Moller-Trumbore, both faces; the hit fraction in [0, 1] or None."""
    v0, v1, v2 = tri
    e1 = (v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2])
    e2 = (v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2])
    p = (d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0])
    det = e1[0] * p[0] + e1[1] * p[1] + e1[2] * p[2]
    if abs(det) < 1e-12:
        return None
    inv = 1.0 / det
    s = (o[0] - v0[0], o[1] - v0[1], o[2] - v0[2])
    u = (s[0] * p[0] + s[1] * p[1] + s[2] * p[2]) * inv
    if u < 0.0 or u > 1.0:
        return None
    q = (s[1] * e1[2] - s[2] * e1[1], s[2] * e1[0] - s[0] * e1[2], s[0] * e1[1] - s[1] * e1[0])
    v = (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]) * inv
    if v < 0.0 or u + v > 1.0:
        return None
    t = (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) * inv
    return t if 0.0 <= t <= 1.0 else None


def view_dir(rot):
    a = rot * TAU / 256
    return math.cos(a), -math.sin(a)


def eye_for(anchor, rot, pitch, standoff):
    """Chase eye behind `anchor` along view byte `rot` at reference `pitch`."""
    hx, hz = view_dir(rot)
    rise = standoff * math.tan(-pitch)
    rise = max(rise, -EYE_FLOOR_BELOW_ANCHOR)
    return (anchor[0] - standoff * hx, anchor[1] + UP * rise, anchor[2] - standoff * hz)


def angles_to(eye, target, rot):
    """(horizontal offset from the view direction, elevation) in radians."""
    dx, dy, dz = target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]
    hx, hz = view_dir(rot)
    h = math.hypot(dx, dz)
    yaw_off = math.atan2(hx * dz - hz * dx, hx * dx + hz * dz)
    return yaw_off, math.atan2(UP * dy, h)


def body_clearance(eye, target, feet):
    """Smallest x/z distance from the body axis to the eye-target segment.

    Only the part of the segment between the feet and BODY_HEIGHT above them
    counts; infinity when the segment passes wholly above or below the body.
    """
    r0 = (eye[1] - feet[1]) * UP
    r1 = (target[1] - feet[1]) * UP
    lo, hi = 0.0, 1.0
    if abs(r1 - r0) < 1e-9:
        if not 0.0 <= r0 <= BODY_HEIGHT:
            return math.inf
    else:
        a, b = (0.0 - r0) / (r1 - r0), (BODY_HEIGHT - r0) / (r1 - r0)
        lo, hi = max(lo, min(a, b)), min(hi, max(a, b))
        if lo > hi:
            return math.inf
    dx, dz = target[0] - eye[0], target[2] - eye[2]
    px, pz = feet[0] - eye[0], feet[2] - eye[2]
    dd = dx * dx + dz * dz
    f = (px * dx + pz * dz) / dd if dd > 1e-12 else lo
    f = min(max(f, lo), hi)
    return math.hypot(px - f * dx, pz - f * dz)


def flat_floor(floors, x, z, h):
    probes = ((x + 1.5, z), (x - 1.5, z), (x, z + 1.5), (x, z - 1.5))
    return all(any(abs(g - h) < FLAT for g in floors.heights(px, pz)) for px, pz in probes)


def floor_at(floors, x, z, near_y):
    hs = floors.heights(x, z)
    return min(hs, key=lambda h: abs(h - near_y)) if hs else None


def standing_points(floors, solid, target, rmin, rmax, step, max_dy):
    tx, ty, tz = target
    r = rmin
    while r <= rmax + 1e-9:
        for k in range(int(round(360 / 5))):
            a = math.radians(k * 5)
            x, z = tx + r * math.cos(a), tz + r * math.sin(a)
            for h in sorted(set(round(v, 3) for v in floors.heights(x, z))):
                if abs(h - ty) > max_dy or not flat_floor(floors, x, z, h):
                    continue
                if solid.blocked((x, h + UP * 0.1, z), (x, h + UP * HEADROOM, z)):
                    continue
                yield (x, h, z)
        r += step


def pitch_for(anchor, rot, target, standoff, pmin, pmax):
    """Pitch that centres the target vertically, clamped to [pmin, pmax]."""
    p = 0.0
    for _ in range(3):
        _, elev = angles_to(eye_for(anchor, rot, p, standoff), target, rot)
        p = min(max(elev, pmin), pmax)
    return p


def evaluate(stand, target, grids, opts):
    """Best camera for one standing point, or None."""
    solid, sight = grids
    x, h, z = stand
    anchor = (x, h + UP * opts.anchor, z)
    face = co.rotation_byte(target[0] - x, target[2] - z)
    best = None
    for delta in range(-24, 25):
        rot = (face + delta) % 256
        pitch = pitch_for(anchor, rot, target, opts.standoff, opts.pitch_min, opts.pitch_max)
        eye = eye_for(anchor, rot, pitch, opts.standoff)
        yaw_off, elev = angles_to(eye, target, rot)
        off = abs(math.degrees(yaw_off))
        if off < opts.min_offset or abs(yaw_off) > H_HALF or abs(elev - pitch) > V_HALF:
            continue
        if body_clearance(eye, target, stand) < BODY_RADIUS:
            continue
        if solid.blocked(anchor, eye):
            continue
        dist = math.dist(eye, target)
        if not opts.band[0] <= dist <= opts.band[1]:
            continue
        # The centre ray must be clear; the side rays only rank the pose.
        clear = 0
        hx, hz = view_dir(rot)
        for k, (lat, up) in enumerate(SAMPLE_OFFSETS):
            t = (target[0] - hz * lat, target[1] + UP * up, target[2] + hx * lat)
            stop = [t[i] - (t[i] - eye[i]) * END_MARGIN / dist for i in range(3)]
            if not sight.blocked(eye, stop):
                clear += 1
            elif k == 0:
                break
        if clear == 0:
            continue
        beyond = [eye[i] + (target[i] - eye[i]) * (dist + SKY_REACH) / dist for i in range(3)]
        start = [target[i] + (target[i] - eye[i]) * END_MARGIN / dist for i in range(3)]
        hit = sight.first_hit(start, beyond)
        backdrop = None if hit is None else round(hit * (SKY_REACH - END_MARGIN), 1)
        mid = (opts.band[0] + opts.band[1]) / 2
        score = (
            -clear,
            -(backdrop is None) if opts.prefer_sky else 0,
            round(abs(dist - mid) / 2),
            abs(off - opts.yaw_offset),
            abs(pitch),
        )
        if best is None or score < best["score"]:
            best = {
                "score": score,
                "stand": [round(x, 2), round(h, 2), round(z, 2)],
                "rot": rot,
                "pitch": round(pitch, 3),
                "eye": [round(v, 2) for v in eye],
                "eye_distance": round(dist, 1),
                "player_distance": round(math.dist(stand, target), 1),
                "yaw_offset_deg": round(math.degrees(yaw_off), 1),
                "elevation_deg": round(math.degrees(elev), 1),
                "clear_rays": f"{clear}/{len(SAMPLE_OFFSETS)}",
                "backdrop": "sky" if backdrop is None else f"{backdrop} yalm",
            }
    return best


def partner_point(floors, pose, standoff):
    """A floor point behind the camera, so a second character stays out of shot."""
    hx, hz = view_dir(pose["rot"])
    x0, h0, z0 = pose["stand"]
    for back in (standoff + 2.5, standoff + 4.0, standoff + 6.0):
        x, z = x0 - back * hx, z0 - back * hz
        h = floor_at(floors, x, z, h0)
        if h is not None and abs(h - h0) < 2.0:
            return [round(x, 2), round(h, 2), round(z, 2)]
    return None


def spread(poses, top, min_gap=3.0):
    out = []
    for p in sorted(poses, key=lambda p: p["score"]):
        if all(math.dist(p["stand"], q["stand"]) >= min_gap for q in out):
            out.append(p)
        if len(out) == top:
            break
    return out


def solve(target, collision, visual, opts, spread_reach=0.0):
    """Ranked poses for one emitter at zone point `target`, and the sight grid.

    `spread_reach` widens the loaded area so other targets that far away can be
    checked from the same poses.
    """
    tx, _, tz = target
    reach = opts.band[1] + opts.standoff + 4.0 + spread_reach

    def near(tris):
        """Triangles whose x/z bounds overlap the square of half-width `reach`."""
        return [t for t in tris
                if min(v[0] for v in t) <= tx + reach and max(v[0] for v in t) >= tx - reach
                and min(v[2] for v in t) <= tz + reach and max(v[2] for v in t) >= tz - reach]

    col = near(collision)
    floors = co.FloorIndex([t for t in col if co.normal_y(t) is not None
                            and abs(co.normal_y(t)) > 0.7])
    solid = TriGrid(col)
    sight = TriGrid(col + near(visual))
    rmin = max(opts.band[0] - opts.standoff - 1.0, 1.0)
    found = []
    for stand in standing_points(floors, solid, target, rmin, opts.band[1], opts.step, opts.max_dy):
        pose = evaluate(stand, target, (solid, sight), opts)
        if pose:
            found.append(pose)
    best = spread(found, opts.top)
    for p in best:
        p["partner"] = partner_point(floors, p, opts.standoff)
    return best, len(found), sight


def co_visible(pose, aims, sight):
    """For each named aim point: eye distance, and whether it is clear and in frame."""
    eye, rot, pitch = pose["eye"], pose["rot"], pose["pitch"]
    out = {}
    for name, t in aims.items():
        dist = math.dist(eye, t)
        yaw_off, elev = angles_to(eye, t, rot)
        stop = [t[i] - (t[i] - eye[i]) * END_MARGIN / dist for i in range(3)]
        in_frame = abs(yaw_off) <= H_HALF and abs(elev - pitch) <= V_HALF
        out[name] = {"eye_distance": round(dist, 1), "in_frame": in_frame,
                     "clear": not sight.blocked(eye, stop)}
    return out


def to_bevy(p):
    """Zone point to Bevy axes (kuluu-render scene.rs mzb_to_bevy)."""
    return [p[0], -p[1], -p[2]]


def lines(pose, zone, target, standoff):
    x, h, z = pose["stand"]
    a = (x, h + UP * 1.3, z)
    view = f"--pitch {pose['pitch']} --look-rot {pose['rot']} --distance {standoff}"
    out = {
        "pos": f"!pos {x} {h} {z} {zone} {pose['rot']}",
        "camera_view_reference": f"camera_view.py reference --port PORT {view} --motionlog FILE",
        "camera_view_kuluu": f"camera_view.py kuluu --port PORT {view}",
        "render": "zone-render-capture {} OUT.png {} {}".format(
            zone, " ".join(f"{v:.2f}" for v in to_bevy(pose["eye"])),
            " ".join(f"{v:.2f}" for v in to_bevy(a))),
        "render_marker": ",".join(f"{v:.2f}" for v in to_bevy(target)),
    }
    if pose.get("partner"):
        px, ph, pz = pose["partner"]
        out["partner_pos"] = f"!pos {px} {ph} {pz} {zone} {pose['rot']}"
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("zone", type=int)
    ap.add_argument("--name", action="append", default=[], help="generator chunk name")
    ap.add_argument("--dirs", action="append", default=[], help="parent directory name")
    ap.add_argument("--at", nargs=3, type=float, metavar=("X", "Y", "Z"),
                    help="target point instead of generators")
    ap.add_argument("--aim", nargs=3, type=float, default=(0.0, 0.0, 0.0),
                    metavar=("DX", "DY", "DZ"),
                    help="zone offset from the emitter origin to the aim point")
    ap.add_argument("--band", nargs=2, type=float, default=(30.0, 40.0),
                    help="eye-to-emitter distance band in yalms")
    ap.add_argument("--standoff", type=float, default=4.0, help="chase eye standoff (3..6)")
    ap.add_argument("--anchor", type=float, default=1.3, help="camera anchor above the feet")
    ap.add_argument("--pitch-min", type=float, default=-0.36)
    ap.add_argument("--pitch-max", type=float, default=0.0,
                    help="Kuluu camera_view reads positive pitch back as about 0")
    ap.add_argument("--yaw-offset", type=float, default=12.0, help="preferred yaw offset, degrees")
    ap.add_argument("--min-offset", type=float, default=8.0)
    ap.add_argument("--max-dy", type=float, default=12.0, help="floor within this of target y")
    ap.add_argument("--step", type=float, default=1.0, help="ring step in yalms")
    ap.add_argument("--top", type=int, default=5)
    ap.add_argument("--prefer-sky", action="store_true", help="rank a sky backdrop first")
    ap.add_argument("--root", help="install root (default: resolved install)")
    ap.add_argument("--generators", help="saved zone-generators output")
    ap.add_argument("--triangles", help="saved collision-triangles output")
    ap.add_argument("--visual", help="saved zone-visual-triangles output")
    ap.add_argument("--json", help="also write the result here")
    opts = ap.parse_args(argv)

    def lines_of(path, example):
        if path:
            with open(path) as f:
                return f.read().splitlines()
        return ep.run_example(example, opts.zone, opts.root)

    if opts.at:
        info, targets = None, [{"name": "point", "path": None, "pos": list(opts.at)}]
    else:
        info, gens = ep.read_generators(lines_of(opts.generators, "zone-generators"))
        targets = ep.select(gens, set(opts.name), (), set(opts.dirs))
    collision = co.read_triangles(lines_of(opts.triangles, "collision-triangles"))
    visual = co.read_triangles(lines_of(opts.visual, "zone-visual-triangles"))
    doc = {"zone": opts.zone, "source": info, "band": list(opts.band),
           "standoff": opts.standoff, "targets": []}
    aims = {g["name"]: tuple(g["pos"][i] + opts.aim[i] for i in range(3)) for g in targets}
    span = max((math.dist(a, b) for a in aims.values() for b in aims.values()), default=0.0)
    for g in targets:
        aim = aims[g["name"]]
        poses, n, sight = solve(aim, collision, visual, opts, span)
        for p in poses:
            p.pop("score")
            p["lines"] = lines(p, opts.zone, aim, opts.standoff)
            if len(aims) > 1:
                p["targets"] = co_visible(p, aims, sight)
        doc["targets"].append({"name": g["name"], "path": g["path"], "pos": g["pos"],
                               "aim": [round(v, 3) for v in aim],
                               "passing_points": n, "poses": poses})
        print(f"{g['name']} {g['pos']}: {n} passing standing points")
        for p in poses:
            print(f"  {p['lines']['pos']}  pitch {p['pitch']}  eye {p['eye_distance']} yalm"
                  f"  rays {p['clear_rays']}  backdrop {p['backdrop']}")
            for name, v in p.get("targets", {}).items():
                if v["clear"] and v["in_frame"]:
                    print(f"    also {name} at {v['eye_distance']} yalm")
    if opts.json:
        with open(opts.json, "w") as f:
            f.write(json.dumps(doc, indent=1) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
