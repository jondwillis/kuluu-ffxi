#!/usr/bin/env python3
"""Per-frame trace of actor flag words on an owned reference (kuluu-next-f6s0.67.7).

  reference_actor_flags_trace.py --port P install [--max 4096]
  reference_actor_flags_trace.py --port P read [--clear] [--out trace.json]
  reference_actor_flags_trace.py --port P inject --index N [--index N]
  reference_actor_flags_trace.py --port P remove

`install` first runs the reference_readback.py actor flag reading, which fails closed on an
unrecorded commit, game build or code signature. It then adds a `frame` listener that reads every
loaded actor slot and records a row when a slot appears, leaves, or changes a flag word. `frame`
counts host frames since install, so an edge is placed to one game frame. The listener only reads.

`inject` is state injection, not observation: it sets the event render flag bit that opcode 0x33
edits on the named slots of your own client. Label every result that follows it as injected state.
Outside an event the client clears the bit again on the next frame, so an injection made before an
event line does not reach the event's opcodes.
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_readback as rb  # noqa: E402
from reference_packet_tap import Control  # noqa: E402

TAP = "kuluu_actor_flag_trace"
DEFAULT_MAX = 4096
MAX_ROWS = 16384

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
    ap.add_argument("--max", type=int, default=DEFAULT_MAX)
    ap.add_argument("--clear", action="store_true")
    ap.add_argument("--index", action="append", default=[], type=lambda s: int(s, 0))
    ap.add_argument("--out")
    args = ap.parse_args(argv)
    try:
        commit = rb.read_stamp_commit(args.reference_root, args.port)
        pin = rb.lookup_pin(commit, args.game_build)
        ctl = Control(args.port)
        if args.verb == "remove":
            result = ctl.lua(fill(REMOVE, {"@TAP@": TAP}))
        else:
            # The signature guard of the one-shot reading covers every verb that trusts the layout.
            rb.read_actor_flags(ctl, pin, [0])
            if args.verb == "install":
                result = ctl.lua(install_code(pin, args.max))
            elif args.verb == "inject":
                result = dict(ctl.lua(inject_code(pin, args.index)), injected=True)
            else:
                result = ctl.lua(fill(READ, {"@TAP@": TAP, "@CLEAR@": "true" if args.clear else "false"}))
                if result.get("installed"):
                    result["rows"] = rows_of(result, pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_actor_flags_trace: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    text = json.dumps(result)
    if args.out:
        Path(args.out).write_text(text + "\n")
        print(json.dumps({"out": args.out, "rows": len(result.get("rows") or [])}))
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
