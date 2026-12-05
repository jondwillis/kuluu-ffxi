#!/usr/bin/env python3
"""Count the live elements of each particle generator in an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only
xi.memory.read_uint32, read_uint8, read_float and read_bytes. Guest addresses and
offsets live in PINS below, keyed by the pinned reference commit and the game build.
A different pin, or code bytes that differ from the recorded signatures, fails closed.

The reply has the same shape as the Kuluu agent socket `particle_census` command:
one row per (directory, generator id) with instance and live element counts.

Usage:
  python3 scripts/reference_particle_census.py --port PORT --id wata
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402
from reference_readback import ReadbackError, guard, read_stamp_commit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# Resource tree layout: docs/particle-mesh-lookup-order-observations-20261129.json (live walks).
# Generator and element fields: static reading of the November recompilation (kuluu-next-dwfc.12).
# The element allocator links each new element at the head of its generator's list
# (VA 0x10048100), and the element destructor (VA 0x10044970) unlinks it (VA 0x10048140).
# So the list holds exactly the elements that still exist. Generator start (VA 0x100531D0)
# sets the running bit. The element update (VA 0x1004A980) integrates the position vector.
# The signatures cover the code that uses the element list and position offsets, so a build
# with a different layout fails closed before any count is reported.
# The signature words match the pin's unpacked FFXiMain.dll (sha256 9ffe724c...5143869), which
# also holds reference_readback.py's live-observed signature. Unverified: no generator or
# element field here has been read from a running reference yet.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "resource_root": 0x1047E2D8,  # pointer to the resource manager
        "table_lo": 0x8,  # handle table slots, relative to the manager
        "table_hi": 0x40004,
        "node_handle": 0x14,
        "node_name": 0x20,
        "node_kind": 0x24,  # low 7 bits
        "node_parent": 0x28,  # parent handle; a top directory points to itself
        "generator_kind": 5,
        "generator_flags": 0x1A,  # byte; bit 2 marks a cloned instance
        "generator_state": 0xD8,  # bit 0x800 is set while the generator runs
        "element_head": 0xB0,  # first element of the generator's live element list
        "element_next": 0x150,
        "element_position": 0x54,  # three floats that the element update integrates
        # Observed live 2026-12-05 (survey-67d9-p4, La Theine wta4): +0x110 counts down from the
        # life in +0x114 (400 frames) and successive elements differ by 50. Not read from code.
        "element_remaining": 0x110,
        "element_life": 0x114,
        "max_elements": 4096,
        # Code bytes that must match before any read: address, two little-endian words.
        "signatures": (
            (0x10048100, 0x00B0918B, 0x448B0000),  # element list insert: head at +0xB0
            (0x10048140, 0x0424448B, 0x014C908B),  # element list unlink: links at +0x14C/+0x150
            (0x1004B5AD, 0x3C2444D9, 0xD95443D8),  # element update: position += step at +0x54
        ),
    },
}

TEMPLATE = """
local m = xi.memory
local out = { sig = {}, rows = {}, generators = 0 }
for i, a in ipairs({ @SIG_ADDRS@ }) do
  out.sig[i] = { m.read_uint32(a), m.read_uint32(a + 4) }
end
local root = m.read_uint32(@ROOT@)
out.root = root
if root == 0 then
  return out
end
local filter = @FILTER@
local function name4(node)
  local b = m.read_bytes(node + @NAME@, 4)
  if b == nil then
    return ""
  end
  return (string.gsub(b, "[^%w]", "_"))
end
local function bit_set(value, mask)
  return math.floor(value / mask) % 2 == 1
end
local rows, order = {}, {}
for slot = root + @TABLE_LO@, root + @TABLE_HI@, 4 do
  local node = m.read_uint32(slot)
  if node ~= 0 and m.read_uint32(node + @HANDLE@) == slot
      and m.read_uint32(node + @KIND@) % 128 == @GEN_KIND@ then
    out.generators = out.generators + 1
    local id = name4(node)
    local parent = m.read_uint32(m.read_uint32(node + @PARENT@))
    local dir = ""
    if parent ~= 0 and parent ~= node then
      dir = name4(parent)
    end
    if filter == nil or filter == id or filter == dir then
      local key = dir .. "/" .. id
      local row = rows[key]
      if row == nil then
        row = { id = id, directory = dir, nodes = 0, clones = 0, instances = 0,
                running = 0, live_particles = 0 }
        rows[key] = row
        order[#order + 1] = key
      end
      row.nodes = row.nodes + 1
      if bit_set(m.read_uint8(node + @FLAGS@), 4) then
        row.clones = row.clones + 1
      end
      local count = 0
      local elem = m.read_uint32(node + @HEAD@)
      while elem ~= 0 and count < @MAX_ELEMS@ do
        if row.first_particle_local == nil then
          row.first_particle_local = { m.read_float(elem + @POS@), m.read_float(elem + @POS@ + 4),
                                       m.read_float(elem + @POS@ + 8) }
        end
        if @WANT_ELEMENTS@ then
          row.elements = row.elements or {}
          row.elements[#row.elements + 1] = {
            m.read_float(elem + @POS@), m.read_float(elem + @POS@ + 4), m.read_float(elem + @POS@ + 8),
            m.read_float(elem + @REMAINING@), m.read_float(elem + @LIFE@) }
        end
        count = count + 1
        elem = m.read_uint32(elem + @NEXT@)
      end
      local running = bit_set(m.read_uint32(node + @STATE@), 2048)
      if running then
        row.running = row.running + 1
      end
      if running or count > 0 then
        row.instances = row.instances + 1
      end
      row.live_particles = row.live_particles + count
    end
  end
end
for i, key in ipairs(order) do
  out.rows[i] = rows[key]
end
return out
"""


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def chunk_filter(text):
    """Return the Lua literal for a four-character generator or directory id."""
    if text is None:
        return "nil"
    if len(text) != 4 or not text.isascii() or not all(c.isalnum() or c == "_" for c in text):
        raise ReadbackError(f"id must be four letters, digits or '_': {text!r}")
    return f'"{text}"'


def build_code(pin, filter_id=None, want_elements=False):
    subs = {
        "@SIG_ADDRS@": ", ".join(str(addr) for addr, _, _ in pin["signatures"]),
        "@ROOT@": str(pin["resource_root"]),
        "@FILTER@": chunk_filter(filter_id),
        "@NAME@": str(pin["node_name"]),
        "@TABLE_LO@": str(pin["table_lo"]),
        "@TABLE_HI@": str(pin["table_hi"]),
        "@HANDLE@": str(pin["node_handle"]),
        "@KIND@": str(pin["node_kind"]),
        "@GEN_KIND@": str(pin["generator_kind"]),
        "@PARENT@": str(pin["node_parent"]),
        "@FLAGS@": str(pin["generator_flags"]),
        "@HEAD@": str(pin["element_head"]),
        "@NEXT@": str(pin["element_next"]),
        "@POS@": str(pin["element_position"]),
        "@MAX_ELEMS@": str(pin["max_elements"]),
        "@STATE@": str(pin["generator_state"]),
        "@WANT_ELEMENTS@": "true" if want_elements else "false",
        "@REMAINING@": str(pin["element_remaining"]),
        "@LIFE@": str(pin["element_life"]),
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, value)
    return guard(code)


def check_signatures(pin, sig):
    # An empty Lua table can arrive as a JSON object.
    got = list(sig.values()) if isinstance(sig, dict) else list(sig)
    if len(got) != len(pin["signatures"]):
        raise ReadbackError(f"expected {len(pin['signatures'])} code signatures, got {len(got)}")
    for (addr, w0, w1), words in zip(pin["signatures"], got):
        have = [int(x) & 0xFFFFFFFF for x in words]
        if have != [w0, w1]:
            raise ReadbackError(
                f"code signature mismatch at {addr:#x}: got {have[0]:#x} {have[1]:#x}; "
                "this is not the recorded build"
            )


def census(ctl, pin, filter_id=None, want_elements=False):
    res = ctl.lua(build_code(pin, filter_id, want_elements))
    if isinstance(res, str):
        res = json.loads(res)
    check_signatures(pin, res["sig"])
    if not res.get("root"):
        raise ReadbackError("the resource manager is not allocated; is the game past the title?")
    rows = res.get("rows") or []
    if isinstance(rows, dict):
        rows = [rows[k] for k in sorted(rows, key=int)]
    generators = []
    for row in rows:
        out = {
            "id": row["id"],
            "directory": row["directory"] or None,
            "nodes": row["nodes"],
            "clones": row["clones"],
            "instances": row["instances"],
            "running": row["running"],
            "live_particles": row["live_particles"],
            "first_particle_local": row.get("first_particle_local"),
        }
        if want_elements:
            raw = row.get("elements") or []
            if isinstance(raw, dict):
                raw = [raw[k] for k in sorted(raw, key=int)]
            out["elements"] = [
                {
                    "index": i,
                    "world": [e[0], e[1], e[2]] if isinstance(e, list) else [e["1"], e["2"], e["3"]],
                    "remaining_frames": e[3] if isinstance(e, list) else e["4"],
                    "age_frames": (e[4] - e[3]) if isinstance(e, list) else e["5"] - e["4"],
                }
                for i, e in enumerate(raw)
            ]
        generators.append(out)
    return {"type": "particle_census", "generator_nodes": res["generators"], "generators": generators}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--id", help="keep generators whose id or directory is this, for example wata")
    ap.add_argument("--elements", action="store_true", help="list every live element, newest first, with its age")
    ap.add_argument("--reference-root", default=str(REPO / "reference/xi-on-anything"))
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    args = ap.parse_args(argv)
    try:
        commit = read_stamp_commit(args.reference_root)
        pin = lookup_pin(commit, args.game_build)
        result = census(Control(args.port), pin, args.id, args.elements)
    except (ReadbackError, OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"reference_particle_census: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
