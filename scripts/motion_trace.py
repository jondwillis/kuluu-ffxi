#!/usr/bin/env python3
"""Per-actor motion playback trace from an owned reference or an owned Kuluu (kuluu-next-4kep).

Both sources write one JSON shape. Each sample has `t_mono` on the time.monotonic() clock,
the clock of scripts/burst_capture.py frame stamps. Each layer row has the clip, its motion id
(the clip with a final `?`), frame, extent, phase, completed loops, loop limit, finished flag,
and clip mode. `transitions` lists start, loop, finish and end events per layer. A start flags
`seen_at_start` when the clip was already playing in the first sample of the read; it may have
started earlier. A Kuluu read drains its ring, so drop those starts before merging reads.
Combine reads of one client with `merge`, not by concatenating their samples: a reference read
counts loops only from its own start, and a merged clip looks restarted at each boundary.

  motion_trace.py reference --port P install [--ids 0,17203367] [--joints 36] [--max 2048]
  motion_trace.py reference --port P read [--clear] [--out trace.json]
  motion_trace.py reference --port P remove
  motion_trace.py kuluu --socket /tmp/kuluu-a.sock start [--ids 17203367] [--capacity 4096]
  motion_trace.py kuluu --socket /tmp/kuluu-a.sock read [--keep] [--out trace.json]
  motion_trace.py kuluu --socket /tmp/kuluu-a.sock stop
  motion_trace.py merge [--out merged.json] read1.json [read2.json ...]

Reference: `install` checks the recorded code bytes, then adds a read-only `frame` listener that
samples the actors in `--ids` (server ids; 0 is the player) every frame into a ring. It reads only
xi.memory and xi.game. Guest offsets live in PINS, keyed by the reference commit and game build.
`--joints` also records each named joint's published world matrix and its parent's, and the read derives the
joint's local rotation from the pair.
Kuluu: the agent socket `motion_trace` command records one sample per frame in the window host.
"""
import argparse
import json
import math
import socket
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import client_pacing  # noqa: E402
import reference_readback  # noqa: E402
from reference_packet_tap import Control, clock_offset  # noqa: E402
from reference_readback import ReadbackError, guard, read_stamp_commit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
TAP = "kuluu_motion_trace"
DEFAULT_MAX = 2048
MAX_SAMPLES = 8192
MAX_JOINTS = 16
# A layer whose frame falls back by more than this, with no completed loop, replayed its clip.
RESTART_FRAME_TOLERANCE = 0.5

# Static reading of the November recompilation (kuluu-next-4kep). The reference read ran live on 2026-12-13
# (docs/skeletal-marked-bone-blend-observations.json).
# Actor + 0x6B8 holds the skeleton object (live: docs/skeletal-actor-stacked-scale-observations.json).
# The skeleton keeps one motion list per slot; the slot is the clip name's final digit. Each list node
# is one playing clip. Its update (VA 0x1001A8E0) advances the frame by delta * speed * 0.5 * rate.
# At the extent (clip frame count, or the end override when positive) a positive loop count
# decrements; reaching 0 stores -1 and holds the frame. A count of 0 or less wraps without a limit.
# The signature words match the pin's unpacked FFXiMain.dll (sha256 9ffe724c...5143869).
# Bone readback, from static reading of the same build: the per-frame actor pose pass
# (VA 0x1002A140) samples every bone into one shared scratch table, so a sampled record of one actor lasts
# only until the next actor's pass. What stays per actor is the published world matrix table: the skeleton
# keeps the skeleton resource handle at +0xC and the matrix table pointer at +0x14. Each joint has one
# row-major 4x4 float matrix (0x40 bytes, translation in the last row). The resource holds the bone count
# (uint16 at +0x32) and bone entries of 0x1E bytes from +0x34; an entry's first byte is the parent index.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "skeleton": 0x6B8,
        "slot_base": 0x24,
        "slot_stride": 0x14,
        "slots": 7,
        "list_head": 4,
        "node_next": 4,
        "node_active": 8,  # byte
        "node_weight": 0x10,  # float: the share of this node in its slot chain
        "node_speed": 0x14,  # float
        "node_influence": 0x1C,  # float: how far a slot 5 or 6 clip moves the body pose
        "node_frame": 0x24,  # float, starts at the start frame
        "node_rate": 0x28,  # float, 0 after the last loop
        "node_loops": 0x2C,  # int: loops left; 0 has no limit; -1 is finished
        "node_name": 0x30,  # four-character clip name
        "node_clip": 0x34,  # resource handle; the handle holds the clip node
        "node_end": 0x38,  # float end override, used when positive
        "clip_frames": 0x34,  # int16 frame count in the clip node
        "max_nodes": 8,
        # Arrival state, from static reading of the same build. The entity table holds one record pointer
        # per target index; the record names its actor at +0xA0. The table moved between data layouts of
        # one code image, so its address comes from the operand of the packet handler's load. The mover
        # (VA 0x1008CD90) steps the point at +4 toward the packet position at +0x24 while the countdown at
        # +0xF0 runs. The heading of the last frame without a countdown is at +0xE4, and the packet
        # counter at +0x160. The actor's drawn point at +0x5FC follows the arrival point through the
        # render filter (live, 2026-12-22).
        "entity_table_operand": 0x10099FF8,
        "skel_resource": 0xC,  # resource handle; the handle holds the skeleton resource
        "skel_matrices": 0x14,  # pointer to the published joint matrix table
        "bone_count": 0x32,  # uint16 in the skeleton resource
        "bone_table": 0x34,
        "bone_stride": 0x1E,  # parent index byte first
        "matrix_stride": 0x40,
        # Code bytes that must match before install: address, two little-endian words.
        "signatures": (
            (0x1008D338, 0x8E0F0000, 0x000000A3),  # arrival mover tests the countdown at +0xF0
            (0x1001A8E7, 0x8D34468B, 0xC085347E),  # node update reads the clip handle at +0x34
            (0x1001A9CE, 0x852C468B, 0x48607EC0),  # loop countdown at +0x2C
            (0x1001ADBE, 0x244CBE0F, 0x2C4E8920),  # loop count store at +0x2C
            (0x1002B5A0, 0xC344418D, 0x90909090),  # skeleton accessor: +0x44
            (0x100CD92B, 0x06748E8D, 0x5C890000),  # actor sub-object at +0x674
            (0x100CD699, 0xE824C183, 0xFFF4D03F),  # slot base +0x24
            (0x1001A6B5, 0x51B6048D, 0x830C8D52),  # slot stride 0x14
            (0x1001B1A0, 0x8504418B, 0x8B0D74C0),  # list head at +4
            (0x1001A912, 0x3448BF0F, 0x0C244C89),  # clip frame count int16 at +0x34
            (0x1002A25F, 0x8B086F8D, 0xA0C7E8CD),  # pose pass: pose state at skeleton +8
            (0x10034354, 0x8B04468B, 0x47E2D80D),  # pose state +4 (skeleton +0xC): resource handle
            (0x1003436B, 0x32488B66, 0x000001B8),  # bone count uint16 at resource +0x32
            (0x1003437C, 0x890C4E8B, 0x45FDD00D),  # pose state +0xC (skeleton +0x14): matrix table
            (0x10034800, 0x8B34588D, 0x83642444),  # bone entries from resource +0x34
            (0x100348A6, 0x0306E1C1, 0x35E0E8CF),  # matrix stride 0x40
            (0x100348B4, 0xE81EC383, 0xFFFF30E4),  # bone entry stride 0x1E
            (0x10072FB0, 0x0424448B, 0x0574C085),  # resource handle dereference
        ),
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]
reference_readback.alias_drawlog_pins(PINS)

SIGNATURES = """
local m = xi.memory
local out = {}
for i, a in ipairs({ @SIG_ADDRS@ }) do
  out[i] = { m.read_uint32(a), m.read_uint32(a + 4) }
end
return { sig = out }
"""

INSTALL = """
local T = rawget(_G, '@TAP@')
if T and T.remove then T.remove() end
local m, g = xi.memory, xi.game
T = { ring = {}, n = 0, frame = 0, errors = 0, max = @MAX@, ids = { @IDS@ }, joints = { @JOINTS@ }, first = {} }
_G.@TAP@ = T
local function name4(addr)
  local b = m.read_bytes(addr, 4)
  if b == nil then return '' end
  return (string.gsub(b, '[^%w]', '_'))
end
local function f4(v)
  return string.format('%.4f', v or 0)
end
local function layers(sid, actor)
  local skel = m.read_uint32(actor + @SKELETON@)
  local rows = {}
  if skel == nil or skel == 0 then return rows end
  for slot = 0, @SLOTS@ - 1 do
    local node = m.read_uint32(skel + @SLOT_BASE@ + slot * @SLOT_STRIDE@ + @LIST_HEAD@)
    local depth = 0
    while node ~= nil and node ~= 0 and depth < @MAX_NODES@ do
      local clip = name4(node + @NODE_NAME@)
      local handle = m.read_uint32(node + @NODE_CLIP@)
      local res = 0
      if handle ~= nil and handle ~= 0 then res = m.read_uint32(handle) or 0 end
      local frames = 0
      if res ~= 0 then frames = m.read_int16(res + @CLIP_FRAMES@) or 0 end
      local left = m.read_int32(node + @NODE_LOOPS@)
      local frame = m.read_float(node + @NODE_FRAME@)
      local key = string.format('%d:%d:%s', sid, node, clip)
      local first = T.first[key]
      if first == nil or left > first.loops then
        first = { loops = left, frame = f4(frame), sample = T.n + 1 }
        T.first[key] = first
      end
      rows[#rows + 1] = { slot = slot, depth = depth, node = node, clip = clip,
        active = m.read_uint8(node + @NODE_ACTIVE@), frame = f4(frame),
        rate = f4(m.read_float(node + @NODE_RATE@)), speed = f4(m.read_float(node + @NODE_SPEED@)),
        weight = f4(m.read_float(node + @NODE_WEIGHT@)), influence = f4(m.read_float(node + @NODE_INFLUENCE@)),
        end_override = f4(m.read_float(node + @NODE_END@)), frames = frames,
        loops_left = left, loops_start = first.loops, first_frame = first.frame,
        first_sample = first.sample }
      depth = depth + 1
      node = m.read_uint32(node + @NODE_NEXT@)
    end
  end
  return rows
end
local function matrix(base, joint)
  local out = {}
  for i = 0, 15 do out[i + 1] = string.format('%.7g', m.read_float(base + joint * @MATRIX_STRIDE@ + i * 4)) end
  return out
end
local function bones(actor)
  local rows = {}
  if #T.joints == 0 then return rows end
  local skel = m.read_uint32(actor + @SKELETON@)
  if skel == nil or skel == 0 then return rows end
  local handle = m.read_uint32(skel + @SKEL_RESOURCE@)
  local mats = m.read_uint32(skel + @SKEL_MATRICES@)
  if handle == nil or handle == 0 or mats == nil or mats == 0 then return rows end
  local res = m.read_uint32(handle)
  if res == nil or res == 0 then return rows end
  local count = m.read_uint16(res + @BONE_COUNT@) or 0
  for _, j in ipairs(T.joints) do
    if j < count then
      local parent = m.read_uint8(res + @BONE_TABLE@ + j * @BONE_STRIDE@)
      local row = { joint = j, parent = parent, count = count, world = matrix(mats, j) }
      if j > 0 and parent < count then row.parent_world = matrix(mats, parent) end
      rows[#rows + 1] = row
    end
  end
  return rows
end
local function point(at)
  return { f4(m.read_float(at)), f4(m.read_float(at + 4)), f4(m.read_float(at + 8)) }
end
local function place(idx, actor)
  local ent = m.read_uint32(m.read_uint32(@ENTITY_TABLE_OPERAND@) + idx * 4)
  if ent == nil or ent == 0 or m.read_uint32(ent + 0xA0) ~= actor then return nil end
  return { arrival = point(ent + 4), target = point(ent + 0x24),
    drawn = point(actor + 0x5FC),
    heading = f4(m.read_float(ent + 0x18)), rest_heading = f4(m.read_float(ent + 0xE4)),
    ticks = m.read_int16(ent + 0xF0), counter = m.read_uint16(ent + 0x160) }
end
local function sample()
  local actors = {}
  for _, want in ipairs(T.ids) do
    local idx
    if want == 0 then idx = g.player_index() else idx = g.entity_by_server_id(want) end
    if idx ~= nil then
      local sid = g.entity(idx, 'ServerId')
      local actor = g.entity(idx, 'ActorPointer')
      if sid ~= nil and actor ~= nil and actor ~= 0 then
        actors[#actors + 1] = { id = sid, layers = layers(sid, actor), bones = bones(actor),
          place = place(idx, actor) }
      end
    end
  end
  return actors
end
T.h = xi.events.on('frame', function()
  T.frame = T.frame + 1
  local ok, actors = pcall(sample)
  if not ok then
    T.errors = T.errors + 1
    T.last_error = tostring(actors)
    return
  end
  T.n = T.n + 1
  T.ring[#T.ring + 1] = { t = string.format('%.6f', xi.clock()), frame = T.frame, actors = actors }
  if #T.ring > T.max then table.remove(T.ring, 1) end
end, '@TAP@.frame')
T.remove = function()
  pcall(xi.events.off, 'frame', '@TAP@.frame')
  _G.@TAP@ = nil
end
return { installed = true, clock = string.format('%.6f', xi.clock()) }
"""

READ = """
local T = rawget(_G, '@TAP@')
if not T then return { installed = false } end
local out = { installed = true, clock = string.format('%.6f', xi.clock()), frame = T.frame,
  total = T.n, errors = T.errors, last_error = T.last_error, samples = T.ring }
if @CLEAR@ then T.ring = {} end
return out
"""

REMOVE = "local T = rawget(_G, '@TAP@') if T then T.remove() end return { removed = T ~= nil }"


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def substitute(template, subs):
    for key, value in subs.items():
        template = template.replace(key, value)
    return guard(template)


def signature_code(pin):
    return substitute(SIGNATURES, {"@SIG_ADDRS@": ", ".join(str(a) for a, _, _ in pin["signatures"])})


def install_code(pin, ids, max_samples=DEFAULT_MAX, joints=()):
    if not ids:
        raise ReadbackError("name at least one server id; 0 is the player")
    for i in ids:
        if not isinstance(i, int) or not 0 <= i < 1 << 32:
            raise ReadbackError(f"server id out of range: {i!r}")
    if len(joints) > MAX_JOINTS or any(not isinstance(j, int) or not 0 <= j < 256 for j in joints):
        raise ReadbackError(f"--joints takes up to {MAX_JOINTS} joint indices from 0 to 255")
    if not 1 <= max_samples <= MAX_SAMPLES:
        raise ReadbackError(f"--max must be 1 to {MAX_SAMPLES}")
    subs = {
        "@TAP@": TAP,
        "@MAX@": str(max_samples),
        "@IDS@": ", ".join(str(i) for i in ids),
        "@JOINTS@": ", ".join(str(j) for j in joints),
        "@SKEL_RESOURCE@": str(pin["skel_resource"]),
        "@SKEL_MATRICES@": str(pin["skel_matrices"]),
        "@BONE_COUNT@": str(pin["bone_count"]),
        "@BONE_TABLE@": str(pin["bone_table"]),
        "@BONE_STRIDE@": str(pin["bone_stride"]),
        "@MATRIX_STRIDE@": str(pin["matrix_stride"]),
        "@SKELETON@": str(pin["skeleton"]),
        "@SLOTS@": str(pin["slots"]),
        "@SLOT_BASE@": str(pin["slot_base"]),
        "@SLOT_STRIDE@": str(pin["slot_stride"]),
        "@LIST_HEAD@": str(pin["list_head"]),
        "@MAX_NODES@": str(pin["max_nodes"]),
        "@NODE_NAME@": str(pin["node_name"]),
        "@NODE_CLIP@": str(pin["node_clip"]),
        "@CLIP_FRAMES@": str(pin["clip_frames"]),
        "@NODE_LOOPS@": str(pin["node_loops"]),
        "@NODE_FRAME@": str(pin["node_frame"]),
        "@NODE_ACTIVE@": str(pin["node_active"]),
        "@NODE_RATE@": str(pin["node_rate"]),
        "@NODE_SPEED@": str(pin["node_speed"]),
        "@NODE_WEIGHT@": str(pin["node_weight"]),
        "@NODE_INFLUENCE@": str(pin["node_influence"]),
        "@NODE_END@": str(pin["node_end"]),
        "@NODE_NEXT@": str(pin["node_next"]),
        "@ENTITY_TABLE_OPERAND@": str(pin["entity_table_operand"]),
    }
    return substitute(INSTALL, subs)


def check_signatures(pin, sig):
    # An empty Lua table can arrive as a JSON object.
    got = [sig[k] for k in sorted(sig, key=int)] if isinstance(sig, dict) else list(sig)
    if len(got) != len(pin["signatures"]):
        raise ReadbackError(f"expected {len(pin['signatures'])} code signatures, got {len(got)}")
    for (addr, w0, w1), words in zip(pin["signatures"], got):
        have = [int(x) & 0xFFFFFFFF for x in words]
        if have != [w0, w1]:
            raise ReadbackError(
                f"code signature mismatch at {addr:#x}: got {have[0]:#x} {have[1]:#x}; "
                "this is not the recorded build"
            )


def as_list(value):
    if isinstance(value, dict):
        return [value[k] for k in sorted(value, key=int)]
    return list(value or [])


def motion_id(clip):
    return clip[:3] + "?" if len(clip) == 4 else clip


def phase(frame, extent):
    return frame / extent if extent > 0 else None


def reference_clip_mode(end_override, frames, first_frame, seen_at_start):
    """Half-clip modes as the end override and first frame show them; inferred, not verified live."""
    half = (frames + 1) * 0.5
    if end_override > 0:
        return "first_half" if abs(end_override - (half - 1)) < 0.01 else "custom_end"
    if frames > 0 and first_frame >= half - 0.01:
        return "unknown" if seen_at_start else "second_half"
    return "whole"


def rows3(world):
    """Basis rows and their lengths from a row-major 4x4 matrix."""
    rows = [world[4 * r:4 * r + 3] for r in range(3)]
    return rows, [math.sqrt(sum(x * x for x in r)) for r in rows]


def quat_from_rows(r):
    """Quaternion (x, y, z, w) of a row-vector rotation matrix, the D3DX convention, with w kept non-negative."""
    # The column form is the transpose: c[i][j] = r[j][i].
    c = [[r[j][i] for j in range(3)] for i in range(3)]
    tr = c[0][0] + c[1][1] + c[2][2]
    if tr > 0:
        k = 2.0 * math.sqrt(tr + 1.0)
        q = [(c[2][1] - c[1][2]) / k, (c[0][2] - c[2][0]) / k, (c[1][0] - c[0][1]) / k, 0.25 * k]
    else:
        i = max(range(3), key=lambda n: c[n][n])
        j, l = (i + 1) % 3, (i + 2) % 3
        k = 2.0 * math.sqrt(max(1.0 + c[i][i] - c[j][j] - c[l][l], 0.0))
        q = [0.0] * 4
        q[i] = 0.25 * k
        q[j] = (c[j][i] + c[i][j]) / k
        q[l] = (c[l][i] + c[i][l]) / k
        q[3] = (c[l][j] - c[j][l]) / k
    if q[3] < 0:
        q = [-x for x in q]
    n = math.sqrt(sum(x * x for x in q))
    return [x / n for x in q]


def local_pose(world, parent_world):
    """Local rotation and offset of a joint under its parent, from two published world matrices.

    With row vectors the child is local * parent, so the local rotation is child * parent^T on unit basis rows.
    The offset is the child origin in the parent's unit frame, divided by the parent's basis lengths.
    """
    rc, lc = rows3(world)
    rp, lp = rows3(parent_world)
    uc = [[x / (n or 1.0) for x in r] for r, n in zip(rc, lc)]
    up = [[x / (n or 1.0) for x in r] for r, n in zip(rp, lp)]
    local = [[sum(uc[i][k] * up[j][k] for k in range(3)) for j in range(3)] for i in range(3)]
    d = [world[12 + k] - parent_world[12 + k] for k in range(3)]
    offset = [sum(d[k] * up[j][k] for k in range(3)) / (lp[j] or 1.0) for j in range(3)]
    return {"local_rotation": quat_from_rows(local), "local_offset": offset, "basis_lengths": lc}


def normalize_bones(rows):
    out = []
    for row in as_list(rows):
        world = [float(x) for x in as_list(row["world"])]
        bone = {"joint": int(row["joint"]), "parent": int(row["parent"]), "world": world}
        if row.get("parent_world") is not None:
            parent_world = [float(x) for x in as_list(row["parent_world"])]
            bone.update(local_pose(world, parent_world))
        out.append(bone)
    return out


def bevy_point(raw):
    """A reference point in the axes of the Kuluu trace: x, up, and the negated second ground axis."""
    x, down, z = (float(v) for v in as_list(raw))
    return [x, -down, -z]


def normalize_place(raw):
    turn = lambda angle: round(float(angle) * 128 / math.pi) % 256
    return dict({k: bevy_point(raw[k]) for k in ("drawn", "arrival", "target")},
                heading=turn(raw["heading"]), rest_heading=turn(raw["rest_heading"]),
                ticks=int(raw["ticks"]), counter=int(raw["counter"]))


def normalize_reference(doc, offset):
    """Return common samples from a reference ring. `offset` is xi_clock - time.monotonic()."""
    samples, wraps, last = [], {}, {}
    for raw in as_list(doc.get("samples")):
        actors = []
        for actor in as_list(raw.get("actors")):
            layers = []
            for row in as_list(actor.get("layers")):
                key = (actor["id"], row["node"], row["clip"])
                frame, end = float(row["frame"]), float(row["end_override"])
                frames, left, start = int(row["frames"]), int(row["loops_left"]), int(row["loops_start"])
                if key in last and frame < last[key] - 1e-3 and left >= 0:
                    wraps[key] = wraps.get(key, 0) + 1
                last[key] = frame
                extent = end if end > 0 else float(frames)
                if start > 0:
                    limit, done = start, start if left < 0 else start - left
                elif start == 0:
                    limit, done = None, wraps.get(key, 0)
                else:
                    limit, done = None, None
                layers.append({
                    "slot": row["slot"], "depth": row["depth"], "clip": row["clip"],
                    "motion_id": motion_id(row["clip"]), "frame": frame, "extent": extent,
                    "phase": phase(frame, extent), "loops_completed": done, "loop_limit": limit,
                    "finished": left < 0,
                    # Sample 1 is the first after install: a node seen there may have started earlier.
                    "clip_mode": reference_clip_mode(end, frames, float(row["first_frame"]),
                                                     int(row["first_sample"]) == 1),
                    "rate": float(row["rate"]), "speed": float(row["speed"]), "node": row["node"],
                })
            for l, row in zip(layers, as_list(actor.get("layers"))):
                if "influence" in row:
                    l.update(weight=float(row["weight"]), influence=float(row["influence"]))
            slots = [l["slot"] for l in layers]
            for l in layers:
                l["blending"] = slots.count(l["slot"]) > 1
            entry = {"id": actor["id"], "stage": None, "layers": layers}
            if actor.get("bones"):
                entry["bones"] = normalize_bones(actor["bones"])
            if actor.get("place"):
                entry["place"] = normalize_place(actor["place"])
            actors.append(entry)
        samples.append({"t_mono": float(raw["t"]) - offset, "frame": int(raw["frame"]), "actors": actors})
    return samples


def normalize_kuluu(doc, offset):
    """Return common samples from a Kuluu reply. `offset` is host_s - time.monotonic()."""
    samples = []
    for raw in doc.get("samples", []):
        actors = []
        for actor in raw.get("actors", []):
            layers = []
            for row in actor.get("layers", []):
                layers.append({
                    "slot": row["slot"], "depth": 0, "clip": row["clip"], "motion_id": motion_id(row["clip"]),
                    "frame": row["frame"], "extent": row["extent"], "phase": phase(row["frame"], row["extent"]),
                    "loops_completed": row["loops_completed"], "loop_limit": row["loop_limit"],
                    "finished": row["finished"], "blending": row["blending"],
                    # Kuluu plays whole clips; a custom extent is the only range it can hold.
                    "clip_mode": "custom_end" if row["custom_extent"] else "whole",
                })
            actors.append({"id": actor["id"], "stage": actor.get("stage"), "layers": layers,
                           "place": actor.get("place")})
        samples.append({"t_mono": raw["host_s"] - offset, "frame": raw["frame"], "actors": actors})
    return samples


WRAP_FRAME_SLACK = 3.0  # frames: most forward travel across the clip end that still counts as one loop


def restarted(prev, layer):
    """Whether `layer` replays its clip from the start: fewer completed loops, or its frame went back."""
    done, before = layer["loops_completed"], prev["loops_completed"]
    if done is None or before is None:
        return False
    if done < before:
        return True
    return done == before and layer["frame"] < prev["frame"] - RESTART_FRAME_TOLERANCE and not wrapped(prev, layer)


def wrapped(prev, layer):
    """Whether the frame fell because the clip looped: it ran off the end and came in near 0.

    An unlimited clip keeps `loops_completed` unchanged at a wrap. The forward distance from the
    old frame to the new one, through the clip end, must stay within a few playback steps.
    """
    extent = layer.get("extent")
    if not extent or layer["frame"] >= prev["frame"]:
        return False
    return (extent - prev["frame"]) + layer["frame"] <= WRAP_FRAME_SLACK


def _layer_key(actor_id, layer):
    return (actor_id, layer["slot"], layer.get("node", layer["depth"]), layer["clip"])


def merge_reads(docs):
    """Combine consecutive reads of one client into one sample list and its read-start indexes.

    A reference read counts `loops_completed` only from its own first sample, so a clip that keeps
    playing across a read boundary appears to drop back to zero loops. This adds the previous
    read's count to every sample of a layer that continues across the boundary, and records where
    each read after the first starts. `transitions` then reports those samples as seen at the
    start of a read, not as a restart. What happened in the gap between two reads is not observed.
    """
    samples, read_starts = [], []
    for doc in docs:
        part = list(doc.get("samples") or [])
        if not part:
            continue
        if samples:
            read_starts.append(len(samples))
            before = {_layer_key(actor["id"], layer): layer.get("loops_completed")
                      for actor in samples[-1]["actors"] for layer in actor["layers"]}
            for index, sample in enumerate(part):
                actors = []
                for actor in sample["actors"]:
                    layers = []
                    for layer in actor["layers"]:
                        was = before.get(_layer_key(actor["id"], layer))
                        done = layer.get("loops_completed")
                        if was is not None and done is not None:
                            layer = dict(layer, loops_completed=done + was)
                        layers.append(layer)
                    actors.append(dict(actor, layers=layers))
                part[index] = dict(sample, actors=actors)
        samples.extend(part)
    return samples, read_starts


def transitions(samples, read_starts=()):
    """Start, loop, finish and end events per (actor, slot, depth, clip).

    A clip already playing in the first sample also gets a start, with `seen_at_start` true. It
    may have started before the trace window. A read that drains the ring therefore gives each clip
    playing at the boundary a false start. A clip that replays in the same layer gets a start with
    `restart` true.

    `read_starts` names the first sample of each read after the first, as `merge_reads` returns.
    A clip playing there gets a start with `seen_at_start` true and `restart` false: a replay in
    the unobserved gap between reads cannot be told from a clip that kept playing.
    """
    boundaries = set(read_starts)
    events, live = [], {}
    for index, s in enumerate(samples):
        seen = set()
        boundary = index in boundaries
        for actor in s["actors"]:
            for l in actor["layers"]:
                key = _layer_key(actor["id"], l)
                seen.add(key)
                base = {"t_mono": s["t_mono"], "frame": s["frame"], "id": actor["id"], "slot": l["slot"],
                        "clip": l["clip"], "loops_completed": l["loops_completed"]}
                prev = live.get(key)
                if prev is None or boundary or restarted(prev, l):
                    events.append(dict(base, event="start", clip_mode=l["clip_mode"], loop_limit=l["loop_limit"],
                                       seen_at_start=index == 0 or boundary,
                                       restart=prev is not None and not boundary))
                elif (l["loops_completed"] or 0) > (prev["loops_completed"] or 0):
                    events.append(dict(base, event="loop"))
                elif prev is not None and wrapped(prev, l):
                    events.append(dict(base, event="loop", wrap=True))
                if l["finished"] and not (prev or {}).get("finished"):
                    events.append(dict(base, event="finish"))
                live[key] = l
        for key in [k for k in live if k not in seen]:
            gone = live.pop(key)
            events.append({"t_mono": s["t_mono"], "frame": s["frame"], "id": key[0], "slot": key[1],
                           "clip": key[3], "loops_completed": gone["loops_completed"], "event": "end"})
    return events


def trace_document(client, identity, offset, err, samples, extra=None):
    doc = {"type": "motion_trace", "client": client, "identity": identity,
           "clock_offset": {"client_minus_monotonic_s": offset, "error_s": err},
           "samples": samples, "transitions": transitions(samples)}
    doc.update(extra or {})
    return doc


class KuluuSocket:
    def __init__(self, path, timeout=10.0, command="motion_trace"):
        self.command = command
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(timeout)
        self.sock.connect(path)
        self.buf = b""

    def call(self, **cmd):
        """Send one trace command; return its reply. Other event lines are skipped."""
        self.sock.sendall((json.dumps({"cmd": self.command, **cmd}) + "\n").encode())
        while True:
            while b"\n" in self.buf:
                line, self.buf = self.buf.split(b"\n", 1)
                if not line.strip():
                    continue
                msg = json.loads(line)
                if msg.get("type") == self.command:
                    return msg
                if msg.get("type") == "error" and self.command in str(msg.get("message", "")):
                    raise RuntimeError(msg["message"])
            data = self.sock.recv(1 << 20)
            if not data:
                raise ConnectionError("agent socket closed")
            self.buf += data


def kuluu_clock_offset(ks, rounds=9):
    """Return (offset, error): host_s - time.monotonic(), from the tightest round trip."""
    best = None
    for _ in range(rounds):
        a = time.monotonic()
        c = ks.call(op="clock")["host_s"]
        b = time.monotonic()
        if best is None or b - a < best[1]:
            best = (c - (a + b) / 2, (b - a) / 2)
    return best


def write_out(doc, out):
    text = json.dumps(doc, indent=1)
    if out:
        Path(out).write_text(text + "\n")
        print(f"{len(doc['samples'])} samples, {len(doc['transitions'])} transitions -> {out}")
    else:
        print(text)


def parse_ids(text):
    return [int(x, 0) for x in text.split(",") if x.strip()]


def run_reference(args):
    commit = read_stamp_commit(args.reference_root, args.port)
    pin = lookup_pin(commit, args.game_build)
    identity = {"reference": commit, "game": args.game_build}
    ctl = Control(args.port)
    if args.op == "install":
        code = install_code(pin, parse_ids(args.ids), args.max, parse_ids(args.joints))
        res = ctl.lua(signature_code(pin))
        check_signatures(pin, (json.loads(res) if isinstance(res, str) else res)["sig"])
        print(json.dumps(ctl.lua(code)))
    elif args.op == "read":
        offset, err = clock_offset(ctl)
        raw = ctl.lua(guard(READ.replace("@TAP@", TAP).replace("@CLEAR@", "true" if args.clear else "false")))
        if not raw.get("installed"):
            raise ReadbackError("no motion trace is installed; run install first")
        extra = {"total": raw.get("total"), "errors": raw.get("errors"), "last_error": raw.get("last_error")}
        write_out(trace_document("reference", identity, offset, err, normalize_reference(raw, offset), extra),
                  args.out)
    else:
        print(json.dumps(ctl.lua(REMOVE.replace("@TAP@", TAP))))


def run_kuluu(args):
    ks = KuluuSocket(args.socket)
    if args.op == "start":
        ids = parse_ids(args.ids) or None
        print(json.dumps(ks.call(op="start", ids=ids, capacity=args.capacity)))
    elif args.op == "read":
        offset, err = kuluu_clock_offset(ks)
        raw = ks.call(op="read", keep=args.keep)
        extra = {"dropped": raw.get("dropped"), "active": raw.get("active")}
        write_out(trace_document("kuluu", {"socket": args.socket}, offset, err, normalize_kuluu(raw, offset), extra),
                  args.out)
    else:
        print(json.dumps(ks.call(op="stop")))


def run_merge(args):
    docs = []
    for path in args.inputs:
        with open(path) as f:
            docs.append(json.load(f))
    samples, read_starts = merge_reads(docs)
    doc = {"type": "motion_trace_merge", "client": docs[0].get("client"), "sources": list(args.inputs),
           "read_starts": read_starts, "samples": samples, "transitions": transitions(samples, read_starts)}
    write_out(doc, args.out)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="client", required=True)
    mg = sub.add_parser("merge", help="combine reads of one client without false restarts at read boundaries")
    mg.add_argument("--out")
    mg.add_argument("inputs", nargs="+", help="trace JSON files from consecutive reads, oldest first")
    ref = sub.add_parser("reference")
    ref.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ref.add_argument("--reference-root", default=None,
                    help="default: tree of the reference listening on --port, else reference/baseline.json")
    ref.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    rops = ref.add_subparsers(dest="op", required=True)
    p = rops.add_parser("install")
    p.add_argument("--ids", default="0", help="comma list of server ids; 0 is the player")
    p.add_argument("--max", type=int, default=DEFAULT_MAX, help="ring size in samples")
    p.add_argument("--joints", default="", help="comma list of joint indices to record world matrices for")
    p = rops.add_parser("read")
    p.add_argument("--clear", action="store_true")
    p.add_argument("--out")
    rops.add_parser("remove")
    kul = sub.add_parser("kuluu")
    kul.add_argument("--socket", required=True, help="Kuluu FFXI_AGENT_LISTEN Unix socket path you own")
    kops = kul.add_subparsers(dest="op", required=True)
    p = kops.add_parser("start")
    p.add_argument("--ids", default="", help="comma list of server ids (default: every actor)")
    p.add_argument("--capacity", type=int)
    p = kops.add_parser("read")
    p.add_argument("--keep", action="store_true", help="leave the samples in the buffer")
    p.add_argument("--out")
    kops.add_parser("stop")
    args = ap.parse_args(argv)
    if args.client == "merge":
        try:
            run_merge(args)
        except (OSError, KeyError, ValueError) as err:
            print(f"motion_trace: {err}", file=sys.stderr)
            return 2
        return 0
    if args.op in ("install", "start"):
        client_pacing.require([args.port if args.client == "reference" else args.socket], client_pacing.TIMING_FPS, "motion_trace")
    try:
        (run_reference if args.client == "reference" else run_kuluu)(args)
    except (ReadbackError, OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"motion_trace: {err}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
