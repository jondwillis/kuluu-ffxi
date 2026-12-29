#!/usr/bin/env python3
"""Pair the lights of a reference draw log with a Kuluu `draw_lights` reply.

The log comes from scripts/reference-patches/fog-light-drawlog.patch. Only draws with LIGHTING on
are read. A draw is an actor or a zone chunk by the return addresses on its guest stack (game
30261102_0, docs/charts/world-render-actor-light-and-shadow.md). Actor draws pair with the Kuluu
actor nearest their vertex box; chunk draws pair by the world translation. A black directional
light counts on neither side, as Kuluu does not list one. A light is applied by one side only
when no light of the other side has its type, colour and, where both give it, place.

Usage: pair_draw_lights.py --reference draw.log --kuluu reply.json
Exit 0: every paired draw has the same lights. 1: a difference or an unpaired draw. 2: bad input.
"""
import argparse
import json
import math
import re
import sys
from pathlib import Path

ACTOR_CODE = (0x100CBDE0, 0x100CD000)
CHUNK_CODE = (0x1017C000, 0x10186000)
POINT, DIRECTIONAL = 1, 3
# The project's 0.9 tolerance, with a floor for dim values.
RELATIVE, COLOR_FLOOR = 0.1, 0.1
PLACE_YALMS = 0.5
MIN_DIRECTION_DOT = 0.98

NUMBER = r"(-?[\d.]+)"
VECTOR = " ".join([NUMBER] * 3)
LIGHT = re.compile(rf"\[(\d+) type (\d+) diffuse {VECTOR} dir {VECTOR}\]")
PLACE = re.compile(rf"\[(\d+) pos {VECTOR} range {NUMBER} atten {VECTOR}\]")
WORLD = re.compile(rf" world t {VECTOR}")
BOX = re.compile(rf"box {NUMBER}\.\.{NUMBER}  {NUMBER}\.\.{NUMBER}  {NUMBER}\.\.{NUMBER}")


def parse_log(text):
    """Return the lit draws as {kind, at, lights}; `at` is None when the log does not place it."""
    draws = []
    for block in re.split(r"(?m)^(?=#\d)", text):
        lines = block.split("\n")
        if not lines[0].startswith("#") or not re.search(r" lit 1\b", lines[0]):
            continue
        fields = {line.split()[0]: line for line in lines[1:] if line.split()}
        stack = [int(a, 16) for a in fields.get("stack", "").split()[1:]]
        kind = "other"
        for name, (low, high) in (("actor", ACTOR_CODE), ("chunk", CHUNK_CODE)):
            if any(low <= a < high for a in stack):
                kind = name
                break
        places = {m[0]: [float(v) for v in m[1:]] for m in PLACE.findall(fields.get("lightpos", ""))}
        lights = []
        for match in LIGHT.findall(fields.get("lights", "")):
            index, light_type = match[0], int(match[1])
            values = [float(v) for v in match[2:]]
            place = places.get(index) if light_type == POINT else None
            lights.append({
                "type": light_type,
                "diffuse": values[:3],
                "dir": values[3:] if light_type == DIRECTIONAL else None,
                "position": place[:3] if place else None,
                "range": place[3] if place else None,
                "attenuation": place[4:] if place else None,
            })
        at = None
        if kind == "chunk" and (world := WORLD.search(fields.get("proj", ""))):
            at = [float(v) for v in world.groups()]
        elif kind == "actor" and (box := BOX.search(block)):
            v = [float(x) for x in box.groups()]
            at = [(v[0] + v[1]) / 2, (v[2] + v[3]) / 2, (v[4] + v[5]) / 2]
        draws.append({"kind": kind, "at": at, "lights": visible(lights)})
    return draws


def visible(lights):
    return [light for light in lights if light["type"] != DIRECTIONAL or any(light["diffuse"])]


def near(a, b, floor=0.0):
    return abs(a - b) <= max(floor, RELATIVE * max(abs(a), abs(b)))


def same_light(a, b):
    if a["type"] != b["type"] or not all(near(x, y, COLOR_FLOOR) for x, y in zip(a["diffuse"], b["diffuse"])):
        return False
    if a["dir"] and b["dir"]:
        lengths = math.hypot(*a["dir"]) * math.hypot(*b["dir"])
        if not lengths or sum(x * y for x, y in zip(a["dir"], b["dir"])) / lengths < MIN_DIRECTION_DOT:
            return False
    if a["position"] and b["position"] and math.dist(a["position"], b["position"]) > PLACE_YALMS:
        return False
    if a["range"] is not None and b["range"] is not None and not near(a["range"], b["range"]):
        return False
    if a["attenuation"] and b["attenuation"] and not near(a["attenuation"][2], b["attenuation"][2]):
        return False
    return True


def only_in(mine, theirs):
    """The distinct lights of `mine` that nothing in `theirs` matches."""
    found = []
    for light in mine:
        if not any(same_light(light, other) for other in theirs + found):
            found.append(light)
    return found


def nearest(at, rows, horizontal, limit):
    """Index of the row nearest `at` within `limit` yalms; `horizontal` ignores height."""
    def gap(row):
        p = row["position"]
        if horizontal:
            return math.hypot(at[0] - p[0], at[2] - p[2])
        return math.dist(at, p)

    best = min(range(len(rows)), key=lambda i: gap(rows[i]), default=None)
    return best if best is not None and gap(rows[best]) <= limit else None


def pair(draws, reply, actor_radius):
    """Return (report lines, whether anything differs)."""
    lines, differs = [], False
    for kind, key, limit in (("actor", "actors", actor_radius), ("chunk", "chunks", PLACE_YALMS)):
        groups = {}
        for row in reply[key]:
            # A placement's chunk rows share its position, and its draws cannot be told apart.
            name = f"{row['id']}" if kind == "actor" else "at {:.1f} {:.1f} {:.1f}".format(*row["position"])
            group = groups.setdefault(name, {"position": row["position"], "kuluu": [], "reference": []})
            group["kuluu"].append(visible(row["enabled"]))
        names, rows = list(groups), list(groups.values())
        unpaired = 0
        for draw in (d for d in draws if d["kind"] == kind):
            index = None if draw["at"] is None else nearest(draw["at"], rows, kind == "actor", limit)
            if index is None:
                unpaired += 1
            else:
                rows[index]["reference"].append(draw["lights"])
        for name, group in zip(names, rows):
            if not group["reference"]:
                lines.append(f"{kind} {name}: no reference draw")
                differs = True
                continue
            reference = [light for draw in group["reference"] for light in draw]
            kuluu = [light for draw in group["kuluu"] for light in draw]
            counts = (max(map(len, group["reference"])), max(map(len, group["kuluu"])))
            lines.append(f"{kind} {name}: reference {counts[0]} kuluu {counts[1]} ({len(group['reference'])} draws)")
            for side, extra in (("reference", only_in(reference, kuluu)), ("kuluu", only_in(kuluu, reference))):
                for light in extra:
                    shown = {k: v for k, v in light.items() if k in ("type", "diffuse", "dir", "position", "range", "generator") and v is not None}
                    lines.append(f"  only {side}: {json.dumps(shown)}")
                    differs = True
            differs |= counts[0] != counts[1]
        if unpaired:
            lines.append(f"{kind}: {unpaired} reference draws pair with no Kuluu row")
            differs = True
    other = sum(d["kind"] == "other" for d in draws)
    if other:
        lines.append(f"not read: {other} lit reference draws that are neither actor nor chunk")
    if any(light["type"] == POINT and not light["position"] for d in draws for light in d["lights"]):
        lines.append("the log has no lightpos line: point lights pair by colour only")
    return lines, differs


def load_reply(text):
    """The first `draw_lights` reply in a JSON file or a JSON-lines capture."""
    for candidate in [text, *text.splitlines()]:
        try:
            value = json.loads(candidate)
        except ValueError:
            continue
        if isinstance(value, dict) and value.get("query") == "draw_lights":
            if value.get("status") != "ok":
                raise ValueError(f"reply status {value.get('status')}")
            return value
    raise ValueError("no draw_lights reply")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--reference", required=True, help="reference draw log")
    ap.add_argument("--kuluu", required=True, help="file that holds the draw_lights reply")
    ap.add_argument("--actor-radius", type=float, default=3.0, help="yalms from an actor to its draw")
    args = ap.parse_args(argv)
    try:
        draws = parse_log(Path(args.reference).read_text(errors="replace"))
        reply = load_reply(Path(args.kuluu).read_text())
        if not draws:
            raise ValueError("the log has no lit draw")
    except (OSError, ValueError) as err:
        print(f"pair_draw_lights: {err}", file=sys.stderr)
        return 2
    lines, differs = pair(draws, reply, args.actor_radius)
    print("\n".join(lines))
    return int(differs)


if __name__ == "__main__":
    sys.exit(main())
