#!/usr/bin/env python3
"""Sample one named scene point light of an owned reference over time.

Read-only. Each sample sends one `lua` control action that calls only xi.memory reads.
The slot layout is recorded in docs/zone-light-life-track-static-read-implement-d433-w336-20261228.json.
Compare period, range and shape with Kuluu. Each client counts from its own zone load, so phase differs.

Usage: python3 scripts/reference_light_slots.py --port PORT --id pl01 --seconds 10 --interval 0.1 --out pl01.json
"""
import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_title_clips as tc  # noqa: E402
from reference_packet_tap import Control  # noqa: E402

# Slot table by (reference commit prefix, game version). Offsets are bytes from the slot start.
TABLES = {("4cb22de1", "30261102_0"): {"base": 0x106331F8, "count": 256, "stride": 0x70}}
FLOATS = {"r": 0x0C, "g": 0x10, "b": 0x14, "x": 0x3C, "height": 0x40, "z": 0x44, "range": 0x54, "theta": 0x68}


def template(table, light):
    word = int.from_bytes(light.encode("ascii").ljust(4, b" ")[:4], "little")
    reads = ", ".join(f"{name} = m.read_float(p + {offset})" for name, offset in FLOATS.items())
    return f"""
local m = xi.memory
local out = {{ lights = {{}} }}
for i = 0, {table['count'] - 1} do
  local p = {table['base']} + i * {table['stride']}
  if m.read_uint32(p) == {word} then out.lights[#out.lights + 1] = {{ slot = i, {reads} }} end
end
return out
"""


def table_for(commit, game):
    for (prefix, version), table in TABLES.items():
        if commit.startswith(prefix) and version == game:
            return table
    raise ValueError(f"no light table for reference {commit[:8]} game {game}")


def summary(samples):
    """Give the least and greatest value of each field per slot."""
    slots = {}
    for sample in samples:
        for light in sample["lights"]:
            for name in FLOATS:
                slots.setdefault(light["slot"], {}).setdefault(name, []).append(light[name])
    return {slot: {name: [round(min(v), 3), round(max(v), 3)] for name, v in fields.items()}
            for slot, fields in slots.items()}


def main(argv=None):
    base = tc.baseline()
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--id", required=True, help="light generator id of up to 4 letters")
    ap.add_argument("--seconds", type=float, default=10.0)
    ap.add_argument("--interval", type=float, default=0.1)
    ap.add_argument("--out", help="write all samples to this JSON file")
    ap.add_argument("--reference-root", default=None)
    ap.add_argument("--game-build", default=base["game_version"])
    args = ap.parse_args(argv)
    try:
        commit = tc.read_stamp_commit(args.reference_root, args.port)
        code = template(table_for(commit, args.game_build), args.id)
        control, samples, start = Control(args.port), [], time.monotonic()
        while time.monotonic() - start < args.seconds:
            reply = control.lua(code)
            reply = json.loads(reply) if isinstance(reply, str) else reply
            samples.append({"t": round(time.monotonic() - start, 3), "lights": list(reply.get("lights") or [])})
            time.sleep(args.interval)
    except (OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"reference_light_slots: {err}", file=sys.stderr)
        return 2
    doc = {"reference": commit, "game": args.game_build, "id": args.id, "samples": samples}
    if args.out:
        Path(args.out).write_text(json.dumps(doc) + "\n")
    print(json.dumps({"samples": len(samples), "slots": summary(samples)}))
    return 0 if any(s["lights"] for s in samples) else 1


if __name__ == "__main__":
    sys.exit(main())
