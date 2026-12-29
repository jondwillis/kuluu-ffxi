#!/usr/bin/env python3
"""Frame-stamped effect-routine trace for a reference client you own (kuluu-next-f6s0.19.14).

Read-only. It installs a `frame` listener through the control port's `lua` command. Each frame the
listener walks the task manager's routine tasks (addresses from reference_particle_census.PINS, the
same pinned build) and logs, for each routine, its first sight, every change of its current command,
and its end. It also stamps every s2c 0x028 with the same frame counter.
When a routine is first seen, the listener lists the command offsets whose opcode is 0x2B, so the
trace can name the frame at which the routine's command pointer first reached or passed the damage
callback. It uses only xi.memory reads, xi.events and xi.game entity reads.

  reference_routine_trace.py --port 54301 install [--per-frame | --per-frame-all] [--wall]
  reference_routine_trace.py --port 54301 read --out trace.jsonl   # drains the ring, appends
  reference_routine_trace.py --port 54301 remove
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402
from reference_particle_census import lookup_pin  # noqa: E402
from reference_readback import read_stamp_commit  # noqa: E402

NAME = "kuluu_routine_trace"
MAX_RING = 24000

INSTALL = r"""
local T = rawget(_G, '@NAME@')
if T and T.remove then T.remove() end
T = { ring = {}, frame = 0, seen = {} }
_G.@NAME@ = T
local m = xi.memory
local function rd(a)
  if a == nil or a < 65536 then return 0 end
  local ok, v = pcall(m.read_uint32, a)
  if ok and v ~= nil then return v end
  return 0
end
local function name_at(a)
  if a < 65536 then return '' end
  local ok, b = pcall(m.read_bytes, a, 4)
  if not ok or b == nil then return '' end
  return (string.gsub(b, '[^%w]', '_'))
end
local function push(r)
  T.ring[#T.ring + 1] = r
  if #T.ring > @MAX_RING@ then table.remove(T.ring, 1) end
end
T.h0 = xi.events.on('packet_in', function(e)
  if e.id == 0x028 then push({ f = T.frame, ev = 'pkt28', size = e.size }) end
end, '@NAME@.pkt')
if @PER_FRAME@ >= 1 then
  T.h2 = xi.events.on('text_in', function(e)
    if e.blocked then return end
    local txt = tostring(e.modified or e.data or '')
    -- Chat text carries game-encoded bytes that are not UTF-8; the control port's JSON rejects them.
    txt = string.gsub(string.sub(txt, 1, 48), '[\128-\255]', '?')
    push({ f = T.frame, ev = 'text', mode = e.mode_modified or e.mode, text = txt })
  end, '@NAME@.txt')
end
T.h1 = xi.events.on('frame', function()
  T.frame = T.frame + 1
  if @WALL@ == 1 then
    local g = rd(@GAME@)
    local w = rd(@WALKER@)
    local d = -1
    local s = -1
    if g ~= 0 then d = m.read_float(g + @FRAME_TICKS@) end
    if w ~= 0 then s = m.read_float(w + @WALKER_STEP@) end
    -- The control port's JSON drops the fraction of a number, so the clock words travel as text.
    push({ f = T.frame, ev = 'clk', t = string.format('%.6f', xi.clock()),
           d = string.format('%.4f', d), s = string.format('%.4f', s) })
  end
  local mgr = rd(@TASKS@)
  if mgr == 0 then return end
  local task = rd(mgr + @TASK_HEAD@)
  local n = 0
  local live = {}
  while task ~= 0 and n < @MAX_TASKS@ do
    if rd(task) == @ROUTINE_VTABLE@ then
      live[task] = true
      local cmd = rd(task + @R_CMD@)
      local first = rd(task + @R_START@)
      local s = T.seen[task]
      local step = -1
      local op = -1
      if cmd ~= 0 and first ~= 0 and cmd >= first then
        step = (cmd - first) / 4
        op = rd(cmd) % 256
      end
      if s == nil then
        local res = rd(rd(task + @R_RES@))
        local node = res
        local parent = rd(rd(node + @PARENT@))
        local dir = ''
        if parent ~= 0 and parent ~= node then dir = name_at(parent + @NODE_NAME@) end
        local actor = rd(task + @R_LINKS@ + @LINK_FIRST@)
        local tgt = rd(task + @R_LINKS@ + @LINK_SECOND@)
        local offs = {}
        local cmds = {}
        local pos = first
        local guard = 0
        while pos ~= 0 and guard < 3000 do
          local w = rd(pos)
          local len = math.floor(w / 256) % 32
          if len == 0 then break end
          if w % 256 == 0x2B then offs[#offs + 1] = (pos - first) / 4 end
          if len > 1 then
            cmds[#cmds + 1] = { step = (pos - first) / 4, op = w % 256, delay = rd(pos + 4) % 65536 }
          end
          pos = pos + len * 4
          guard = guard + 1
        end
        local nm = name_at(res + @NODE_NAME@)
        s = { step = -2, op = -2, id = nm }
        T.seen[task] = s
        push({ f = T.frame, ev = 'new', task = task, id = nm, dir = dir,
               caster = rd(rd(actor + @ACTOR_RECORD@) + @RECORD_SID@),
               target = rd(rd(tgt + @ACTOR_RECORD@) + @RECORD_SID@),
               cb = offs, cmds = cmds, step = step, el = m.read_float(task + @R_ELAPSED@) })
      end
      if s.step ~= step then
        push({ f = T.frame, ev = 'step', task = task, step = step, op = op,
               el = m.read_float(task + @R_ELAPSED@), wait = m.read_float(task + @R_WAIT@) })
        s.step = step
        s.op = op
      end
      if @PER_FRAME@ >= 1 and (@PER_FRAME@ == 2 or string.sub(s.id, 1, 3) == 'ati' or s.id == 'dada') then
        push({ f = T.frame, ev = 'el', task = task, id = s.id, step = step, pos = n,
               el = m.read_float(task + @R_ELAPSED@), wait = m.read_float(task + @R_WAIT@) })
      end
    end
    n = n + 1
    task = rd(task + @TASK_NEXT@)
  end
  for k, _ in pairs(T.seen) do
    if not live[k] then
      push({ f = T.frame, ev = 'end', task = k })
      T.seen[k] = nil
    end
  end
end, '@NAME@.frame')
T.remove = function()
  pcall(xi.events.off, 'packet_in', '@NAME@.pkt')
  pcall(xi.events.off, 'frame', '@NAME@.frame')
  pcall(xi.events.off, 'text_in', '@NAME@.txt')
  _G.@NAME@ = nil
end
return { installed = true }
"""

READ = r"""
local T = rawget(_G, '@NAME@')
if not T then return { installed = false } end
local out = { installed = true, frame = T.frame, records = T.ring }
T.ring = {}
return out
"""

REMOVE = "local T = rawget(_G, '@NAME@') if T then T.remove() end return { removed = T ~= nil }"


# Read-only frame clock words of the same pinned build (docs/title-clip-duration-rule-implement-2660-w47-20261219.json).
# The game global's +0x28 float is the published frame delta; the walker global's +0xEB0 float is
# the step that a routine subtracts from its wait each update.
FRAME_CLOCK = {"game": 0x10457AAC, "frame_ticks": 0x28, "walker": 0x1047D158, "walker_step": 0xEB0}


def install_code(pin, per_frame=0, wall=False):
    subs = {
        "@PER_FRAME@": str(int(per_frame)),
        "@WALL@": str(int(wall)),
        "@GAME@": str(FRAME_CLOCK["game"]),
        "@FRAME_TICKS@": str(FRAME_CLOCK["frame_ticks"]),
        "@WALKER@": str(FRAME_CLOCK["walker"]),
        "@WALKER_STEP@": str(FRAME_CLOCK["walker_step"]),
        "@NAME@": NAME,
        "@MAX_RING@": str(MAX_RING),
        "@TASKS@": str(pin["task_manager"]),
        "@TASK_HEAD@": str(pin["task_head"]),
        "@TASK_NEXT@": str(pin["task_next"]),
        "@MAX_TASKS@": str(pin["max_tasks"]),
        "@ROUTINE_VTABLE@": str(pin["routine_vtable"]),
        "@R_RES@": str(pin["routine_resource"]),
        "@R_CMD@": str(pin["routine_command"]),
        "@R_START@": str(pin["routine_start"]),
        "@R_ELAPSED@": str(pin["routine_elapsed"]),
        "@R_WAIT@": str(pin["routine_wait"]),
        "@R_LINKS@": str(pin["routine_links"]),
        "@LINK_FIRST@": str(pin["link_first"]),
        "@LINK_SECOND@": str(pin["link_second"]),
        "@ACTOR_RECORD@": str(pin["actor_record"]),
        "@RECORD_SID@": str(pin["record_server_id"]),
        "@PARENT@": str(pin["node_parent"]),
        "@NODE_NAME@": str(pin["node_name"]),
    }
    code = INSTALL
    for key, value in subs.items():
        code = code.replace(key, value)
    return code


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--game-build", default="30261102_0")
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("install")
    p.add_argument("--per-frame", action="store_true",
                   help="also log each frame's elapsed for every ati? routine and dada ('el' records) and each chat line ('text' records)")
    p.add_argument("--per-frame-all", action="store_true",
                   help="like --per-frame, but log the elapsed of every routine each frame (spell trees: main, shwh, wash, tgt0, mdam)")
    p.add_argument("--wall", action="store_true",
                   help="also log each frame's xi.clock(), published frame delta and routine step as decimal text ('clk' records)")
    p = sub.add_parser("read")
    p.add_argument("--out", required=True, help="append records as JSON lines")
    sub.add_parser("remove")
    args = ap.parse_args(argv)
    ctl = Control(args.port)
    if args.cmd == "install":
        pin = lookup_pin(read_stamp_commit(None, args.port), args.game_build)
        level = 2 if args.per_frame_all else int(args.per_frame)
        print(json.dumps(ctl.lua(install_code(pin, level, args.wall))))
    elif args.cmd == "read":
        doc = ctl.lua(READ.replace("@NAME@", NAME))
        recs = doc.get("records") or []
        if isinstance(recs, dict):
            recs = [recs[k] for k in sorted(recs, key=int)]
        with open(args.out, "a") as fh:
            for r in recs:
                fh.write(json.dumps(r) + "\n")
        print(f"{len(recs)} records, frame {doc.get('frame')}")
    else:
        print(json.dumps(ctl.lua(REMOVE.replace("@NAME@", NAME))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
