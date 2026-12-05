#!/usr/bin/env python3
"""Sample the transport ship pose (spline entity) on a reference and on Kuluu during a ride.

Output is JSON lines, flushed per line. Each line has `t_mono` on the time.monotonic() clock,
the clock of scripts/burst_capture.py frame stamps. Read-only on both sides; no launches.

  transport_pose_sampler.py reference --port P discover [--name-re RE]
  transport_pose_sampler.py reference --port P sample --out ref.jsonl [--index N ... | --name-re RE] [--hz 20] [--seconds 240]
  transport_pose_sampler.py kuluu --socket /tmp/kuluu-a.sock sample --out kuluu.jsonl [--name-re RE] [--id N] [--hz 10] [--seconds 240]

Reference: the control `lua` command reads the entity table through xi.game by field path. No guest
address appears here. `discover` lists every non-player entity (index, server id, name, position)
so you can pick the ship; `sample` then polls those indices. The player pose of the same ride is
also in the FFXI_MOTIONLOG file (one line a frame).
Kuluu: the agent socket has no entity list query (bead kuluu-next-r55a). The sampler sends `snapshot`
at --hz and records every `entity_upserted` event whose id or name matches. Without a matching
event the output holds only `no_ship` rows. That outcome is the evidence for the tool request.
"""
import argparse
import json
import re
import socket
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

FIELDS = ("Movement.LocalPosition.X", "Movement.LocalPosition.Y", "Movement.LocalPosition.Z")
YAW = "Movement.LocalPosition.Yaw"

DISCOVER = """
local g = xi.game
local out = {}
local n = g.entity_count() or 0
for i = 0, n - 1 do
  local sid = g.entity(i, 'ServerId')
  local name = g.entity(i, 'Name')
  if sid ~= nil and sid ~= 0 and name ~= nil and name ~= '' then
    out[#out + 1] = { index = i, id = sid, name = name,
      x = g.entity(i, '@X@'), y = g.entity(i, '@Y@'), z = g.entity(i, '@Z@') }
  end
end
return { entities = out }
"""

POLL = """
local g = xi.game
local out = {}
for _, i in ipairs({ @INDEXES@ }) do
  local ok, row = pcall(function()
    return { index = i, id = g.entity(i, 'ServerId'), name = g.entity(i, 'Name'),
      x = g.entity(i, '@X@'), y = g.entity(i, '@Y@'), z = g.entity(i, '@Z@'),
      yaw = g.entity(i, '@YAW@') }
  end)
  out[#out + 1] = ok and row or { index = i, error = tostring(row) }
end
return { clock = string.format('%.6f', xi.clock()), rows = out }
"""


def fill(template, **subs):
    subs.setdefault("X", FIELDS[0])
    subs.setdefault("Y", FIELDS[1])
    subs.setdefault("Z", FIELDS[2])
    subs.setdefault("YAW", YAW)
    for key, value in subs.items():
        template = template.replace(f"@{key}@", str(value))
    return template


def is_player_like(name):
    return name is None or name == ""


def pick_ships(entities, name_re):
    """Entities whose name matches; the caller chooses the pattern for the zone."""
    rx = re.compile(name_re, re.I)
    return [e for e in entities if e.get("name") and rx.search(e["name"])]


def emit(fh, row):
    fh.write(json.dumps(row, separators=(",", ":")) + "\n")
    fh.flush()


def run_loop(hz, seconds, step):
    period = 1.0 / hz
    end = time.monotonic() + seconds
    nxt = time.monotonic()
    while True:
        now = time.monotonic()
        if now >= end:
            return
        step(now)
        nxt += period
        delay = nxt - time.monotonic()
        if delay > 0:
            time.sleep(delay)
        else:
            nxt = time.monotonic()


def reference(args):
    from reference_packet_tap import Control, clock_offset

    ctl = Control(args.port)
    entities = ctl.lua(fill(DISCOVER))["entities"]
    if args.op == "discover":
        rows = pick_ships(entities, args.name_re) if args.name_re else entities
        print(json.dumps(rows, indent=1))
        return 0
    indexes = list(args.index)
    if not indexes and args.name_re:
        indexes = [e["index"] for e in pick_ships(entities, args.name_re)]
    if not indexes:
        print("no entity chosen: pass --index or a --name-re that matches", file=sys.stderr)
        return 2
    offset, err = clock_offset(ctl)
    code = fill(POLL, INDEXES=",".join(str(i) for i in indexes))
    with open(args.out, "w", buffering=1) as fh:
        emit(fh, {"meta": "reference", "indexes": indexes, "clock_offset": offset, "clock_error": err, "hz": args.hz})

        def step(now):
            reply = ctl.lua(code)
            t_ref = float(reply["clock"]) - offset
            emit(fh, {"t_mono": now, "t_ref_mono": t_ref, "rows": reply["rows"]})

        run_loop(args.hz, args.seconds, step)
    return 0


def kuluu(args):
    sock = socket.socket(socket.AF_UNIX)
    sock.connect(args.socket)
    sock.settimeout(0.02)
    buf = b""
    rx = re.compile(args.name_re, re.I) if args.name_re else None
    wanted = set(args.id)
    with open(args.out, "w", buffering=1) as fh:
        emit(fh, {"meta": "kuluu", "name_re": args.name_re, "ids": sorted(wanted), "hz": args.hz})
        state = {"seen": 0, "buf": b""}

        def drain(now):
            while True:
                try:
                    data = sock.recv(1 << 20)
                except (socket.timeout, BlockingIOError):
                    break
                if not data:
                    emit(fh, {"t_mono": now, "closed": True})
                    raise SystemExit(3)
                state["buf"] += data
            while b"\n" in state["buf"]:
                line, state["buf"] = state["buf"].split(b"\n", 1)
                try:
                    ev = json.loads(line)
                except ValueError:
                    continue
                handle(now, ev)

        def handle(now, ev):
            if ev.get("type") != "entity_upserted":
                return
            ent = ev.get("entity") or {}
            name = ent.get("name") or ""
            if ent.get("id") in wanted or (rx and rx.search(name)):
                state["seen"] += 1
                emit(fh, {"t_mono": now, "id": ent.get("id"), "index": ent.get("act_index"),
                          "name": name, "kind": ent.get("kind"), "pos": ent.get("pos"),
                          "pos_present": ev.get("pos_present")})

        def step(now):
            sock.sendall(b'{"cmd":"snapshot"}\n')
            drain(now)

        run_loop(args.hz, args.seconds, step)
        if not state["seen"]:
            emit(fh, {"t_mono": time.monotonic(), "no_ship": True,
                      "note": "no entity_upserted matched; the agent socket has no entity list query"})
    return 0


def parser():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="side", required=True)
    r = sub.add_parser("reference")
    r.add_argument("--port", type=int, required=True)
    r.add_argument("op", choices=("discover", "sample"))
    r.add_argument("--name-re")
    r.add_argument("--index", type=int, action="append", default=[])
    r.add_argument("--out", default="ref-transport.jsonl")
    r.add_argument("--hz", type=float, default=20.0)
    r.add_argument("--seconds", type=float, default=240.0)
    k = sub.add_parser("kuluu")
    k.add_argument("--socket", required=True)
    k.add_argument("op", choices=("sample",))
    k.add_argument("--name-re")
    k.add_argument("--id", type=int, action="append", default=[])
    k.add_argument("--out", default="kuluu-transport.jsonl")
    k.add_argument("--hz", type=float, default=10.0)
    k.add_argument("--seconds", type=float, default=240.0)
    return ap


def main(argv=None):
    args = parser().parse_args(argv)
    if args.hz < 10:
        print("warning: --hz below 10 misses the spline cadence", file=sys.stderr)
    return reference(args) if args.side == "reference" else kuluu(args)


if __name__ == "__main__":
    sys.exit(main())
