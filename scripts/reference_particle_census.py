#!/usr/bin/env python3
"""Count the live elements of each particle generator in an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only
xi.memory.read_uint32, read_uint8, read_float and read_bytes, plus xi.game entity reads.
Guest addresses and offsets live in PINS below, keyed by the pinned reference commit and
the game build. A different pin, or code bytes that differ from the recorded signatures,
fails closed.

The reply has the same shape as the Kuluu agent socket `particle_census` command:
one row per (directory, generator id) with instance and live element counts.
A cloned generator is counted in the row of the generator it was copied from.

`--elements` adds one entry per generator instance with its linked caster and target
actors, and tags each element with its instance. `--scroll` adds each element's texture
scroll offset `uv` and the camera view matrix `view`, and implies `--elements`. `--volume` adds the volume words of
sound generator elements and also implies `--elements`. `--routines` lists the running effect
routines (schedulers) and reads the effect-filter config option 0x92.

Usage:
  python3 scripts/reference_particle_census.py --port PORT --id wata
  python3 scripts/reference_particle_census.py --port PORT --id pkue --elements --routines
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402
import reference_readback  # noqa: E402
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
# also holds reference_readback.py's live-observed signature. The element countdown fields
# were observed live; the clone, link and routine fields come from static reading only.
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
        # Static reading (kuluu-next-w7r7.9): the element draw builds its scale matrix from the
        # three floats at +0xEC (VA 0x10044DCB), and the parent-colour initializer copies the
        # D3DCOLOR at +0xF8 (VA 0x1004FE68). Checked live on 2026-12-12: the Ice Elemental
        # ele_/ele0 element read scale [1.2, 1.2, 1.4] and colour 0x80808080, its DAT values.
        "element_scale": 0xEC,
        "element_color": 0xF8,
        # Two floats. Observed live 2026-12-23 (kuluu-next-fk50.102): on the zone 106 falls the
        # v value divided by the element age matched the DAT scroll step. Not read from code.
        "element_uv": 0x120,
        # Static reading (kuluu-next-229m9). Sound elements only: the 16-bit base volume (0..127),
        # the 16-bit volume after distance, and the voice handle (0 while the voice is stopped).
        "sound_base_volume": 0x1BE,
        "sound_placed_volume": 0x1BC,
        "sound_voice": 0x1E0,
        # Static reading (kuluu-next-dwfc.5.7). An element's frame is its own birth frame when it
        # holds one, else the frame of the generator that owns it. The view position is the local
        # position, times the position scale, through the frame and then the view matrix.
        "element_view_position": 0x188,
        "element_draw_matrix": 0xA0,
        "element_birth_frame": 0x108,
        "element_frame_owner": 0x100,
        "element_generator": 0xFC,
        "birth_scale": 0x40,  # position scale, relative to the birth frame
        "generator_frame": 0xA4,
        "generator_scale": 0x78,
        "camera": 0x1047D158,  # pointer to the camera matrices
        "camera_view": 0xB50,
        "max_elements": 4096,
        # Generator clone (VA 0x100536C0) copies its source, names the copy 'clon', stores the
        # source's handle as the copy's parent, and registers the copy in the handle table.
        # So a clone row would otherwise show id "clon" under the source generator's id.
        "clone_depth": 4,  # clones of clones followed before giving up
        # Each generator holds a link pair: caster (first) and target (second) actor objects.
        # The clone and the routine's direct start both set it. The pointer is read as stored,
        # without the handle check the game's getter makes, so a stale value can appear.
        "generator_links": 0x30,
        "link_first": 0xC,
        "link_second": 0x10,
        "actor_record": 0x70,  # actor object -> entity record; the record's ActorPointer points back
        "record_server_id": 0x78,
        # Byte. The routine skips a generator start for some attach types when bit 1 is set
        # on the caster or the target actor (VA 0x10057840).
        "actor_effect_block": 0xB2,
        # Effect routines (scheduler instances) are tasks in the task manager's list.
        "task_manager": 0x1047E2F0,  # pointer to the task manager
        "task_head": 0xD50,
        "task_next": 0xC,
        "max_tasks": 20000,
        "routine_vtable": 0x1032C860,
        "routine_resource": 0x80,  # handle of the routine's resource node
        "routine_command": 0x88,  # current command; byte 0 is the opcode, bits 8..12 the length in dwords
        "routine_start": 0x8C,  # first command
        "routine_context": 0x90,  # nonzero: opcode 2 checks config option 0x92 before it clones
        "routine_elapsed": 0x94,  # f32
        "routine_wait": 0x98,  # f32, time left before the next command
        "routine_links": 0x34,  # link pair, same layout as the generator's
        "command_arg": 0x8,  # four-character id of the generator or routine that the command names
        # Code bytes that must match before any read: address, two little-endian words.
        "signatures": (
            (0x10048100, 0x00B0918B, 0x448B0000),  # element list insert: head at +0xB0
            (0x10048140, 0x0424448B, 0x014C908B),  # element list unlink: links at +0x14C/+0x150
            (0x1004B5AD, 0x3C2444D9, 0xD95443D8),  # element update: position += step at +0x54
            (0x1005378C, 0x632046C7, 0x816E6F6C),  # clone: name = 'clon'
            (0x100537A5, 0x8914458B, 0x81662846),  # clone: parent = source handle
            (0x10053711, 0xB8307E8D, 0x3F800000),  # clone: link pair at +0x30
            (0x1003B7F8, 0x740C7E89, 0x70478B25),  # link: first object at +0xC, actor +0x70
            (0x1003B876, 0x7E89FF85, 0x8B257410),  # link: second object at +0x10
            (0x10056D3F, 0x8978518B, 0x07EB1856),  # entity record server id at +0x78
            (0x10057840, 0x00B280F6, 0x0F020000),  # actor effect block bit at +0xB2
            (0x1004D6B2, 0x01BE8389, 0xC1E90000),  # sound element base volume at +0x1BE
            (0x100366F6, 0x01BC8689, 0x0D8A0000),  # sound element placed volume at +0x1BC
            (0x10036634, 0x01E08E8B, 0x44890000),  # sound element voice handle at +0x1E0
            (0x10074A10, 0xE2F00D8B, 0x05E91047),  # task manager pointer
            (0x10074B64, 0x0D508F8B, 0x07C70000),  # task list head at +0xD50
            (0x10074B74, 0xE80C718B, 0xFFFFFF34),  # task next at +0xC
            (0x100572A7, 0xC86006C7, 0x07C71032),  # routine vtable
            (0x10057279, 0x8B347E8D, 0x42BDE8CF),  # routine link pair at +0x34
            (0x1005743E, 0x00808689, 0x9E890000),  # routine resource handle at +0x80
            (0x10057453, 0x00889689, 0x5B5E0000),  # routine current command at +0x88
            (0x10056D24, 0x008C8689, 0x86890000),  # routine first command at +0x8C
            (0x10057CC8, 0x00908189, 0xFF660000),  # routine context at +0x90
            (0x100575B5, 0x009886D9, 0xE1D80000),  # routine wait at +0x98
            (0x100575C3, 0x009486D8, 0x9ED90000),  # routine elapsed at +0x94
            (0x100576CE, 0x8B08508B, 0x0000808E),  # command id at +0x8
            (0x10059AC0, 0x00009268, 0xE8E88B00),  # opcode 2 clone gate reads option 0x92
            (0x10044DCB, 0x00EC8E8B, 0x968B0000),  # element draw: scale x at +0xEC
            (0x1004FE68, 0x00F8918B, 0x93890000),  # parent colour copy: colour at +0xF8
            (0x10044FAD, 0xD158158B, 0x018B1047),  # camera object pointer
            (0x100450AF, 0x0B50B98D, 0x8B500000),  # camera view matrix at +0xB50
            (0x100450BE, 0x01888E8D, 0x51570000),  # element view position at +0x188
            (0x100473F0, 0x0108818B, 0xC0850000),  # birth frame pointer at +0x108
            (0x100473FA, 0x0100918B, 0xD2850000),  # frame owner at +0x100
            (0x10047408, 0x00FC818B, 0xC0850000),  # generator link at +0xFC
            (0x10047419, 0x00A4B08B, 0xF6850000),  # generator frame pointer at +0xA4
            (0x1004745A, 0xC340C083, 0x0100818B),  # birth position scale at frame +0x40
            (0x10047478, 0xC378C083, 0x78B8C033),  # generator position scale at +0x78
            (0x10045F12, 0x00A0838D, 0x738D0000),  # element draw matrix at +0xA0
        ),
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]
reference_readback.alias_drawlog_pins(PINS)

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
-- Floats at a guest address as a list, or nil for a null pointer.
local function floats(a, n)
  if a < 65536 then
    return nil
  end
  local r = {}
  for i = 0, n - 1 do
    r[i + 1] = m.read_float(a + i * 4)
  end
  return r
end
local filter = @FILTER@
local want_elements = @WANT_ELEMENTS@
local want_scroll = @WANT_SCROLL@
local want_volume = @WANT_VOLUME@
-- Linked actor and command pointers can be stale; a failed read counts as 0.
local function rd(a)
  if a == nil or a < 65536 then
    return 0
  end
  local ok, v = pcall(m.read_uint32, a)
  if ok and v ~= nil then
    return v
  end
  return 0
end
local function rd8(a)
  if a == nil or a < 65536 then
    return 0
  end
  local ok, v = pcall(m.read_uint8, a)
  if ok and v ~= nil then
    return v
  end
  return 0
end
local function name_at(a)
  if a < 65536 then
    return ""
  end
  local ok, b = pcall(m.read_bytes, a, 4)
  if not ok or b == nil then
    return ""
  end
  return (string.gsub(b, "[^%w]", "_"))
end
local function name4(node)
  return name_at(node + @NAME@)
end
local function bit_set(value, mask)
  return math.floor(value / mask) % 2 == 1
end
local function is_generator(node)
  return node ~= 0 and rd(node + @HANDLE@) ~= 0 and rd(node + @KIND@) % 128 == @GEN_KIND@
end
local function directory_of(node)
  local parent = rd(rd(node + @PARENT@))
  if parent ~= 0 and parent ~= node then
    return name4(parent)
  end
  return ""
end
local g = xi.game
local actors = nil
local function who(actor)
  if actor == 0 then
    return nil
  end
  if actors == nil then
    actors = {}
    pcall(function()
      local n = g.entity_count() or 0
      for i = 0, n - 1 do
        local p = g.entity(i, "ActorPointer")
        if p ~= nil and p ~= 0 then
          actors[p] = i
        end
      end
    end)
  end
  local r = { id = rd(rd(actor + @ACTOR_RECORD@) + @RECORD_SID@),
              blocked = bit_set(rd8(actor + @ACTOR_BLOCK@), 2), resolved = false }
  local i = actors[actor]
  if i ~= nil then
    pcall(function()
      r.index = i
      r.id = g.entity(i, "ServerId")
      r.name = g.entity(i, "Name")
      r.position = { g.entity(i, "Movement.LocalPosition.X"), g.entity(i, "Movement.LocalPosition.Y"),
                     g.entity(i, "Movement.LocalPosition.Z") }
      r.resolved = true
    end)
  end
  return r
end
if want_elements then
  out.view = floats(rd(@CAMERA@) + @CAMERA_VIEW@, 16)
end
local rows, order = {}, {}
for slot = root + @TABLE_LO@, root + @TABLE_HI@, 4 do
  local node = m.read_uint32(slot)
  if node ~= 0 and m.read_uint32(node + @HANDLE@) == slot
      and m.read_uint32(node + @KIND@) % 128 == @GEN_KIND@ then
    out.generators = out.generators + 1
    local clone = bit_set(m.read_uint8(node + @FLAGS@), 4)
    local source = node
    local via = ""
    if clone then
      local depth = 0
      local up = rd(rd(source + @PARENT@))
      while depth < @CLONE_DEPTH@ and up ~= source and is_generator(up) do
        if via == "" then
          via = name4(up)
        end
        source = up
        if not bit_set(rd8(source + @FLAGS@), 4) then
          break
        end
        up = rd(rd(source + @PARENT@))
        depth = depth + 1
      end
    end
    local id = name4(source)
    local dir = directory_of(source)
    if filter == nil or filter == id or filter == dir or filter == via then
      local key = dir .. "/" .. id
      local row = rows[key]
      if row == nil then
        row = { id = id, directory = dir, nodes = 0, clones = 0, instances = 0,
                running = 0, live_particles = 0 }
        rows[key] = row
        order[#order + 1] = key
      end
      row.nodes = row.nodes + 1
      if clone then
        row.clones = row.clones + 1
      end
      local instance = row.nodes
      local count = 0
      local elem = m.read_uint32(node + @HEAD@)
      while elem ~= 0 and count < @MAX_ELEMS@ do
        if row.first_particle_local == nil then
          row.first_particle_local = { m.read_float(elem + @POS@), m.read_float(elem + @POS@ + 4),
                                       m.read_float(elem + @POS@ + 8) }
        end
        if want_elements then
          row.elements = row.elements or {}
          row.elements[#row.elements + 1] = {
            m.read_float(elem + @POS@), m.read_float(elem + @POS@ + 4), m.read_float(elem + @POS@ + 8),
            m.read_float(elem + @REMAINING@), m.read_float(elem + @LIFE@), instance,
            m.read_float(elem + @SCALE@), m.read_float(elem + @SCALE@ + 4),
            m.read_float(elem + @SCALE@ + 8), m.read_uint32(elem + @COLOR@) }
          if want_scroll then
            local e = row.elements[#row.elements]
            e[11], e[12] = m.read_float(elem + @UV@), m.read_float(elem + @UV@ + 4)
          end
          if want_volume then
            row.volume = row.volume or {}
            row.volume[#row.elements] = {
              base = m.read_uint32(elem + @S_BASE@) % 65536,
              placed = m.read_uint32(elem + @S_PLACED@) % 65536,
              playing = m.read_uint32(elem + @S_VOICE@) ~= 0 }
          end
          local frame = rd(elem + @E_BIRTH@)
          local scale = frame + @BIRTH_SCALE@
          if frame == 0 then
            local owner = rd(elem + @E_OWNER@)
            if owner == 0 then
              owner = rd(elem + @E_GEN@)
            end
            local gen = rd(owner)
            frame = rd(gen + @G_FRAME@)
            scale = gen + @G_SCALE@
          end
          row.placement = row.placement or {}
          row.placement[#row.elements] = {
            view = floats(elem + @E_VIEW@, 3), draw = floats(elem + @E_DRAW@, 16),
            birth = rd(elem + @E_BIRTH@) ~= 0, frame = floats(frame, 16),
            scale = frame ~= 0 and floats(scale, 3) or nil }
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
      if want_elements then
        row.instance_list = row.instance_list or {}
        row.instance_list[#row.instance_list + 1] = {
          instance = instance, clone = clone, running = running, live = count,
          caster = who(rd(node + @GEN_LINKS@ + @LINK_FIRST@)),
          target = who(rd(node + @GEN_LINKS@ + @LINK_SECOND@)) }
      end
    end
  end
end
for i, key in ipairs(order) do
  out.rows[i] = rows[key]
end
if @WANT_ROUTINES@ then
  out.routines = {}
  local mgr = rd(@TASKS@)
  out.task_manager = mgr ~= 0
  local task = rd(mgr + @TASK_HEAD@)
  local seen = 0
  while task ~= 0 and seen < @MAX_TASKS@ do
    if rd(task) == @ROUTINE_VTABLE@ then
      local res = rd(rd(task + @R_RES@))
      local id = name4(res)
      local dir = directory_of(res)
      if filter == nil or filter == id or filter == dir then
        local cmd = rd(task + @R_CMD@)
        local first = rd(task + @R_START@)
        local word = rd(cmd)
        local r = { id = id, directory = dir, opcode = word % 256,
                    length = math.floor(word / 256) % 32,
                    context = rd(task + @R_CTX@) ~= 0,
                    elapsed = m.read_float(task + @R_ELAPSED@),
                    wait = m.read_float(task + @R_WAIT@),
                    caster = who(rd(task + @R_LINKS@ + @LINK_FIRST@)),
                    target = who(rd(task + @R_LINKS@ + @LINK_SECOND@)) }
        if cmd == 0 then
          r.opcode = nil
        elseif first ~= 0 and cmd >= first then
          r.step = (cmd - first) / 4
        end
        if cmd ~= 0 and r.length >= 3 then
          r.arg = name_at(cmd + @ARG@)
        end
        out.routines[#out.routines + 1] = r
      end
    end
    seen = seen + 1
    task = rd(task + @TASK_NEXT@)
  end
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


def build_code(pin, filter_id=None, want_elements=False, want_routines=False, want_scroll=False,
               want_volume=False):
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
        "@WANT_SCROLL@": "true" if want_scroll else "false",
        "@WANT_VOLUME@": "true" if want_volume else "false",
        "@S_BASE@": str(pin["sound_base_volume"]),
        "@S_PLACED@": str(pin["sound_placed_volume"]),
        "@S_VOICE@": str(pin["sound_voice"]),
        "@UV@": str(pin["element_uv"]),
        "@REMAINING@": str(pin["element_remaining"]),
        "@LIFE@": str(pin["element_life"]),
        "@SCALE@": str(pin["element_scale"]),
        "@COLOR@": str(pin["element_color"]),
        "@E_VIEW@": str(pin["element_view_position"]),
        "@E_DRAW@": str(pin["element_draw_matrix"]),
        "@E_BIRTH@": str(pin["element_birth_frame"]),
        "@E_OWNER@": str(pin["element_frame_owner"]),
        "@E_GEN@": str(pin["element_generator"]),
        "@BIRTH_SCALE@": str(pin["birth_scale"]),
        "@G_FRAME@": str(pin["generator_frame"]),
        "@G_SCALE@": str(pin["generator_scale"]),
        "@CAMERA@": str(pin["camera"]),
        "@CAMERA_VIEW@": str(pin["camera_view"]),
        "@CLONE_DEPTH@": str(pin["clone_depth"]),
        "@GEN_LINKS@": str(pin["generator_links"]),
        "@LINK_FIRST@": str(pin["link_first"]),
        "@LINK_SECOND@": str(pin["link_second"]),
        "@ACTOR_RECORD@": str(pin["actor_record"]),
        "@RECORD_SID@": str(pin["record_server_id"]),
        "@ACTOR_BLOCK@": str(pin["actor_effect_block"]),
        "@WANT_ROUTINES@": "true" if want_routines else "false",
        "@TASKS@": str(pin["task_manager"]),
        "@TASK_HEAD@": str(pin["task_head"]),
        "@TASK_NEXT@": str(pin["task_next"]),
        "@MAX_TASKS@": str(pin["max_tasks"]),
        "@ROUTINE_VTABLE@": str(pin["routine_vtable"]),
        "@R_RES@": str(pin["routine_resource"]),
        "@R_CMD@": str(pin["routine_command"]),
        "@R_START@": str(pin["routine_start"]),
        "@R_CTX@": str(pin["routine_context"]),
        "@R_ELAPSED@": str(pin["routine_elapsed"]),
        "@R_WAIT@": str(pin["routine_wait"]),
        "@R_LINKS@": str(pin["routine_links"]),
        "@ARG@": str(pin["command_arg"]),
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


def _seq(value):
    """Return a Lua sequence as a list; an empty or sparse table can arrive as an object."""
    if value is None:
        return []
    if isinstance(value, dict):
        return [value[k] for k in sorted(value, key=int)]
    return list(value)


def _actor(raw):
    if not raw:
        return None
    out = {"server_id": raw.get("id"), "resolved": bool(raw.get("resolved")),
           "effect_block": bool(raw.get("blocked"))}
    if raw.get("resolved"):
        out["name"] = raw.get("name")
        out["entity_index"] = raw.get("index")
        out["local_position"] = _seq(raw.get("position"))
    return out


# Config option 0x92 row bits: bit n hides the effect when the caster has class
# CASTER and the target has class TARGET (table at VA 0x10331184, filter VA 0x100ADEE0).
# Caster classes: self, entity record +0x120 bit 13 set, party member, other.
EFFECT_FILTER_CLASSES = ("self", "flag13", "party", "other")
EFFECT_FILTER_OPTION = 0x92


def decode_effect_filter(value):
    """Name the caster/target pairs that config option 0x92 hides."""
    value = int(value) & 0xFFFFFFFF
    hidden = []
    for bit in range(1, 17):
        if value >> bit & 1:
            caster = EFFECT_FILTER_CLASSES[(bit - 1) // 4]
            target = EFFECT_FILTER_CLASSES[(bit - 1) % 4]
            hidden.append(f"{caster}->{target}")
    return {
        "value": f"{value:#x}",
        # Bit 0: the filter applies only while the local player's state is 1 or 3.
        "only_in_state_1_or_3": bool(value & 1),
        "hidden": hidden,
        "other_bits": f"{value & ~0x1FFFF & 0xFFFFFFFF:#x}",
    }


def _row_transform(v, matrix, w):
    """Multiply the row vector (v, w) by a row-major 4x4 matrix and keep three floats."""
    return [sum(v[k] * matrix[4 * k + c] for k in range(3)) + w * matrix[12 + c] for c in range(3)]


def _rigid_inverse(matrix):
    """Invert a row-major view matrix: a rotation and a translation."""
    out = [matrix[4 * c + r] if r < 3 and c < 3 else 0.0 for r in range(4) for c in range(4)]
    out[15] = 1.0
    back = _row_transform(matrix[12:15], out, 0.0)
    out[12:15] = [-x for x in back]
    return out


def element_placement(raw, view):
    """Return where the element is drawn, in game axes.

    `drawn_world` and `world_axes` come from the element's view position and draw matrix,
    taken back through the camera view. They are one update old while the camera moves.
    `frame_axes` are the rows of the frame that places the element's local position.
    """
    raw = raw or {}
    out = {"birth_frame": bool(raw.get("birth")), "drawn_world": None, "world_axes": None,
           "frame_axes": None, "frame_origin": None, "position_scale": None}
    if view and raw.get("view") and raw.get("draw"):
        inverse = _rigid_inverse(view)
        draw = _seq(raw["draw"])
        position = _seq(raw["view"])
        # A non-finite float arrives as null, so that element reports no placement.
        if None not in draw[:11] and None not in position[:3]:
            out["drawn_world"] = _row_transform(position, inverse, 1.0)
            out["world_axes"] = [_row_transform(draw[4 * i:4 * i + 3], inverse, 0.0) for i in range(3)]
    if raw.get("frame"):
        frame = _seq(raw["frame"])
        out["frame_axes"] = [frame[4 * i:4 * i + 3] for i in range(3)]
        out["frame_origin"] = frame[12:15]
        out["position_scale"] = _seq(raw.get("scale"))
    return out


def census_of(res, pin, want_elements=False, want_routines=False, want_scroll=False, want_volume=False):
    if isinstance(res, str):
        res = json.loads(res)
    check_signatures(pin, res["sig"])
    if not res.get("root"):
        raise ReadbackError("the resource manager is not allocated; is the game past the title?")
    rows = res.get("rows")
    if not isinstance(rows, (list, dict)):
        raise ReadbackError("particle census has no generator rows table")
    generators = []
    for row in _seq(rows):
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
            elements = []
            view = _seq(res.get("view"))
            placement = _seq(row.get("placement"))
            volume = _seq(row.get("volume"))
            for i, e in enumerate(_seq(row.get("elements"))):
                e = _seq(e)
                elements.append({
                    "index": i,
                    "instance": int(e[5]) if len(e) > 5 else None,
                    # The element's integrated vector, local to its frame; `drawn_world` is
                    # the world point.
                    "world": [e[0], e[1], e[2]],
                    "remaining_frames": e[3],
                    "age_frames": e[4] - e[3],
                    "scale": [e[6], e[7], e[8]] if len(e) > 9 else None,
                    "color_argb": f"{int(e[9]):08x}" if len(e) > 9 else None,
                    **element_placement(placement[i] if i < len(placement) else None, view),
                })
                if want_scroll:
                    elements[-1]["uv"] = [e[10], e[11]] if len(e) > 11 else None
                if want_volume:
                    elements[-1]["volume"] = volume[i] if i < len(volume) else None
            out["elements"] = elements
            out["instance_list"] = [
                {
                    "instance": inst["instance"],
                    "clone": bool(inst.get("clone")),
                    "running": bool(inst.get("running")),
                    "live": inst.get("live", 0),
                    "caster": _actor(inst.get("caster")),
                    "target": _actor(inst.get("target")),
                }
                for inst in _seq(row.get("instance_list"))
            ]
        generators.append(out)
    result = {"type": "particle_census", "generator_nodes": res["generators"], "generators": generators}
    if want_scroll:
        result["view"] = _seq(res.get("view"))
    if want_routines:
        if not res.get("task_manager"):
            raise ReadbackError("the task manager is not allocated; is the game past the title?")
        result["routines"] = [
            {
                "id": r.get("id"),
                "directory": r.get("directory") or None,
                "opcode": r.get("opcode"),
                "length": r.get("length"),
                "step": r.get("step"),
                "arg": r.get("arg"),
                "context": bool(r.get("context")),
                "elapsed": r.get("elapsed"),
                "wait": r.get("wait"),
                "caster": _actor(r.get("caster")),
                "target": _actor(r.get("target")),
            }
            for r in _seq(res.get("routines"))
        ]
    return result


def census(ctl, pin, filter_id=None, want_elements=False, want_routines=False, config_pin=None,
           want_scroll=False, want_volume=False):
    want_elements = want_elements or want_scroll or want_volume
    res = ctl.lua(build_code(pin, filter_id, want_elements, want_routines, want_scroll, want_volume))
    result = census_of(res, pin, want_elements, want_routines, want_scroll, want_volume)
    if want_routines and config_pin is not None:
        value = reference_readback.readback(ctl, config_pin, [EFFECT_FILTER_OPTION], models=False)
        result["effect_filter"] = decode_effect_filter(value["options"][f"{EFFECT_FILTER_OPTION:#x}"])
    return result


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--id", help="keep generators and routines whose id or directory is this, for example wata")
    ap.add_argument("--elements", action="store_true",
                    help="list every live element, newest first, with its age, and every instance's actors")
    ap.add_argument("--scroll", action="store_true",
                    help="add each element's scroll offset and the camera view matrix; implies --elements")
    ap.add_argument("--volume", action="store_true",
                    help="add base and placed volume (0..127) and voice state; meaningful for sound "
                         "generators only; implies --elements")
    ap.add_argument("--routines", action="store_true",
                    help="list running effect routines and decode config option 0x92")
    ap.add_argument("--reference-root", default=None,
                    help="default: tree of the reference listening on --port, else reference/baseline.json")
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    args = ap.parse_args(argv)
    try:
        commit = read_stamp_commit(args.reference_root, args.port)
        pin = lookup_pin(commit, args.game_build)
        config_pin = reference_readback.lookup_pin(commit, args.game_build) if args.routines else None
        result = census(Control(args.port), pin, args.id, args.elements, args.routines, config_pin,
                        want_scroll=args.scroll, want_volume=args.volume)
    except (ReadbackError, OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"reference_particle_census: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
