#!/usr/bin/env python3
"""Per-frame trace of actor flag words on an owned reference (kuluu-next-f6s0.67.7).

  reference_actor_flags_trace.py --port P install [--max 4096]
  reference_actor_flags_trace.py --port P read [--clear] [--out trace.json]
  reference_actor_flags_trace.py --port P inject --index N [--index N]
  reference_actor_flags_trace.py --port P remove
  reference_actor_flags_trace.py --port P install|read|remove --event-tasks [--ids 0,17846780] [...]

`install` first runs the reference_readback.py actor flag reading, which fails closed on an
unrecorded commit, game build or code signature. It then adds a `frame` listener that reads every
loaded actor slot and records a row when a slot appears, leaves, or changes a flag word. `frame`
counts host frames since install, so an edge is placed to one game frame. The listener only reads.

`inject` is state injection, not observation: it sets the event render flag bit that opcode 0x33
edits on the named slots of your own client. Label every result that follows it as injected state.
Outside an event the client clears the bit again on the next frame, so an injection made before an
event line does not reach the event's opcodes.

`--event-tasks` selects a second read-only listener beside the first. It logs each change of an event
task's script offset, as the frame leaves it, and each change of the model state that opcode 0x80 tests
for the actors in `--ids` (server ids; 0 is the player). `clock` holds the time.monotonic()
time of every frame, so the offset on each frame follows from the changes.
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_readback as rb  # noqa: E402
from reference_packet_tap import Control, clock_offset  # noqa: E402

TAP = "kuluu_actor_flag_trace"
TASK_TAP = "kuluu_event_task_trace"
DEFAULT_MAX = 4096
MAX_ROWS = 16384
MAX_TASK_ROWS = 60000
MODEL_FIELDS = ("event", "complete", "kind", "request", "ready_mask", "files", "missing", "skeleton", "motion")
LOADED_KINDS = (3, 4, 5)

INSTALL = """
local m, g = xi.memory, xi.game
local old = rawget(_G, '@TAP@')
if old then old.remove() end
local T = { frame = 0, rows = {}, last = {}, max = @MAX@, dropped = 0, errors = 0 }
_G.@TAP@ = T
local offsets = { @WORDS@ }
local function push(row)
  if #T.rows >= T.max then T.dropped = T.dropped + 1 return end
  T.rows[#T.rows + 1] = row
end
local function sample()
  for i = 0, @SLOTS@ - 1 do
    local p = m.read_uint32(@TABLE@ + 4 * i)
    local was = T.last[i]
    if p == 0 then
      if was then
        T.last[i] = nil
        push({ T.frame, i })
      end
    else
      local words = {}
      local changed = was == nil
      for k, w in ipairs(offsets) do
        words[k] = m.read_uint32(p + w)
        if not changed and was[k] ~= words[k] then changed = true end
      end
      if changed then
        T.last[i] = words
        local row = { T.frame, i }
        for k = 1, #offsets do row[#row + 1] = words[k] end
        push(row)
      end
    end
  end
end
T.h = xi.events.on('frame', function()
  T.frame = T.frame + 1
  local ok, err = pcall(sample)
  if not ok then
    T.errors = T.errors + 1
    T.last_error = tostring(err)
  end
end, '@TAP@.frame')
T.remove = function()
  pcall(xi.events.off, 'frame', '@TAP@.frame')
  _G.@TAP@ = nil
end
local ok, player = pcall(g.player_index)
return { installed = true, player_index = ok and player or -1, clock = string.format('%.6f', xi.clock()) }
"""

READ = """
local T = rawget(_G, '@TAP@')
if not T then return { installed = false } end
local out = { installed = true, frame = T.frame, dropped = T.dropped, errors = T.errors,
  last_error = T.last_error, rows = T.rows, clock = string.format('%.6f', xi.clock()) }
if @CLEAR@ then T.rows = {} end
return out
"""

TASK_INSTALL = """
local m, g = xi.memory, xi.game
local old = rawget(_G, '@TAP@')
if old then old.remove() end
local T = { frame = 0, rows = {}, clock = {}, task = {}, model = {}, max = @MAX@, dropped = 0, errors = 0,
  ids = { @IDS@ } }
_G.@TAP@ = T
local function push(row)
  if #T.rows >= T.max then T.dropped = T.dropped + 1 return end
  T.rows[#T.rows + 1] = row
end
local function bit(word, n) return math.floor(word / 2 ^ n) % 2 end
local function deref(at)
  if at == nil or at == 0 then return 0 end
  return m.read_uint32(at) or 0
end
local function resident(handle)
  if handle == 0 then return false end
  local lo = m.read_uint32(@LOADER@) + 8
  local hi = lo + 0x3FFFC
  if handle < lo or handle > hi then return false end
  local node = deref(handle)
  if node == 0 or (node >= lo and node <= hi) then return false end
  for _ = 1, 16 do
    local up = deref(m.read_uint32(node + @NODE_PARENT@))
    if up == node then return m.read_uint32(node + @NODE_STATE@) == 0 end
    if up == 0 then return false end
    node = up
  end
  return false
end
local function model(rec)
  local flags = m.read_uint32(rec + @FLAGS@)
  local actor = m.read_uint32(rec + @ACTOR@)
  local kind = m.read_uint8(rec + @KIND@)
  local out = { bit(flags, 7), bit(flags, 9), kind }
  if actor == 0 then return out end
  local missing, count = {}, 0
  local node = deref(actor + @FILES@)
  while node ~= 0 and count < 64 do
    count = count + 1
    if not resident(m.read_uint32(node + @FILE_HANDLE@)) then
      missing[#missing + 1] = tostring(m.read_int32(node + @FILE_ID@))
    end
    node = m.read_uint32(node + @FILE_NEXT@)
  end
  local motion = m.read_uint32(actor + @MOTION@)
  out[4] = m.read_uint8(actor + @REQUEST@)
  out[5] = m.read_uint32(actor + @READY_MASK@) % 512
  out[6] = count
  out[7] = table.concat(missing, ' ')
  out[8] = resident(m.read_uint32(actor + @SKELETON@)) and 1 or 0
  out[9] = motion == 0 and -1 or (resident(motion) and 1 or 0)
  return out
end
local function sample()
  for i = 0, @SLOTS@ - 1 do
    local rec = m.read_uint32(@TABLE@ + 4 * i)
    local task = 0
    if rec ~= 0 then task = m.read_uint32(rec + @TASK@) end
    if task ~= 0 then
      local code, pc = m.read_uint32(task + @CODE@), m.read_uint16(task + @PC@)
      local thread = m.read_uint16(task + @THREAD@)
      local op = -1
      if code ~= 0 then op = m.read_uint8(code + pc) end
      local key = task .. ':' .. code .. ':' .. pc .. ':' .. thread .. ':' .. op
      if T.task[i] ~= key then
        T.task[i] = key
        push({ T.frame, 't', m.read_uint32(rec + @SID@), pc, op, thread })
      end
    elseif T.task[i] then
      T.task[i] = nil
      push({ T.frame, 't', rec ~= 0 and m.read_uint32(rec + @SID@) or -i })
    end
  end
  for _, id in ipairs(T.ids) do
    local i = id % 1024
    if id == 0 then i = g.player_index() end
    local rec = i and m.read_uint32(@TABLE@ + 4 * i) or 0
    local out = {}
    if rec ~= 0 and (id == 0 or m.read_uint32(rec + @SID@) == id) then out = model(rec) end
    local key = table.concat(out, ':')
    if T.model[id] ~= key then
      T.model[id] = key
      local row = { T.frame, 'm', id }
      for k = 1, #out do row[#row + 1] = out[k] end
      push(row)
    end
  end
end
T.h = xi.events.on('frame', function()
  T.frame = T.frame + 1
  T.clock[#T.clock + 1] = string.format('%.4f', xi.clock())
  local ok, err = pcall(sample)
  if not ok then
    T.errors = T.errors + 1
    T.last_error = tostring(err)
  end
end, '@TAP@.frame')
T.remove = function()
  pcall(xi.events.off, 'frame', '@TAP@.frame')
  _G.@TAP@ = nil
end
return { installed = true, clock = string.format('%.6f', xi.clock()) }
"""

TASK_READ = """
local T = rawget(_G, '@TAP@')
if not T then return { installed = false } end
local out = { installed = true, frame = T.frame, dropped = T.dropped, errors = T.errors,
  last_error = T.last_error, rows = T.rows, clock = T.clock }
if @CLEAR@ then T.rows, T.clock = {}, {} end
return out
"""

REMOVE = "local T = rawget(_G, '@TAP@') if T then T.remove() end return { removed = T ~= nil }"

INJECT = """
local m = xi.memory
local out = {}
for _, i in ipairs({ @INDEXES@ }) do
  local p = m.read_uint32(@TABLE@ + 4 * i)
  if p ~= 0 then
    local before = m.read_uint32(p + @FLAGS@)
    local after = before
    if math.floor(before / @BIT@) % 2 == 0 then
      after = before + @BIT@
      m.write_uint32(p + @FLAGS@, after)
    end
    out[#out + 1] = { i, before, m.read_uint32(p + @FLAGS@) }
  end
end
local T = rawget(_G, '@TAP@')
return { slots = out, frame = T and T.frame or -1 }
"""


def fill(template, subs):
    for key, value in subs.items():
        template = template.replace(key, str(value))
    return template


def install_code(pin, max_rows=DEFAULT_MAX):
    actors = pin.get("actors")
    if not actors:
        raise rb.ReadbackError("this reference pin has no actor flag layout")
    if not 1 <= max_rows <= MAX_ROWS:
        raise rb.ReadbackError(f"--max must be 1 to {MAX_ROWS}")
    return rb.guard(fill(INSTALL, {
        "@TAP@": TAP, "@MAX@": max_rows, "@WORDS@": ", ".join(str(w) for w in actors["words"]),
        "@SLOTS@": actors["slots"], "@TABLE@": actors["table"]}))


def task_install_code(pin, ids, max_rows=MAX_TASK_ROWS):
    tasks = pin.get("event_tasks")
    if not tasks:
        raise rb.ReadbackError("this reference pin has no event task layout")
    if any(not 0 <= i < 1 << 32 for i in ids):
        raise rb.ReadbackError(f"server id out of range: {ids!r}")
    if not 1 <= max_rows <= MAX_TASK_ROWS:
        raise rb.ReadbackError(f"--max must be 1 to {MAX_TASK_ROWS}")
    names = {"@SID@": "server_id", "@FLAGS@": "flags", "@TASK@": "task", "@CODE@": "task_code",
             "@PC@": "task_pc", "@THREAD@": "task_thread", "@ACTOR@": "actor", "@KIND@": "kind",
             "@REQUEST@": "request", "@READY_MASK@": "ready_mask", "@FILES@": "files",
             "@FILE_NEXT@": "file_next", "@FILE_ID@": "file_id", "@FILE_HANDLE@": "file_handle",
             "@SKELETON@": "skeleton", "@MOTION@": "motion", "@LOADER@": "loader",
             "@NODE_PARENT@": "node_parent", "@NODE_STATE@": "node_state", "@SLOTS@": "slots",
             "@TABLE@": "table"}
    return rb.guard(fill(TASK_INSTALL, {
        "@TAP@": TASK_TAP, "@MAX@": max_rows, "@IDS@": ", ".join(str(i) for i in ids),
        **{key: tasks[name] for key, name in names.items()}}))


def check_task_signature(ctl, pin):
    table = pin["event_tasks"]["signature"]
    reads = ", ".join(f"xi.memory.read_uint32({addr})" for addr, _ in table)
    rb._check_words(table, rb._lua_list(ctl.lua(f"return {{ sig = {{ {reads} }} }}")["sig"]), "event task")


def hold_reason(state):
    """Why opcode 0x80 holds on an actor with this model state, or None when it goes on."""
    if not state or not state["event"]:
        return None
    if not state["complete"]:
        return "incomplete spawn"
    if "request" not in state or state["kind"] in LOADED_KINDS:
        return None
    if state["request"]:
        return "look request not started"
    if state["missing"]:
        return "files " + " ".join(map(str, state["missing"]))
    if not state["skeleton"]:
        return "skeleton"
    return "motion" if state["motion"] == 0 else None


def task_rows_of(reply):
    """`tasks` and `models` change rows from one TASK_READ reply; `offset` or `state` is None at the end."""
    tasks, models = [], []
    for row in map(rb._lua_list, rb._lua_list(reply.get("rows") or [])):
        frame, what, sid, rest = int(row[0]), row[1], int(row[2]), row[3:]
        if what == "t" and len(rest) in (0, 3):
            offset, op, thread = (int(v) for v in rest) if rest else (None, None, None)
            tasks.append({"frame": frame, "id": sid, "offset": offset, "op": op, "thread": thread})
        elif what == "m" and len(rest) in (0, 3, len(MODEL_FIELDS)):
            state = dict(zip(MODEL_FIELDS, rest)) if rest else None
            if state and "missing" in state:
                state["missing"] = [int(v) for v in state["missing"].split()]
            models.append({"frame": frame, "id": sid, "state": state, "hold": hold_reason(state)})
        else:
            raise rb.ReadbackError(f"malformed task row: {row!r}"[:200])
    return {"tasks": tasks, "models": models, "clock": [float(t) for t in rb._lua_list(reply.get("clock") or [])]}


def inject_code(pin, indexes):
    actors = pin.get("actors")
    if not actors:
        raise rb.ReadbackError("this reference pin has no actor flag layout")
    if not indexes or any(not 0 <= i < actors["slots"] for i in indexes):
        raise rb.ReadbackError(f"name actor slot indexes from 0 to {actors['slots'] - 1}")
    return fill(INJECT, {
        "@TAP@": TAP, "@INDEXES@": ", ".join(str(i) for i in indexes), "@TABLE@": actors["table"],
        "@FLAGS@": actors["flags"], "@BIT@": actors["event_bit"]})


def rows_of(reply, pin):
    """Trace rows as {"frame", "index", "words"}; `words` is None when the slot left the table."""
    offsets = pin["actors"]["words"]
    raw = reply.get("rows") or []
    if isinstance(raw, dict):
        raw = [raw[k] for k in sorted(raw, key=int)]
    rows = []
    for row in raw:
        if len(row) == 2:
            words = None
        elif len(row) == 2 + len(offsets):
            words = {f"{off:#x}": int(v) & 0xFFFFFFFF for off, v in zip(offsets, row[2:])}
        else:
            raise rb.ReadbackError(f"malformed trace row: {row!r}"[:200])
        rows.append({"frame": int(row[0]), "index": int(row[1]), "words": words})
    return rows


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--reference-root", default=None)
    ap.add_argument("--game-build", default=rb.DEFAULT_GAME)
    ap.add_argument("verb", choices=("install", "read", "inject", "remove"))
    ap.add_argument("--max", type=int, default=None)
    ap.add_argument("--event-tasks", action="store_true", help="use the event task and model state listener")
    ap.add_argument("--ids", default="0", help="server ids for the model state, with --event-tasks")
    ap.add_argument("--clear", action="store_true")
    ap.add_argument("--index", action="append", default=[], type=lambda s: int(s, 0))
    ap.add_argument("--out")
    args = ap.parse_args(argv)
    try:
        commit = rb.read_stamp_commit(args.reference_root, args.port)
        pin = rb.lookup_pin(commit, args.game_build)
        ctl = Control(args.port)
        tap = TASK_TAP if args.event_tasks else TAP
        clear = "true" if args.clear else "false"
        if args.event_tasks and args.verb == "inject":
            raise rb.ReadbackError("--event-tasks only reads")
        if args.verb == "remove":
            result = ctl.lua(fill(REMOVE, {"@TAP@": tap}))
        elif args.event_tasks:
            check_task_signature(ctl, pin)
            if args.verb == "install":
                ids = [int(i, 0) for i in args.ids.split(",")]
                result = ctl.lua(task_install_code(pin, ids, args.max or MAX_TASK_ROWS))
            else:
                result = ctl.lua(fill(TASK_READ, {"@TAP@": tap, "@CLEAR@": clear}))
                if result.get("installed"):
                    offset, error = clock_offset(ctl)
                    result.update(task_rows_of(result))
                    result["clock"] = [round(t - offset, 4) for t in result["clock"]]
                    result["clock_offset"] = {"xi_minus_monotonic_s": offset, "error_s": error}
                    del result["rows"]
        else:
            # The signature guard of the one-shot reading covers every verb that trusts the layout.
            rb.read_actor_flags(ctl, pin, [0])
            if args.verb == "install":
                result = ctl.lua(install_code(pin, args.max or DEFAULT_MAX))
            elif args.verb == "inject":
                result = dict(ctl.lua(inject_code(pin, args.index)), injected=True)
            else:
                result = ctl.lua(fill(READ, {"@TAP@": tap, "@CLEAR@": clear}))
                if result.get("installed"):
                    result["rows"] = rows_of(result, pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_actor_flags_trace: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    text = json.dumps(result)
    if args.out:
        Path(args.out).write_text(text + "\n")
        print(json.dumps({"out": args.out, "rows": len(result.get("rows") or result.get("tasks") or [])}))
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
