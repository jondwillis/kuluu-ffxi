#!/usr/bin/env python3
"""Log which title backdrop clip and zone an owned reference shows, per cycle.

Read-only. Each poll sends one `lua` control action from a fixed template that calls only
xi.memory reads and xi.clock. It reads two things:

- the title zone that the last 0x7B stage loaded, and
- the names of the running scheduler instances, from the engine task list.

The clip names come from the `loop` routine of the title DAT (ROM/0/23.DAT), parsed at run time:
its 0x3D and 0xAF blocks list the candidate routines (mov*, ex*) and each routine's 0x7B zone.
A clip record joins the running instance name with the zone read back and the DAT zone.
A cycle starts when a clip of the first block (mov*) starts.

Guest addresses live in PINS, keyed by the reference commit and game build. A different pin, or
code bytes that differ from the recorded signatures, fails closed.

Usage (launch the reference first, without --character, so it idles at the lobby title):
  python3 scripts/reference_title_clips.py --port PORT --seconds 1500 --out clips.jsonl
"""
import argparse
import json
import re
import struct
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402
from reference_readback import resolve_reference_root  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# Static reads of build/reference-november/generated (pin 4cb22de, game 30261102_0), checked live
# on 2026-12-03 (survey-19ec-tc1):
# - 0x7B handler 0x10057FDF calls 0x1018C970, which stores the zone at [[0x1065DCBC] + 0x1B4].
# - Instance init 0x10057270 sets vtable 0x1032C860; 0x100573E0 stores the resource handle at +0x80.
# - Resource init 0x100569D0 copies the chunk header, so the 4-byte routine name is at +0x20.
# - 0x10074F80 links tasks from [[0x1047E2F0] + 0xD04 + 4 * priority] through +0xC.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "title_object": 0x1065DCBC,
        "title_zone": 0x1B4,
        "task_manager": 0x1047E2F0,
        "task_head": 0xD04,
        "task_next": 0xC,
        "scheduler_vtable": 0x1032C860,
        "instance_handle": 0x80,
        "resource_name": 0x20,
        # Code bytes that must match before any read: address, two little-endian words.
        "signatures": (
            (0x10057FDF, 0x65DCBCA1, 0x0FC08510),  # 0x7B handler: mov eax, [title_object]
            (0x1018CA8A, 0xDCBC158B, 0x006A1065),  # zone store: mov edx, [title_object]
            (0x10057412, 0x00808689, 0x0B740000),  # mov [esi + 0x80], eax
        ),
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]

TITLE_DAT = "ROM/0/23.DAT"
MAX_TASKS = 20000
FORBIDDEN = ("write_", "alloc", "ffi.", "os.", "io.", "require", "load", "events")

TEMPLATE = """
local m = xi.memory
local out = { sig = {}, names = {} }
for _, a in ipairs({ @SIG_ADDRS@ }) do
  out.sig[#out.sig + 1] = { m.read_uint32(a), m.read_uint32(a + 4) }
end
out.clock = string.format('%.6f', xi.clock())
local obj = m.read_uint32(@TITLE_OBJECT@)
out.zone = (obj ~= 0) and m.read_int32(obj + @TITLE_ZONE@) or -1
local t = m.read_uint32(m.read_uint32(@TASK_MANAGER@) + @TASK_HEAD@)
local n = 0
while t ~= 0 and n < @MAX_TASKS@ do
  n = n + 1
  if m.read_uint32(t) == @VTABLE@ then
    local h = m.read_uint32(t + @HANDLE@)
    local r = (h ~= 0) and m.read_uint32(h) or 0
    if r ~= 0 then
      out.names[#out.names + 1] = { string.format('%x', t), m.read_string(r + @NAME@, 4, true) }
    end
  end
  t = m.read_uint32(t + @TASK_NEXT@)
end
out.tasks = n
return out
"""


class ClipError(Exception):
    pass


def guard(code):
    """Refuse templates that could write, hook, or reach outside xi.memory reads."""
    for word in FORBIDDEN:
        if word in code:
            raise ClipError(f"template contains forbidden text {word!r}")
    return code


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ClipError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def build_code(pin):
    subs = {
        "@SIG_ADDRS@": ", ".join(str(a) for a, _, _ in pin["signatures"]),
        "@TITLE_OBJECT@": str(pin["title_object"]),
        "@TITLE_ZONE@": str(pin["title_zone"]),
        "@TASK_MANAGER@": str(pin["task_manager"]),
        "@TASK_HEAD@": str(pin["task_head"]),
        "@TASK_NEXT@": str(pin["task_next"]),
        "@VTABLE@": str(pin["scheduler_vtable"]),
        "@HANDLE@": str(pin["instance_handle"]),
        "@NAME@": str(pin["resource_name"]),
        "@MAX_TASKS@": str(MAX_TASKS),
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, value)
    return guard(code)


def check_signatures(pin, sig):
    if len(sig) != len(pin["signatures"]):
        raise ClipError("signature reply has the wrong length")
    for (addr, w0, w1), got in zip(pin["signatures"], sig):
        got = [int(x) & 0xFFFFFFFF for x in got]
        if got != [w0, w1]:
            raise ClipError(
                f"code signature mismatch at {addr:#x}: got {got[0]:#x} {got[1]:#x}; "
                "this is not the recorded build"
            )


def routines(data):
    """Yield (name, chunk bytes) for each scheduler routine (chunk kind 7) in a DAT."""
    off = 0
    while off + 16 <= len(data):
        word = struct.unpack_from("<I", data, off + 4)[0]
        size = ((word >> 7) & 0x7FFFF) * 16
        if size < 16 or off + size > len(data):
            break
        if word & 0x7F == 7:
            yield data[off:off + 4].decode("latin1"), data[off:off + size]
        off += size


def stages(chunk):
    """Yield (opcode, stage bytes) from the section-2 offset at chunk + 0x24."""
    cur = struct.unpack_from("<I", chunk, 0x24)[0]
    while cur + 4 <= len(chunk):
        head = struct.unpack_from("<I", chunk, cur)[0]
        op, length = head & 0xFF, (head >> 8) & 0x1F
        if op == 0 or length == 0:
            return
        yield op, chunk[cur:cur + length * 4]
        cur += length * 4


def title_table(data):
    """Map each clip routine to (group, zone) from the `loop` routine of the title DAT.

    Group 0 is the 0x3D block; groups 1.. are the 0xAF blocks in loop order.
    """
    by_name = dict(routines(data))
    if "loop" not in by_name:
        raise ClipError("title DAT has no loop routine")
    table, group, in_block = {}, -1, False
    for op, body in stages(by_name["loop"]):
        if op in (0x3D, 0xAF):
            group, in_block = group + 1, True
        elif op == 0x3E:
            in_block = False
        elif op == 0x3B and in_block:
            name = body[8:12].decode("latin1")
            zone = next(
                (struct.unpack_from("<I", b, 8)[0] for o, b in stages(by_name.get(name, b"")) if o == 0x7B),
                None,
            ) if name in by_name else None
            table[name] = {"group": group, "zone": zone}
    if not table:
        raise ClipError("title loop lists no clip routines")
    return table


class Tracker:
    """Turn polls into clip records and count cycles."""

    def __init__(self, table):
        self.table = table
        self.current = None  # (task, name)
        self.cycle = 0
        self.clips = []

    def update(self, poll, t_mono):
        running = [(t, n) for t, n in poll["names"] if n in self.table]
        events = []
        key = running[-1] if running else None
        if key == self.current:
            if self.clips and poll["zone"] != self.clips[-1]["zone"]:
                self.clips[-1]["zone"] = poll["zone"]
                self.clips[-1]["zone_matches_dat"] = poll["zone"] == self.clips[-1]["dat_zone"]
            return events
        if self.clips and self.clips[-1].get("end_t_mono") is None:
            self.clips[-1]["end_t_mono"] = t_mono
            self.clips[-1]["seconds"] = round(t_mono - self.clips[-1]["start_t_mono"], 2)
        self.current = key
        if key is None:
            events.append({"event": "no_clip", "t_mono": t_mono, "zone": poll["zone"]})
            return events
        name = key[1]
        info = self.table[name]
        if info["group"] == 0:
            self.cycle += 1
        clip = {
            "event": "clip",
            "cycle": self.cycle,
            "group": info["group"],
            "clip": name,
            "task": key[0],
            "zone": poll["zone"],
            "dat_zone": info["zone"],
            "zone_matches_dat": poll["zone"] == info["zone"],
            "start_t_mono": t_mono,
            "start_clock": poll["clock"],
            "end_t_mono": None,
            "running": [n for _, n in running],
        }
        self.clips.append(clip)
        events.append(clip)
        return events

    def summary(self):
        complete = [c for c in self.clips if c["cycle"] >= 1 and c.get("end_t_mono") is not None]
        cycles = {}
        for c in self.clips:
            cycles.setdefault(c["cycle"], []).append(c["clip"])
        return {
            "event": "summary",
            "cycles_started": self.cycle,
            "order": {str(k): v for k, v in sorted(cycles.items())},
            "complete_clips": len(complete),
            "zone_mismatches": [c["clip"] for c in self.clips if not c["zone_matches_dat"]],
        }


def poll_once(ctl, pin, code):
    a = time.monotonic()
    res = ctl.lua(code)
    b = time.monotonic()
    if isinstance(res, str):
        res = json.loads(res)
    check_signatures(pin, res["sig"])
    names = res.get("names") or []
    if isinstance(names, dict):  # an empty Lua table can arrive as an object
        names = list(names.values())
    res["names"] = [(t, n) for t, n in names]
    return res, (a + b) / 2, (b - a) / 2


def read_stamp_commit(reference_root, port=None):
    """Commit stamped in the tree; no root means the tree of the reference listening on `port`."""
    stamp = Path(resolve_reference_root(reference_root, port)) / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
    return json.loads(stamp.read_text())["commit"]


def baseline():
    return json.loads((REPO / "reference/baseline.json").read_text())


def main(argv=None):
    base = baseline()
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--seconds", type=float, default=600.0, help="how long to log")
    ap.add_argument("--interval", type=float, default=0.25, help="seconds between polls")
    ap.add_argument("--out", help="append JSON lines here as well as to stdout")
    ap.add_argument("--reference-root", default=None)
    ap.add_argument("--game", default=str(REPO / base["game"]), help="game install with the title DAT")
    ap.add_argument("--game-build", default=base["game_version"], help="game build name of the launch")
    args = ap.parse_args(argv)
    out = open(args.out, "a") if args.out else None

    def emit(doc):
        line = json.dumps(doc)
        print(line, flush=True)
        if out:
            out.write(line + "\n")
            out.flush()

    try:
        commit = read_stamp_commit(args.reference_root, args.port)
        pin = lookup_pin(commit, args.game_build)
        table = title_table((Path(args.game) / TITLE_DAT).read_bytes())
        code = build_code(pin)
        ctl = Control(args.port)
        emit({"event": "start", "t_mono": time.monotonic(), "wall": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
              "reference": commit, "game": args.game_build, "port": args.port, "table": table})
        tracker = Tracker(table)
        end = time.monotonic() + args.seconds
        while time.monotonic() < end:
            poll, t_mono, err = poll_once(ctl, pin, code)
            for doc in tracker.update(poll, round(t_mono, 3)):
                doc.setdefault("t_err", round(err, 3))
                emit(doc)
            time.sleep(args.interval)
        emit(tracker.summary())
    except (ClipError, OSError, KeyError, ValueError, RuntimeError, ConnectionError) as err:
        print(f"reference_title_clips: {err}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
