#!/usr/bin/env python3
"""Trace of the event VM script offset on an owned reference or an owned Kuluu, and their comparison (kuluu-next-2jj0.28).

  reference_event_trace.py --port P install [--ids 0,17719554] [--field NAME=BASE.OFFSET:TYPE ...]
                                            [--code-bytes 8] [--max 2048]
  reference_event_trace.py --port P read [--clear] [--out trace.json]
  reference_event_trace.py --port P remove
  reference_event_trace.py --socket PATH start|read|stop [--out kuluu.json]
  reference_event_trace.py compare --kuluu kuluu.json --reference ref.json [--id SID]

`install` checks the recorded code bytes of the pinned build, then adds a read-only `frame` listener.
Every frame it samples the actors in `--ids` (server ids; 0 is the player), or every record that
holds an event task when `--ids` is `tasks` (the default). `--ids` actors also appear with no task.
Each actor row has `pc` (the u16 script offset of the selected thread), `thread`, `op`, `code` (the
script bytes from `pc`) and the named `fields`; `pc`, `thread`, `op` and `code` are null without a task.

A field is read at BASE + OFFSET, where BASE is `record` (the entity record), `actor` (its actor
object) or `task` (the event VM). TYPE is u8, i16, u16, i32, u32, f32 or hexN (N bytes, 1 to 64).
`code` and `hexN` are read one byte at a time, so they are in memory order. A `u32` value printed as
hex reads reversed against script bytes; use `hex4` for script data.

The output has the shape of scripts/motion_trace.py: `samples` with `t_mono` on the time.monotonic()
clock of scripts/burst_capture.py frame stamps, and `transitions` (start, pc and end per actor).
Guest addresses and layouts stay in the reference_readback.py `event_tasks` pin.

`--socket` is Kuluu's agent socket (`event_trace` command). Kuluu writes no per-frame samples: its
`transitions` hold one `pc` event for each instruction a task moves to, with the same field names.
`thread` there is the task's queue slot.

`compare` pairs one actor's `start` and `pc` events by `pc`, in order. The reference shows only the
instructions a frame ends on, so each paired row lasts from its `pc` to the next paired `pc`. It
prints both durations and their difference for each row and each opcode.
"""
import argparse
import difflib
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import client_pacing  # noqa: E402
import motion_trace  # noqa: E402
import reference_readback as rb  # noqa: E402
from reference_actor_flags_trace import check_task_signature, fill  # noqa: E402
from reference_packet_tap import Control, clock_offset  # noqa: E402

TAP = "kuluu_event_trace"
DEFAULT_MAX = 2048
MAX_SAMPLES = 16384
MAX_FIELDS = 16
MAX_HEX = 64
MAX_OFFSET = 0x10000
BASES = ("record", "actor", "task")
READERS = {"u8": "read_uint8", "i16": "read_int16", "u16": "read_uint16", "i32": "read_int32",
           "u32": "read_uint32", "f32": "read_float"}

INSTALL = """
local m, g = xi.memory, xi.game
local old = rawget(_G, '@TAP@')
if old then old.remove() end
local T = { ring = {}, n = 0, frame = 0, errors = 0, max = @MAX@, ids = { @IDS@ }, every = @EVERY@ }
_G.@TAP@ = T
local fields = { @FIELDS@ }
local function hex(at, len)
  local out = {}
  for i = 0, len - 1 do out[i + 1] = string.format('%02x', m.read_uint8(at + i)) end
  return table.concat(out)
end
local function value(base, f)
  if base == 0 then return false end
  local at = base + f.offset
  if f.hex > 0 then return hex(at, f.hex) end
  local v = m[f.reader](at)
  if f.reader == 'read_float' then return string.format('%.7g', v) end
  return v
end
local function row(i, rec)
  local task = m.read_uint32(rec + @TASK@)
  local bases = { record = rec, actor = m.read_uint32(rec + @ACTOR@), task = task }
  local out = { index = i, id = m.read_uint32(rec + @SID@), fields = {} }
  if task ~= 0 then
    local code, pc = m.read_uint32(task + @CODE@), m.read_uint16(task + @PC@)
    out.pc, out.thread = pc, m.read_uint16(task + @THREAD@)
    if code ~= 0 then
      out.op = m.read_uint8(code + pc)
      out.code = hex(code + pc, @CODE_BYTES@)
    end
  end
  for _, f in ipairs(fields) do out.fields[f.name] = value(bases[f.base], f) end
  return out
end
local function sample()
  local actors, seen = {}, {}
  for _, want in ipairs(T.ids) do
    local i
    if want == 0 then i = g.player_index() else i = g.entity_by_server_id(want) end
    if i ~= nil then
      local rec = m.read_uint32(@TABLE@ + 4 * i)
      if rec ~= 0 then
        seen[i] = true
        actors[#actors + 1] = row(i, rec)
      end
    end
  end
  if T.every then
    for i = 0, @SLOTS@ - 1 do
      local rec = m.read_uint32(@TABLE@ + 4 * i)
      if rec ~= 0 and not seen[i] and m.read_uint32(rec + @TASK@) ~= 0 then actors[#actors + 1] = row(i, rec) end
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
local out = { installed = true, clock = string.format('%.6f', xi.clock()), total = T.n,
  errors = T.errors, last_error = T.last_error, samples = T.ring }
if @CLEAR@ then T.ring = {} end
return out
"""

REMOVE = "local T = rawget(_G, '@TAP@') if T then T.remove() end return { removed = T ~= nil }"

FIELD = re.compile(r"(\w+)=(\w+)\.(0x[0-9a-fA-F]+|\d+):(\w+)")


def parse_field(text):
    """One `--field` value as {"name", "base", "offset", "reader", "hex"}."""
    match = FIELD.fullmatch(text)
    if not match:
        raise rb.ReadbackError(f"--field takes NAME=BASE.OFFSET:TYPE, not {text!r}")
    name, base, offset, kind = match.groups()
    offset = int(offset, 0)
    if base not in BASES:
        raise rb.ReadbackError(f"field base must be one of {', '.join(BASES)}, not {base!r}")
    if offset >= MAX_OFFSET:
        raise rb.ReadbackError(f"field offset must be under {MAX_OFFSET:#x}: {text!r}")
    length = re.fullmatch(r"hex(\d+)", kind)
    if length:
        length = int(length.group(1))
        if not 1 <= length <= MAX_HEX:
            raise rb.ReadbackError(f"hexN takes 1 to {MAX_HEX} bytes: {text!r}")
    elif kind not in READERS:
        raise rb.ReadbackError(f"field type must be hexN or one of {', '.join(READERS)}, not {kind!r}")
    return {"name": name, "base": base, "offset": offset, "reader": READERS.get(kind, ""), "hex": length or 0}


def install_code(pin, ids, fields=(), code_bytes=8, max_samples=DEFAULT_MAX):
    """The listener source. `ids` None samples every record that holds an event task."""
    tasks = pin.get("event_tasks")
    if not tasks:
        raise rb.ReadbackError("this reference pin has no event task layout")
    if ids is not None and (not ids or any(not 0 <= i < 1 << 32 for i in ids)):
        raise rb.ReadbackError(f"server id out of range: {ids!r}")
    if len(fields) > MAX_FIELDS or len({f["name"] for f in fields}) != len(fields):
        raise rb.ReadbackError(f"name up to {MAX_FIELDS} fields, each once")
    if not 1 <= code_bytes <= MAX_HEX:
        raise rb.ReadbackError(f"--code-bytes must be 1 to {MAX_HEX}")
    if not 1 <= max_samples <= MAX_SAMPLES:
        raise rb.ReadbackError(f"--max must be 1 to {MAX_SAMPLES}")
    # parse_field admits only word characters in names, so they need no quoting.
    lua_fields = ", ".join(
        "{{ name = '{name}', base = '{base}', offset = {offset}, reader = '{reader}', hex = {hex} }}".format(**f)
        for f in fields)
    names = {"@SID@": "server_id", "@TASK@": "task", "@CODE@": "task_code", "@PC@": "task_pc",
             "@THREAD@": "task_thread", "@ACTOR@": "actor", "@SLOTS@": "slots", "@TABLE@": "table"}
    return rb.guard(fill(INSTALL, {
        "@TAP@": TAP, "@MAX@": max_samples, "@IDS@": ", ".join(str(i) for i in ids or [0]),
        "@EVERY@": "true" if ids is None else "false", "@FIELDS@": lua_fields, "@CODE_BYTES@": code_bytes,
        **{key: tasks[name] for key, name in names.items()}}))


def normalize(reply, offset):
    """Samples from one READ reply. `offset` is xi_clock - time.monotonic()."""
    samples = []
    for raw in rb._lua_list(reply.get("samples") or []):
        actors = []
        for actor in rb._lua_list(raw.get("actors") or []):
            row = {"id": int(actor["id"]), "index": int(actor["index"])}
            for key in ("pc", "thread", "op"):
                row[key] = None if actor.get(key) is None else int(actor[key])
            row["code"] = actor.get("code")
            # An empty Lua table can arrive as a JSON array; `false` marks a base that was absent.
            fields = actor.get("fields") or {}
            row["fields"] = {k: None if v is False else v for k, v in fields.items()}
            actors.append(row)
        samples.append({"t_mono": float(raw["t"]) - offset, "frame": int(raw["frame"]), "actors": actors})
    return samples


def transitions(samples):
    """`start`, `pc` and `end` events per actor record, from the script offset and thread of each sample."""
    events, live = [], {}
    for sample in samples:
        now = {(a["index"], a["id"]): (a["pc"], a["thread"], a["op"]) for a in sample["actors"] if a["pc"] is not None}
        base = {"t_mono": sample["t_mono"], "frame": sample["frame"]}
        for key, (pc, thread, op) in now.items():
            was = live.get(key)
            if was is None or was[:2] != (pc, thread):
                events.append(dict(base, event="start" if was is None else "pc", index=key[0], id=key[1],
                                   pc=pc, thread=thread, op=op))
        for key in [k for k in live if k not in now]:
            events.append(dict(base, event="end", index=key[0], id=key[1]))
        live = now
    return events


def normalize_kuluu(reply, offset):
    """Transitions from one Kuluu reply. `offset` is host_s - time.monotonic()."""
    return [{"t_mono": row["host_s"] - offset,
             **{key: row[key] for key in ("event", "index", "id", "pc", "thread", "op")}}
            for row in reply.get("transitions") or []]


def actor_steps(doc, actor):
    """(t_mono, pc, op) of each instruction `actor` moved to."""
    return [(e["t_mono"], e["pc"], e["op"]) for e in doc["transitions"]
            if e["id"] == actor and e["event"] in ("start", "pc")]


def pair_steps(kuluu, reference):
    """Rows for the steps both traces took, paired in order by `pc`.

    A row lasts until the next paired step, so it includes the instructions only Kuluu lists.
    The last paired step has no end and gives no row. Returns the rows and the reference offsets
    with no partner.
    """
    match = difflib.SequenceMatcher(a=[s[1] for s in reference], b=[s[1] for s in kuluu], autojunk=False)
    pairs = [(block.a + i, block.b + i) for block in match.get_matching_blocks() for i in range(block.size)]
    rows = []
    for (r, k), (next_r, next_k) in zip(pairs, pairs[1:]):
        ref_s = reference[next_r][0] - reference[r][0]
        kuluu_s = kuluu[next_k][0] - kuluu[k][0]
        rows.append({"pc": reference[r][1], "op": reference[r][2], "reference_s": ref_s,
                     "kuluu_s": kuluu_s, "diff_s": kuluu_s - ref_s})
    paired = {r for r, _ in pairs}
    return rows, [s[1] for i, s in enumerate(reference) if i not in paired]


def by_opcode(rows):
    """{op: (count, summed difference)} in opcode order."""
    totals = {}
    for row in rows:
        count, diff = totals.get(row["op"], (0, 0.0))
        totals[row["op"]] = (count + 1, diff + row["diff_s"])
    return dict(sorted(totals.items()))


def compare(kuluu, reference, actor=None):
    """The printed comparison for `actor`, or for every actor both traces list."""
    ids = [actor] if actor is not None else sorted(
        {e["id"] for e in kuluu["transitions"]} & {e["id"] for e in reference["transitions"]})
    lines = []
    for one in ids:
        rows, missing = pair_steps(actor_steps(kuluu, one), actor_steps(reference, one))
        if not rows:
            continue
        lines.append(f"actor {one}: {len(rows)} paired rows, reference offsets with no Kuluu partner: {missing}")
        lines.append("    pc   op  reference_s  kuluu_s  kuluu-reference")
        lines.extend(f"{r['pc']:6} 0x{r['op']:02X} {r['reference_s']:11.3f} {r['kuluu_s']:8.3f} {r['diff_s']:+8.3f}"
                     for r in rows)
        lines.append("a reference row starts at the end of the frame that reached the pc, a Kuluu row when the opcode ran:")
        lines.append("after a yield the reference row is one frame long and the Kuluu row is 0; sum such rows before you compare")
        lines.append("per opcode: rows, summed kuluu-reference")
        lines.extend(f"  0x{op:02X} {count:4} {diff:+8.3f}" for op, (count, diff) in by_opcode(rows).items())
    if not lines:
        raise rb.ReadbackError("the traces share no actor with two paired offsets")
    return "\n".join(lines)


def run_kuluu(args):
    sock = motion_trace.KuluuSocket(args.socket, command="event_trace")
    if args.verb == "start":
        reply = sock.call(op="start", capacity=args.max)
        print(json.dumps(reply))
    elif args.verb == "stop":
        print(json.dumps(sock.call(op="stop")))
    else:
        offset, error = motion_trace.kuluu_clock_offset(sock)
        reply = sock.call(op="read", keep=not args.clear)
        doc = {"type": "event_trace", "client": "kuluu",
               "clock_offset": {"client_minus_monotonic_s": offset, "error_s": error},
               "dropped": reply.get("dropped"), "transitions": normalize_kuluu(reply, offset)}
        if args.out:
            Path(args.out).write_text(json.dumps(doc) + "\n")
            print(f"{len(doc['transitions'])} transitions, {doc['dropped']} dropped -> {args.out}")
        else:
            print(json.dumps(doc))


def parse_ids(text):
    """None for `tasks`, else the server ids."""
    if text == "tasks":
        return None
    return [int(i, 0) for i in text.split(",") if i.strip()]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, help="control port of a reference you own")
    ap.add_argument("--socket", help="Kuluu FFXI_AGENT_LISTEN Unix socket path you own")
    ap.add_argument("--reference-root", default=None,
                    help="default: tree of the reference listening on --port, else reference/baseline.json")
    ap.add_argument("--game-build", default=rb.DEFAULT_GAME)
    ap.add_argument("verb", choices=("install", "start", "read", "stop", "remove", "compare"))
    ap.add_argument("--kuluu", help="compare: a Kuluu trace file from `read --out`")
    ap.add_argument("--reference", help="compare: a reference trace file from `read --out`")
    ap.add_argument("--id", type=int, help="compare: one server id; default: every actor in both traces")
    ap.add_argument("--ids", default="tasks", help="`tasks`, or a comma list of server ids; 0 is the player")
    ap.add_argument("--field", action="append", default=[], help="NAME=BASE.OFFSET:TYPE, repeatable")
    ap.add_argument("--code-bytes", type=int, default=8, help="script bytes to record from the offset")
    ap.add_argument("--max", type=int, default=DEFAULT_MAX, help="ring size in frames")
    ap.add_argument("--clear", action="store_true")
    ap.add_argument("--out")
    args = ap.parse_args(argv)
    if args.verb == "compare":
        if not args.kuluu or not args.reference:
            ap.error("compare needs --kuluu and --reference")
    elif args.socket:
        if args.verb not in ("start", "read", "stop"):
            ap.error("--socket takes start, read or stop")
    elif args.port is None or args.verb not in ("install", "read", "remove"):
        ap.error("--port takes install, read or remove")
    if args.verb in ("install", "start"):
        client_pacing.require([args.socket or args.port], client_pacing.TIMING_FPS, "reference_event_trace")
    try:
        if args.verb == "compare":
            print(compare(json.loads(Path(args.kuluu).read_text()), json.loads(Path(args.reference).read_text()),
                          args.id))
            return 0
        if args.socket:
            run_kuluu(args)
            return 0
        commit = rb.read_stamp_commit(args.reference_root, args.port)
        pin = rb.lookup_pin(commit, args.game_build)
        identity = {"reference": commit, "game": args.game_build}
        ctl = Control(args.port)
        if args.verb == "install":
            code = install_code(pin, parse_ids(args.ids), [parse_field(f) for f in args.field],
                                args.code_bytes, args.max)
            check_task_signature(ctl, pin)
            print(json.dumps(ctl.lua(code)))
        elif args.verb == "remove":
            print(json.dumps(ctl.lua(fill(REMOVE, {"@TAP@": TAP}))))
        else:
            offset, error = clock_offset(ctl)
            reply = ctl.lua(rb.guard(fill(READ, {"@TAP@": TAP, "@CLEAR@": "true" if args.clear else "false"})))
            if not reply.get("installed"):
                raise rb.ReadbackError("no event trace is installed; run install first")
            samples = normalize(reply, offset)
            doc = {"type": "event_trace", "client": "reference", "identity": identity,
                   "clock_offset": {"client_minus_monotonic_s": offset, "error_s": error},
                   "total": reply.get("total"), "errors": reply.get("errors"),
                   "last_error": reply.get("last_error"), "samples": samples,
                   "transitions": transitions(samples)}
            if args.out:
                Path(args.out).write_text(json.dumps(doc) + "\n")
                print(f"{len(samples)} samples, {len(doc['transitions'])} transitions, "
                      f"{doc['errors']} errors -> {args.out}")
            else:
                print(json.dumps(doc))
    except (rb.ReadbackError, OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"reference_event_trace: {err}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
