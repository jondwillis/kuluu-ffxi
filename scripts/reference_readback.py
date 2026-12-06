#!/usr/bin/env python3
"""Read Config option values, the model-pass counter, the sun screen anchor and the sun box from an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only
xi.memory reads. Guest addresses live in PINS below, keyed by the pinned
reference commit and the game build. A different pin, or code bytes that differ
from the recorded signature, fails closed.

The sun reading (--sun) projects the sun disc anchor with the rule of the
lens-flare draw. See SUN_RULE below and docs/sun-lens-flare-research-20261202.md.

The wind reading (--wind) returns the scene wind pair and the event save slot (WIND_RULE below).
The actor flag reading (--actor-flags) returns the flag word of loaded actor slots (ACTOR_FLAGS_RULE below).

The sun box reading (--sun-box) adds the occlusion box rectangle of the last
occlusion query, read from its vertex buffer. See SUN_BOX_RULE below.

Usage:
  python3 scripts/reference_readback.py --port PORT --option 0x3c --option 0x3e --models
  python3 scripts/reference_readback.py --port PORT --sun
  python3 scripts/reference_readback.py --port PORT --sun-box --samples 5 --interval 0.5
  python3 scripts/reference_readback.py --port PORT --wind
  python3 scripts/reference_readback.py --port PORT --actor-flags --index 0x1a
  python3 scripts/reference_readback.py --port PORT --se-concurrency
"""
import argparse
import json
import math
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# Addresses observed on the running game (kuluu-next-1tch, survey-485f-w37).
# The generated C tree describes a different layout, so they are not taken from it.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "config_singleton": 0x10663884,  # pointer to the config object; +4 holds the entry array
        "entry_stride": 44,
        "entry_value": 8,
        "model_counter": 0x1048B500,
        "model_limit": 0x1048B504,
        # Code bytes that must match before any read: address, two little-endian words.
        "signature": (0x10082D70, 0xC73C6A56, 0x48B50005),
        "sun": {
            # From a static reading of the pinned unpacked image; the projection path is unchecked
            # live. The environment and camera fields were read live in
            # docs/sun-direction-observations-20261129.json. Contract: docs/sun-lens-flare-research-20261202.md.
            "environment": 0x1065DCBC,  # pointer to the root environment
            "travel_dir": 0x24,  # 3 f32: light travel direction D; the sun is at -D
            "anchor": 0x34,  # 3 f32: disc anchor, camera eye - 1000 D
            "clock_override": 0x1C8,  # i32 ticks, -1 = none
            "tilt": 0x1CC,  # i16 whole degrees
            "game": 0x10457AAC,  # pointer; +0x50 is the main camera
            "camera_slot": 0x50,
            "eye": 0x44,  # 3 f32 on the camera
            "renderer": 0x1047D158,  # pointer to the scene renderer
            "projection": 0xB10,  # 4x4 f32 projection the flare draw uses
            "half_size": 0xDC0,  # 2 f32: viewport width / 2, height / 2
            "device": 0xDC8,  # pointer; the viewport table below
            "viewport_index": 0x158,  # u8 on the device
            "viewport_table": 0x98,  # 24-byte records; i32 width at +8, height at +0xC
            "viewport_stride": 24,
            "view_holder": 0x1047CD64,  # pointer; +0x10 is the view matrix taken at frame start
            "view": 0x10,
            # Code words that must match before any read: (address, little-endian word).
            "signature": (
                (0x10015251, 0x10457AAC),  # main camera getter: game global
                (0x10015255, 0xC350408B),  # ... camera at +0x50
                (0x10188E6E, 0x1065DCBC),  # celestial update: root environment global
                (0x10188E74, 0x0001CC88),  # ... tilt word at +0x1CC
                (0x10188FE9, 0x00B49ED9),  # ... anchor write at +0xB4
                (0x10189032, 0xD9344689),  # ... anchor copy to +0x34
                (0x10189067, 0x8B244689),  # ... travel direction copy to +0x24
                (0x100549D6, 0x1047D158),  # flare draw: renderer global
                (0x100549E3, 0x0DC480D9),  # ... half height at +0xDC4
                (0x100549ED, 0x0DC080D9),  # ... half width at +0xDC0
                (0x100549F7, 0x00000B10),  # ... projection at +0xB10
                (0x100549FF, 0x1047CD64),  # ... view holder global
                (0x100441D0, 0x5610738D),  # view snapshot at holder +0x10
                (0x10009E04, 0x00000158),  # viewport getter: index byte
                (0x10009E0E, 0x00000098),  # ... table offset
                (0x1006A2C8, 0x0DC09BD9),  # renderer: half width written each frame
                (0x1006A2EB, 0x0DC49BD9),  # ... half height
            ),
            "box": {
                # The occlusion box quad of the last occlusion query, from a static reading of the
                # pinned unpacked image; unchecked live. Contract: SUN_BOX_RULE below.
                # Pre-transformed vertices, 20 bytes each; f32 x and y at +0 and +4.
                "vertices": (0x10355068, 0x1035507C, 0x10355090, 0x103550A4),  # (L,T) (R,T) (L,B) (R,B)
                "clamp_px": 256,  # left and top are clamped to -256, right and bottom to size + 256
                "signature": (
                    (0x10054A48, 0x1032C088),  # flare draw: box half width = viewport width x [0x1032C088]
                    (0x10054A70, 0x1032C088),  # ... box half height = viewport height x [0x1032C088]
                    (0x1032C088, 0x3D000000),  # ... that constant is 1/32
                    (0x10054AE3, 0x00017799),  # ... call to the occlusion query wrapper 0x1006C280
                    (0x1006C34B, 0xFFFFFF00),  # query: the -256 clamp
                    (0x1006C4BB, 0x34244C8D),  # ... passes the unclipped rectangle to the box writer
                    (0x1006C4CF, 0x0000005D),  # ... call to the box writer 0x1006C530
                    (0x1006C53E, 0x10355068),  # box writer: left to vertex 0 x
                    (0x1006C550, 0x1035507C),  # ... right to vertex 1 x
                    (0x1006C56A, 0x10355094),  # ... bottom to vertex 2 y
                    (0x1006C57C, 0x103550A8),  # ... bottom to vertex 3 y
                ),
            },
        },
        "wind": {
            # Scene wind pair of the root environment and the event-VM save slot, from a static
            # reading of the pinned unpacked image; unchecked live. Contract: WIND_RULE below.
            "environment": 0x1065DCBC,  # pointer to the root environment
            "wind_a": 0x138,  # u32 on the environment
            "wind_b": 0x13C,  # u32 on the environment
            "saved_a": 0x10489460,  # u32 global: pair saved at the first event write
            "saved_b": 0x1048A99C,
            "saved_flag": 0x10489B28,  # u32 global: 1 while a saved pair awaits restore
            "signature": (
                (0x100BA0D3, 0x1065DCBC),  # event wind write: environment global
                (0x100BA0DB, 0x00000138),  # ... first operand to +0x138
                (0x100BA0EE, 0x0000013C),  # ... second operand to +0x13C
                (0x100BA041, 0x10489B28),  # save helper: saved flag global
                (0x100BA056, 0x10489460),  # ... saves +0x138 here
                (0x100BA062, 0x1048A99C),  # ... saves +0x13C here
                (0x100BA094, 0x10489460),  # restore helper: reads the saved first value
            ),
        },
        "actors": {
            # Actor slot table and the flag word the event render-flag opcode edits, from a static
            # reading of the pinned unpacked image; unchecked live. Contract: ACTOR_FLAGS_RULE below.
            "table": 0x10481CA0,  # array of actor record pointers, 4 bytes per slot index
            "slots": 0x900,
            "flags": 0x120,  # u32 on the actor record
            "event_bit": 0x200000,
            "signature": (
                (0x100B5A49, 0x10481CA0),  # event render-flag opcode: actor table
                (0x100B5A67, 0x00000120),  # ... reads the flag word at +0x120
                (0x100B5A73, 0x00200000),  # ... changes bit 0x200000 only
                (0x100B5A7C, 0x00000120),  # ... writes the word back at +0x120
            ),
        },
        "se_concurrency": {
            # One global byte the event sound-concurrency opcode (0xD9) sets and the sound mixer
            # reads to raise its voice limit, from a static reading of the pinned unpacked image;
            # unchecked live. Contract: SE_CONCURRENCY_RULE below.
            "flag": 0x10464AD4,
            "raised_limit": 20,
            "signature": (
                (0x100B7BF7, 0x10464AD4),  # event opcode 0xD9 handler: stores the flag byte
                (0x10038365, 0x10464AD4),  # mixer: reads the flag byte
                (0x1003836E, 0x00000014),  # ... and loads the raised limit of 20 when it is set
                (0x100356DA, 0x10464AD4),  # init: writes the flag byte
            ),
        },
    },
}

FORBIDDEN = ("write_", "alloc", "ffi.cast", "ffi.", "os.", "io.", "require", "load")

TEMPLATE = """
local m = xi.memory
local out = { sig = { m.read_uint32(@SIG_ADDR@), m.read_uint32(@SIG_ADDR@ + 4) }, options = {} }
local base = m.read_uint32(m.read_uint32(@SINGLETON@) + 4)
for _, n in ipairs({ @OPTIONS@ }) do
  out.options[tostring(n)] = m.read_int32(base + @STRIDE@ * n + @VALUE@)
end
out.counter = m.read_int32(@COUNTER@)
out.limit = m.read_int32(@LIMIT@)
return out
"""


class ReadbackError(Exception):
    pass


def guard(code):
    """Refuse templates that could write or reach outside xi.memory reads."""
    for word in FORBIDDEN:
        if word in code:
            raise ReadbackError(f"template contains forbidden text {word!r}")
    return code


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def build_code(pin, options):
    for n in options:
        if not isinstance(n, int) or not 0 <= n < 0x400:
            raise ReadbackError(f"option number out of range: {n!r}")
    sig_addr, _, _ = pin["signature"]
    subs = {
        "@SIG_ADDR@": str(sig_addr),
        "@SINGLETON@": str(pin["config_singleton"]),
        "@OPTIONS@": ", ".join(str(n) for n in options),
        "@STRIDE@": str(pin["entry_stride"]),
        "@VALUE@": str(pin["entry_value"]),
        "@COUNTER@": str(pin["model_counter"]),
        "@LIMIT@": str(pin["model_limit"]),
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, value)
    return guard(code)


def check_signature(pin, sig):
    _, w0, w1 = pin["signature"]
    got = [int(x) & 0xFFFFFFFF for x in sig]
    if got != [w0, w1]:
        raise ReadbackError(
            f"code signature mismatch at {pin['signature'][0]:#x}: got {got[0]:#x} {got[1]:#x}; "
            "this is not the recorded build"
        )


SUN_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
@BOXSIG@
local function floats(a, n)
  local t = {}
  for i = 0, n - 1 do t[i + 1] = m.read_float(a + 4 * i) end
  return t
end
local ok, err = pcall(function()
  local env = m.read_uint32(@ENV@)
  local rnd = m.read_uint32(@RENDERER@)
  local holder = m.read_uint32(@HOLDER@)
  if env == 0 or rnd == 0 or holder == 0 then error('scene objects not created') end
  out.travel = floats(env + @TRAVEL@, 3)
  out.anchor = floats(env + @ANCHOR@, 3)
  out.override = m.read_int32(env + @OVERRIDE@)
  out.tilt = m.read_int16(env + @TILT@)
  local cam = m.read_uint32(m.read_uint32(@GAME@) + @CAMSLOT@)
  if cam ~= 0 then out.eye = floats(cam + @EYE@, 3) end
  out.view = floats(holder + @VIEW@, 16)
  out.proj = floats(rnd + @PROJ@, 16)
  out.half = floats(rnd + @HALF@, 2)
  local dev = m.read_uint32(rnd + @DEVICE@)
  local rec = dev + @VPTABLE@ + @VPSTRIDE@ * m.read_uint8(dev + @VPINDEX@)
  out.viewport = { m.read_int32(rec + 8), m.read_int32(rec + 12) }
@BOXREAD@
end)
if not ok then out.error = tostring(err) end
return out
"""

# SUN_RULE, in our words, from the lens-flare draw (0x100548D0) and its projection helper:
# - A point p goes through the view matrix as a row vector (affine part), then through the
#   projection. Only clip x, clip y and clip w are used.
# - The point is in front when clip w >= 0; the flare and glare are skipped when w < 0.
# - Screen x = (x / |w| + 1) * width / 2 and screen y = (1 - y / |w|) * height / 2, in viewport
#   pixels with y down. A w of exactly 0 counts as 1. The viewport origin is not added.
# - The disc sits at eye + 1000 S, where S is the unit direction to the sun, so the eye cancels in
#   view space. The primary reading projects 1000 S through the view rotation; the anchor reading
#   projects the stored world anchor through the full view as a cross-check of the same frame.
SUN_DISTANCE = 1000.0


BOX_SIG_LUA = """out.boxsig = {}
for _, a in ipairs({ @BOXSIGADDRS@ }) do out.boxsig[#out.boxsig + 1] = m.read_uint32(a) end"""

BOX_READ_LUA = """  out.box = {}
  for _, a in ipairs({ @BOXVERTS@ }) do out.box[#out.box + 1] = { m.read_float(a), m.read_float(a + 4) } end"""

# SUN_BOX_RULE, in our words, from the flare draw (0x100548D0) and the occlusion query
# (0x1006C280, 0x1006C300, 0x1006C530):
# - The flare draw builds a rectangle centred on the projected sun. Its half-size is the viewport
#   width / 32 by the viewport height / 32, so the box is W/16 by H/16.
# - The query converts each edge to an integer, truncating toward zero, and sorts the edges.
#   Left and top are clamped to no less than -256; right and bottom to less than size + 256.
# - The box writer stores that rectangle, not yet clipped to the viewport, as the corners of a
#   pre-transformed quad in a static vertex buffer. The values stay there until the next query.
# - The writer runs only when part of the box is on screen. Other occlusion-query callers write
#   the same buffer, so a reading is the sun box only when its centre is on the projected sun.


def build_sun_code(pin, box=False):
    sun = pin.get("sun")
    if not sun:
        raise ReadbackError("this reference pin has no sun layout")
    if box and not sun.get("box"):
        raise ReadbackError("this reference pin has no sun box layout")
    boxsig = BOX_SIG_LUA.replace("@BOXSIGADDRS@", ", ".join(str(a) for a, _ in sun["box"]["signature"])) if box else ""
    boxread = BOX_READ_LUA.replace("@BOXVERTS@", ", ".join(str(a) for a in sun["box"]["vertices"])) if box else ""
    subs = {
        "@BOXSIG@": boxsig, "@BOXREAD@": boxread,
        "@SIGADDRS@": ", ".join(str(a) for a, _ in sun["signature"]),
        "@ENV@": sun["environment"], "@RENDERER@": sun["renderer"], "@HOLDER@": sun["view_holder"],
        "@TRAVEL@": sun["travel_dir"], "@ANCHOR@": sun["anchor"],
        "@OVERRIDE@": sun["clock_override"], "@TILT@": sun["tilt"],
        "@GAME@": sun["game"], "@CAMSLOT@": sun["camera_slot"], "@EYE@": sun["eye"],
        "@VIEW@": sun["view"], "@PROJ@": sun["projection"], "@HALF@": sun["half_size"],
        "@DEVICE@": sun["device"], "@VPTABLE@": sun["viewport_table"],
        "@VPSTRIDE@": sun["viewport_stride"], "@VPINDEX@": sun["viewport_index"],
    }
    code = SUN_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def check_sun_signature(pin, sig):
    expected = [word for _, word in pin["sun"]["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        where = pin["sun"]["signature"][bad][0] if bad < len(expected) else pin["sun"]["signature"][-1][0]
        raise ReadbackError(f"sun code signature mismatch at {where:#x}; this is not the recorded build")


def project(point, view, proj, half, translate=True):
    """Screen (x, y) in viewport pixels, y down, and clip w, by SUN_RULE."""
    v = [sum(point[i] * view[4 * i + j] for i in range(3)) + (view[12 + j] if translate else 0.0)
         for j in range(3)]
    x, y, w = (sum(v[i] * proj[4 * i + j] for i in range(3)) + proj[12 + j] for j in (0, 1, 3))
    d = abs(w) if w != 0 else 1.0
    return (x / d + 1.0) * half[0], (1.0 - y / d) * half[1], w


def _finite(values, n, name):
    if not isinstance(values, list) or len(values) != n:
        raise ReadbackError(f"sun reply field {name} is not {n} numbers")
    out = [float(v) for v in values]
    if not all(math.isfinite(v) for v in out):
        raise ReadbackError(f"sun reply field {name} is not finite")
    return out


def sun_screen_of(reply, pin):
    """The sun screen anchor from one SUN_TEMPLATE reply, in the pair_state sun_screen schema.

    x, y and screen_px are viewport pixels with y down; u and v divide them by the viewport size.
    sun_direction uses Kuluu's Bevy axes (x, -y, -z); sun_direction_ffxi keeps FFXI axes (Y down).
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected sun reply: {reply!r}"[:200])
    check_sun_signature(pin, reply["sig"])
    if reply.get("error"):
        raise ReadbackError(f"sun readback failed: {reply['error']}")
    travel = _finite(reply.get("travel"), 3, "travel")
    anchor = _finite(reply.get("anchor"), 3, "anchor")
    view = _finite(reply.get("view"), 16, "view")
    proj = _finite(reply.get("proj"), 16, "proj")
    half = _finite(reply.get("half"), 2, "half")
    width, height = (int(v) for v in _finite(reply.get("viewport"), 2, "viewport"))
    length = math.sqrt(sum(t * t for t in travel))
    if length < 1e-6 or half[0] <= 0 or half[1] <= 0:
        raise ReadbackError("sun direction or viewport is empty")
    to_sun = [-t / length for t in travel]
    x, y, w = project([SUN_DISTANCE * s for s in to_sun], view, proj, half, translate=False)
    ax, ay, aw = project(anchor, view, proj, half)
    in_front = w >= 0
    on_screen = in_front and 0 <= x <= width and 0 <= y <= height
    eye = reply.get("eye")
    return {
        "x": round(x, 2) if in_front else None,
        "y": round(y, 2) if in_front else None,
        "u": round(x / width, 5) if in_front and width else None,
        "v": round(y / height, 5) if in_front and height else None,
        "screen_px": [round(x, 2), round(y, 2)] if in_front else None,
        "in_front": in_front,
        "on_screen": on_screen,
        "target_size_px": [width, height],
        "sun_direction": [round(to_sun[0], 5), round(-to_sun[1], 5), round(-to_sun[2], 5)],
        "sun_direction_ffxi": [round(s, 5) for s in to_sun],
        "sun_above_horizon": to_sun[1] < 0,
        "anchor_px": [round(ax, 2), round(ay, 2)] if aw >= 0 else None,
        "tilt_deg": reply.get("tilt"),
        "clock_override_ticks": reply.get("override"),
        "eye": [round(float(e), 3) for e in eye] if isinstance(eye, list) else None,
    }


def read_sun_screen(ctl, pin):
    return sun_screen_of(ctl.lua(build_sun_code(pin)), pin)


def check_box_signature(pin, sig):
    expected = [word for _, word in pin["sun"]["box"]["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        table = pin["sun"]["box"]["signature"]
        where = table[bad][0] if bad < len(expected) else table[-1][0]
        raise ReadbackError(f"sun box code signature mismatch at {where:#x}; this is not the recorded build")


def box_of(corners, size, clamp_px):
    """One box rectangle from the four (x, y) quad corners in SUN_BOX_RULE order.

    `consistent` is False when the corners do not form one axis-aligned rectangle, for example
    a read torn by a concurrent write. `clamped` is True when an edge sits on the -256 or
    size + 256 clamp, so the extent is not the box size.
    """
    if not isinstance(corners, list) or len(corners) != 4:
        raise ReadbackError("sun box reply is not four corners")
    pts = [_finite(c, 2, "box corner") for c in corners]
    (l0, t0), (r0, t1), (l1, b0), (r1, b1) = pts
    left, top, right, bottom = l0, t0, r0, b0
    consistent = l0 == l1 and r0 == r1 and t0 == t1 and b0 == b1 and right > left and bottom > top
    width, height = size
    clamped = left <= -clamp_px or top <= -clamp_px or right >= width + clamp_px or bottom >= height + clamp_px
    return {
        "left": left, "top": top, "right": right, "bottom": bottom,
        "width": right - left, "height": bottom - top,
        "centre": [(left + right) / 2, (top + bottom) / 2],
        "consistent": consistent, "clamped": clamped,
    }


def sun_box_of(reply, pin, centre_tol_px=4.0):
    """The sun screen anchor and the occlusion box from one reply of build_sun_code(pin, box=True).

    The box is in viewport pixels, y down. `matches_sun` holds when the box is consistent,
    not clamped, and its centre lies within `centre_tol_px` of the projected sun on both axes.
    Only a matching box is the sun box (SUN_BOX_RULE).
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "boxsig" not in reply:
        raise ReadbackError(f"unexpected sun box reply: {reply!r}"[:200])
    check_box_signature(pin, reply["boxsig"])
    sun = sun_screen_of(reply, pin)
    box = box_of(reply.get("box"), sun["target_size_px"], pin["sun"]["box"]["clamp_px"])
    if sun["in_front"]:
        dx, dy = box["centre"][0] - sun["x"], box["centre"][1] - sun["y"]
        box["centre_error_px"] = [round(dx, 2), round(dy, 2)]
        near = abs(dx) <= centre_tol_px and abs(dy) <= centre_tol_px
    else:
        box["centre_error_px"], near = None, False
    box["matches_sun"] = bool(near and box["consistent"] and not box["clamped"])
    return {"sun": sun, "box": box}


def read_sun_box(ctl, pin, samples=1, interval=0.5, centre_tol_px=4.0, sleep=time.sleep):
    """`samples` readings `interval` seconds apart. Each is {"t", "sun", "box"}."""
    code = build_sun_code(pin, box=True)
    out = []
    for i in range(max(1, int(samples))):
        if i:
            sleep(interval)
        reading = sun_box_of(ctl.lua(code), pin, centre_tol_px)
        reading["t"] = round(time.time(), 3)
        out.append(reading)
    return out


WIND_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
local env = m.read_uint32(@ENV@)
if env ~= 0 then
  out.a = m.read_uint32(env + @WA@)
  out.b = m.read_uint32(env + @WB@)
  out.a_f = m.read_float(env + @WA@)
  out.b_f = m.read_float(env + @WB@)
end
out.saved_flag = m.read_uint32(@SFLAG@)
out.saved_a = m.read_uint32(@SA@)
out.saved_b = m.read_uint32(@SB@)
return out
"""

# WIND_RULE, in our words, from the event opcode that sets the wind and its save and restore helpers:
# - The root environment holds two 32-bit values at +0x138 and +0x13C. They are the scene wind pair.
# - The first event wind write copies the current pair to two globals and sets a flag. Later
#   writes in the same event overwrite the pair and leave the saved copy alone.
# - The restore helper writes the saved pair back and clears the flag when the event ends.
# - So during the event `saved_flag` is 1 and the saved pair equals the rest values; after it,
#   the flag is 0 and the pair equals the rest values again. The values are read as raw words;
#   `a_f` and `b_f` give the same bits as f32. Their unit is not established.

ACTOR_FLAGS_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, slots = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
for _, i in ipairs({ @INDEXES@ }) do
  local p = m.read_uint32(@TABLE@ + 4 * i)
  if p ~= 0 then out.slots[#out.slots + 1] = { i, m.read_uint32(p + @FLAGS@) } end
end
return out
"""

# ACTOR_FLAGS_RULE, in our words, from the event opcode that sets or clears an actor flag:
# - The event object names an actor slot index. The actor table maps the index to a record, or to
#   zero when the slot is empty.
# - The opcode sets bit 0x200000 of the u32 at record +0x120 when its operand byte is odd and
#   clears it when even. No other bit changes.
# - Readers of that bit are not yet named; the visible effect needs a live toggle.
# - A reading lists only slots that hold a record. An empty slot has no entry.
MAX_ACTOR_READ = 0x900


def _check_words(table, sig, what):
    expected = [word for _, word in table]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        where = table[bad][0] if bad < len(table) else table[-1][0]
        raise ReadbackError(f"{what} code signature mismatch at {where:#x}; this is not the recorded build")


def build_wind_code(pin):
    wind = pin.get("wind")
    if not wind:
        raise ReadbackError("this reference pin has no wind layout")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in wind["signature"]),
        "@ENV@": wind["environment"], "@WA@": wind["wind_a"], "@WB@": wind["wind_b"],
        "@SFLAG@": wind["saved_flag"], "@SA@": wind["saved_a"], "@SB@": wind["saved_b"],
    }
    code = WIND_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def wind_of(reply, pin):
    """The scene wind pair from one WIND_TEMPLATE reply.

    Returns {"a", "b"} raw u32 words, {"a_f", "b_f"} as f32, and {"saved": {"active", "a", "b"}}
    for the event-VM save slot. Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected wind reply: {reply!r}"[:200])
    _check_words(pin["wind"]["signature"], reply["sig"], "wind")
    if "a" not in reply or "b" not in reply:
        raise ReadbackError("scene objects not created")
    out = {"a": int(reply["a"]) & 0xFFFFFFFF, "b": int(reply["b"]) & 0xFFFFFFFF,
           "saved": {"active": int(reply.get("saved_flag", 0)) == 1,
                     "a": int(reply.get("saved_a", 0)) & 0xFFFFFFFF, "b": int(reply.get("saved_b", 0)) & 0xFFFFFFFF}}
    for key in ("a_f", "b_f"):
        value = reply.get(key)
        out[key] = float(value) if isinstance(value, (int, float)) and math.isfinite(value) else None
    return out


def read_wind(ctl, pin):
    return wind_of(ctl.lua(build_wind_code(pin)), pin)


def build_actor_flags_code(pin, indexes=None):
    actors = pin.get("actors")
    if not actors:
        raise ReadbackError("this reference pin has no actor flag layout")
    indexes = list(range(actors["slots"])) if indexes is None else list(indexes)
    for i in indexes:
        if not isinstance(i, int) or isinstance(i, bool) or not 0 <= i < actors["slots"]:
            raise ReadbackError(f"actor slot index out of range: {i!r}")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in actors["signature"]),
        "@INDEXES@": ", ".join(str(i) for i in indexes),
        "@TABLE@": actors["table"], "@FLAGS@": actors["flags"],
    }
    code = ACTOR_FLAGS_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def actor_flags_of(reply, pin):
    """Flag words of the loaded actor slots from one ACTOR_FLAGS_TEMPLATE reply.

    Returns [{"index", "flags", "event_bit"}] sorted by index; `event_bit` is whether the bit the
    event render-flag opcode edits is set. Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or not isinstance(reply.get("slots"), list):
        raise ReadbackError(f"unexpected actor flags reply: {reply!r}"[:200])
    _check_words(pin["actors"]["signature"], reply["sig"], "actor flags")
    bit = pin["actors"]["event_bit"]
    rows = []
    for slot in reply["slots"]:
        if not isinstance(slot, list) or len(slot) != 2:
            raise ReadbackError("actor flags reply holds a malformed slot")
        flags = int(slot[1]) & 0xFFFFFFFF
        rows.append({"index": int(slot[0]), "flags": flags, "event_bit": bool(flags & bit)})
    return sorted(rows, key=lambda r: r["index"])


def read_actor_flags(ctl, pin, indexes=None):
    return actor_flags_of(ctl.lua(build_actor_flags_code(pin, indexes)), pin)


SE_CONCURRENCY_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
out.flag = m.read_uint8(@FLAG@)
return out
"""

# SE_CONCURRENCY_RULE, in our words, from the event opcode 0xD9 handler:
# - The handler reads one operand byte and stores 1 in a global byte when the operand is zero,
#   else 0. The mixer treats a nonzero byte as the raise of the sound-effect voice limit to 20.
# - The reading returns that byte as `raised`. It does not read the default cap.


def build_se_concurrency_code(pin):
    se = pin.get("se_concurrency")
    if not se:
        raise ReadbackError("this reference pin has no sound concurrency layout")
    code = SE_CONCURRENCY_TEMPLATE
    for key, value in {"@SIGADDRS@": ", ".join(str(a) for a, _ in se["signature"]), "@FLAG@": se["flag"]}.items():
        code = code.replace(key, str(value))
    return guard(code)


def se_concurrency_of(reply, pin):
    """The sound-effect concurrency flag from one SE_CONCURRENCY_TEMPLATE reply.

    Returns {"flag", "raised", "raised_limit"}. Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or "flag" not in reply:
        raise ReadbackError(f"unexpected sound concurrency reply: {reply!r}"[:200])
    _check_words(pin["se_concurrency"]["signature"], reply["sig"], "sound concurrency")
    flag = int(reply["flag"]) & 0xFF
    return {"flag": flag, "raised": flag != 0, "raised_limit": pin["se_concurrency"]["raised_limit"]}


def read_se_concurrency(ctl, pin):
    return se_concurrency_of(ctl.lua(build_se_concurrency_code(pin)), pin)


def read_stamp_commit(reference_root):
    stamp = Path(reference_root) / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
    return json.loads(stamp.read_text())["commit"]


def readback(ctl, pin, options, models=True):
    code = build_code(pin, options)
    res = ctl.lua(code)
    if isinstance(res, str):
        res = json.loads(res)
    check_signature(pin, res["sig"])
    out = {"options": {f"{int(k):#x}": v for k, v in res["options"].items()}}
    if models:
        out["models"] = {"counter": res["counter"], "limit": res["limit"]}
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--option", action="append", default=[], help="option number, for example 0x3c")
    ap.add_argument("--models", action="store_true", help="also print the model-pass counter and limit")
    ap.add_argument("--sun", action="store_true", help="print the sun screen anchor instead of options")
    ap.add_argument("--sun-box", action="store_true", help="print sun anchor and occlusion box readings")
    ap.add_argument("--wind", action="store_true", help="print the scene wind pair and the event save slot")
    ap.add_argument("--actor-flags", action="store_true", help="print the flag word of loaded actor slots")
    ap.add_argument("--se-concurrency", action="store_true", help="print the event sound-effect concurrency flag")
    ap.add_argument("--index", action="append", default=[], help="actor slot index for --actor-flags, for example 0x1a")
    ap.add_argument("--samples", type=int, default=1, help="--sun-box readings to take")
    ap.add_argument("--interval", type=float, default=0.5, help="seconds between --sun-box readings")
    ap.add_argument("--centre-tol", type=float, default=4.0, help="box centre tolerance to the sun, px")
    ap.add_argument("--reference-root", default=str(REPO / "reference/xi-on-anything"))
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    args = ap.parse_args(argv)
    try:
        commit = read_stamp_commit(args.reference_root)
        pin = lookup_pin(commit, args.game_build)
        if args.wind:
            result = read_wind(Control(args.port), pin)
        elif args.se_concurrency:
            result = read_se_concurrency(Control(args.port), pin)
        elif args.actor_flags:
            indexes = [int(x, 0) for x in args.index] or None
            result = {"actors": read_actor_flags(Control(args.port), pin, indexes)}
        elif args.sun_box:
            result = {"samples": read_sun_box(Control(args.port), pin, args.samples, args.interval, args.centre_tol)}
        elif args.sun:
            result = read_sun_screen(Control(args.port), pin)
        else:
            options = [int(x, 0) for x in args.option]
            result = readback(Control(args.port), pin, options, models=args.models)
    except (ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_readback: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
