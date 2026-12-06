#!/usr/bin/env python3
"""Sample the transport ship pose (spline entity) on a reference and on Kuluu during a ride.

Output is JSON lines, flushed per line. Each line has `t_mono` on the time.monotonic() clock,
the clock of scripts/burst_capture.py frame stamps. Read-only on both sides; no launches.

  transport_pose_sampler.py reference --port P discover [--name-re RE]
  transport_pose_sampler.py reference --port P sample --out ref.jsonl [--index N ... | --id SID ... | --name-re RE] [--hz 20] [--seconds 240]
  transport_pose_sampler.py reference --port P hook install --ids SID[,SID]
  transport_pose_sampler.py reference --port P hook follow --out ref-frames.jsonl [--seconds 1200] [--every 2]
  transport_pose_sampler.py reference --port P hook remove
  transport_pose_sampler.py kuluu --socket /tmp/kuluu-a.sock sample --out kuluu.jsonl [--name-re RE] [--id N] [--hz 10] [--seconds 240]

Reference: the control `lua` command reads the entity table through xi.game by field path. No guest
address appears here. `discover` lists every non-player entity (index, server id, name, position)
so you can pick the ship; `sample` then polls those indices. `--all` also lists entities without a
name, and `--id` picks entities by server id. The player pose of the same ride is also in the
FFXI_MOTIONLOG file (one line a frame).
Entity Movement.LocalPosition holds the server position. It does not follow routine-driven motion
(docs/event-npc-motion-reference-positions-survey-67d9-r4-20261206.json), so `sample` alone cannot
show the spline pose. `hook` adds a read-only `frame` listener that records, every game frame, the
entity position and the actor words that the point-list motion task writes (PINS below). The guest
offsets live only in PINS, keyed by reference commit and game build, and code signatures guard them.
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
  if sid ~= nil and sid ~= 0 and (@ALL@ or (name ~= nil and name ~= '')) then
    out[#out + 1] = { index = i, id = sid, name = name, actor = g.entity(i, 'ActorPointer'),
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


# Static reading of the November recompilation (survey-131d-w144), not yet read from a running
# reference. The point-list motion task binds the routine's actor. Each frame it stores the sampled
# path point through an actor position setter (4 f32 at actor+0xD4). It stores the facing through a
# rotation setter (4 f32 at actor+0xE4: rotation angles, then 1; the second word is the yaw).
# actor+0x34 is the character-actor position that
# docs/sparkle-0x05b-distance-paired-observations-survey-67d9-p49-20261205.json names. It stays as a
# second candidate until a live run shows which words move. Signature words are little-endian u32
# pairs from the pin's unpacked FFXiMain.dll (sha256 9ffe724c...5143869).
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "set_position": 0xD4,
        "set_rotation": 0xE4,
        "actor_position": 0x34,
        "signatures": (
            (0x100A57C4, 0x9189108B, 0x000000D4),  # position setter stores +0xD4
            (0x1005EE94, 0x9189108B, 0x000000E4),  # rotation setter stores +0xE4
            (0x1005EB9C, 0xE8C88BFF, 0x00046C1C),  # point-list task update calls the position setter
            (0x1005EBD8, 0x02B2E8C8, 0x57EB0000),  # and the rotation setter
        ),
    },
}
TAP = "kuluu_transport_pose"
HOOK_MAX = 8192

SIGNATURES = """
local m = xi.memory
local out = {}
for i, a in ipairs({ @SIG_ADDRS@ }) do
  out[i] = { m.read_uint32(a), m.read_uint32(a + 4) }
end
return { sig = out }
"""

HOOK_INSTALL = """
local T = rawget(_G, '@TAP@')
if T and T.remove then T.remove() end
local m, g = xi.memory, xi.game
T = { ring = {}, n = 0, frame = 0, errors = 0, max = @MAX@, ids = { @IDS@ } }
_G.@TAP@ = T
local function v3(a)
  return { m.read_float(a), m.read_float(a + 4), m.read_float(a + 8) }
end
local function row(sid)
  local idx = g.entity_by_server_id(sid)
  if idx == nil or idx < 0 then return { id = sid, absent = true } end
  local r = { id = sid, index = idx,
    pos = { g.entity(idx, 'Movement.LocalPosition.X'), g.entity(idx, 'Movement.LocalPosition.Y'),
            g.entity(idx, 'Movement.LocalPosition.Z') },
    yaw = g.entity(idx, 'Movement.LocalPosition.Yaw') }
  local actor = g.entity(idx, 'ActorPointer')
  if actor ~= nil and actor ~= 0 then
    r.actor = actor
    r.vtable = m.read_uint32(actor)
    r.set_position = v3(actor + @SET_POSITION@)
    r.set_rotation = v3(actor + @SET_ROTATION@)
    r.actor_position = v3(actor + @ACTOR_POSITION@)
  end
  return r
end
T.h = xi.events.on('frame', function()
  T.frame = T.frame + 1
  local ok, rows = pcall(function()
    local out = {}
    for _, sid in ipairs(T.ids) do out[#out + 1] = row(sid) end
    return out
  end)
  if not ok then
    T.errors = T.errors + 1
    T.last_error = tostring(rows)
    return
  end
  T.n = T.n + 1
  T.ring[#T.ring + 1] = { t = string.format('%.6f', xi.clock()), frame = T.frame, rows = rows }
  if #T.ring > T.max then table.remove(T.ring, 1) end
end, '@TAP@.frame')
T.remove = function()
  pcall(xi.events.off, 'frame', '@TAP@.frame')
  _G.@TAP@ = nil
end
return { installed = true, clock = string.format('%.6f', xi.clock()) }
"""

HOOK_READ = """
local T = rawget(_G, '@TAP@')
if not T then return { installed = false } end
local out = { installed = true, clock = string.format('%.6f', xi.clock()), frame = T.frame,
  total = T.n, errors = T.errors, last_error = T.last_error, samples = T.ring }
T.ring = {}
return out
"""

HOOK_REMOVE = "local T = rawget(_G, '@TAP@') if T then T.remove() end return { removed = T ~= nil }"


def hook_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise SystemExit(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def hook_signature_code(pin):
    return SIGNATURES.replace("@SIG_ADDRS@", ", ".join(str(a) for a, _, _ in pin["signatures"]))


def check_hook_signatures(pin, sig):
    got = [sig[k] for k in sorted(sig, key=int)] if isinstance(sig, dict) else list(sig)
    if len(got) != len(pin["signatures"]):
        raise SystemExit(f"expected {len(pin['signatures'])} code signatures, got {len(got)}")
    for (addr, w0, w1), words in zip(pin["signatures"], got):
        have = [int(x) & 0xFFFFFFFF for x in words]
        if have != [w0, w1]:
            raise SystemExit(f"code signature mismatch at {addr:#x}: got {have[0]:#x} {have[1]:#x}; "
                             "this is not the recorded build")


def hook_install_code(pin, ids, max_samples=HOOK_MAX):
    if not ids or not all(isinstance(i, int) and 0 < i < 1 << 32 for i in ids):
        raise SystemExit("name at least one ship server id")
    subs = {"@TAP@": TAP, "@MAX@": str(max_samples), "@IDS@": ", ".join(str(i) for i in ids),
            "@SET_POSITION@": str(pin["set_position"]), "@SET_ROTATION@": str(pin["set_rotation"]),
            "@ACTOR_POSITION@": str(pin["actor_position"])}
    code = HOOK_INSTALL
    for key, value in subs.items():
        code = code.replace(key, value)
    return code


def as_list(value):
    if isinstance(value, dict):
        return [value[k] for k in sorted(value, key=int)]
    return list(value or [])


def hook_rows(raw, offset):
    """Frame samples from one ring read, with t_mono on the time.monotonic() clock."""
    out = []
    for s in as_list(raw.get("samples")):
        out.append({"t_mono": float(s["t"]) - offset, "frame": int(s["frame"]),
                    "rows": [dict(r) for r in as_list(s.get("rows"))]})
    return out


def fill(template, **subs):
    subs.setdefault("X", FIELDS[0])
    subs.setdefault("Y", FIELDS[1])
    subs.setdefault("Z", FIELDS[2])
    subs.setdefault("YAW", YAW)
    subs.setdefault("ALL", "false")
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


def reference_hook(args, ctl):
    from reference_packet_tap import clock_offset
    from reference_readback import guard, read_stamp_commit

    commit = read_stamp_commit(args.reference_root)
    pin = hook_pin(commit, args.game_build)
    if args.hook_op == "install":
        res = ctl.lua(guard(hook_signature_code(pin)))
        check_hook_signatures(pin, (json.loads(res) if isinstance(res, str) else res)["sig"])
        ids = [int(x, 0) for x in args.ids.split(",") if x.strip()]
        print(json.dumps(ctl.lua(guard(hook_install_code(pin, ids)))))
        return 0
    if args.hook_op == "remove":
        print(json.dumps(ctl.lua(guard(HOOK_REMOVE.replace("@TAP@", TAP)))))
        return 0
    offset, err = clock_offset(ctl)
    read = guard(HOOK_READ.replace("@TAP@", TAP))
    with open(args.out, "w", buffering=1) as fh:
        emit(fh, {"meta": "reference-hook", "reference": commit, "game": args.game_build,
                  "pin": {k: v for k, v in pin.items() if k != "signatures"},
                  "clock_offset": offset, "clock_error": err})
        end = time.monotonic() + args.seconds
        while True:
            raw = ctl.lua(read)
            if not raw.get("installed"):
                emit(fh, {"t_mono": time.monotonic(), "installed": False})
                return 3
            for row in hook_rows(raw, offset):
                emit(fh, row)
            if raw.get("errors"):
                emit(fh, {"t_mono": time.monotonic(), "errors": raw["errors"], "last_error": raw.get("last_error")})
            if time.monotonic() >= end:
                return 0
            time.sleep(args.every)


def reference(args):
    from reference_packet_tap import Control, clock_offset

    ctl = Control(args.port)
    if args.op == "hook":
        return reference_hook(args, ctl)
    entities = ctl.lua(fill(DISCOVER, ALL="true" if args.all else "false"))["entities"]
    if args.op == "discover":
        rows = entities
        if args.name_re:
            rows = pick_ships(rows, args.name_re)
        if args.id:
            rows = [e for e in rows if e.get("id") in args.id]
        print(json.dumps(rows, indent=1))
        return 0
    indexes = list(args.index)
    indexes += [e["index"] for e in entities if e.get("id") in args.id]
    if not indexes and args.name_re:
        indexes = [e["index"] for e in pick_ships(entities, args.name_re)]
    if not indexes:
        print("no entity chosen: pass --index, --id or a --name-re that matches", file=sys.stderr)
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
    r.add_argument("op", choices=("discover", "sample", "hook"))
    r.add_argument("hook_op", nargs="?", choices=("install", "follow", "remove"))
    r.add_argument("--name-re")
    r.add_argument("--index", type=int, action="append", default=[])
    r.add_argument("--id", type=lambda t: int(t, 0), action="append", default=[], help="server id")
    r.add_argument("--all", action="store_true", help="discover: include entities with no name")
    r.add_argument("--ids", default="", help="hook install: comma list of ship server ids")
    r.add_argument("--every", type=float, default=2.0, help="hook follow: seconds between ring reads")
    r.add_argument("--reference-root", default=str(Path(__file__).resolve().parent.parent / "reference/xi-on-anything"))
    r.add_argument("--game-build", default="30261102_0")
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
    if args.side == "reference" and (args.op == "hook") != (args.hook_op is not None):
        print("hook needs install, follow or remove; other ops take none", file=sys.stderr)
        return 2
    if args.hz < 10:
        print("warning: --hz below 10 misses the spline cadence", file=sys.stderr)
    return reference(args) if args.side == "reference" else kuluu(args)


if __name__ == "__main__":
    sys.exit(main())
