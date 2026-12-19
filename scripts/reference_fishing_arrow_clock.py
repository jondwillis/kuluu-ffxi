#!/usr/bin/env python3
"""Stamp reference fishing-fight arrows and presses on one clock.

A reference adapter. It installs a frame listener through the control port's `lua`
command. Each frame the listener reads the fight state with xi.memory and stamps it
with xi.clock(). It also injects the arrow presses itself with xi.input.inject, so
the arrow onset, the key-down, the key-up, the frame where the game resolved the
press, and the arrow end all share xi.clock (host CLOCK_MONOTONIC, seconds).

Guest addresses live in PINS, keyed by the pinned reference commit and game build.
Code bytes at three recorded addresses must match before install; a different
build fails closed. Kuluu code must not use these addresses.

  reference_fishing_arrow_clock.py --port P fight --out evidence.json [--plan n,c200,w500]
      [--enter-after-zero-ms 1000 | --enter-after-hook-ms 3000]
  reference_fishing_arrow_clock.py --port P install --plan n,c200 | read --out raw.json | remove
  reference_fishing_arrow_clock.py summarize raw.json

`fight` casts `/fish` (retrying until s2c 0x115 arrives), records until the fight
ends (c2s 0x110 mode 3 or 4) or a timeout, removes the listener, and writes the
evidence JSON. Plan entries apply to arrows in order and repeat: `n` sends no
press, `cMS` the correct key and `wMS` the wrong key MS ms after the onset frame.
Without an --enter-after option the tool never presses Enter and a fight ends at the server timeout (status 62).
Time resolution is one frame (33 ms at 30 FPS).
"""
import argparse
import json
import platform
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control, clock_offset  # noqa: E402
from reference_readback import resolve_reference_root  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
TAP = "kuluu_fish_arrow_clock"

# Locators read from generated/FFXiMain.unpacked.dll (SHA-256 9ffe724c...) at the pin:
# the per-frame fight scorer 0x10089850. The evidence record repeats them.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "fight_ptr": 0x10489098,  # pointer to the fight record
        "phase": 0x10489078,  # int32: -1 finish, 0 init, 1 wait for arrow, 2 arrow shown
        "window": 0x1048907C,  # int32: arrow accumulator in phase 1, window ticks left in phase 2
        "golden_ptr": 0x10489094,  # pointer; +4 is nonzero for a golden arrow
        "timing_ptr": 0x10457AAC,  # pointer; +0x28 float is the game ticks of this frame
        "rec_max": 0x0,
        "rec_current": 0x4,
        "rec_dir": 0x30,
        "golden_flag": 0x4,
        "timing_ticks": 0x28,
        # Code bytes that must match before any install: address, two little-endian words.
        "signatures": (
            (0x10089850, 0x489098A1, 0x08EC8310),  # mov eax, [fight_ptr]
            (0x10089886, 0x90780D8B, 0x418D1048),  # mov ecx, [phase]
            (0x10089F40, 0x489094A1, 0x74C08510),  # mov eax, [golden_ptr]
        ),
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]

# Plan keys must be names that xi.input.code knows.
ALLOWED_KEYS = {"numpad4", "numpad6", "left", "right"}
FORBIDDEN = ("write_", "alloc", "ffi.", "os.", "io.", "require", "loadstring", "dofile")

INSTALL = r"""
local T = rawget(_G, '@TAP@')
if T and T.remove then T.remove() end
local m, inp, clk = xi.memory, xi.input, xi.clock
local sig = {}
for i, s in ipairs({ @SIGS@ }) do
  sig[i] = { m.read_uint32(s[1]), m.read_uint32(s[1] + 4) }
  if sig[i][1] ~= s[2] or sig[i][2] ~= s[3] then return { installed = false, sig = sig } end
end
T = { ring = {}, n = 0, frame = 0, max = 20000, arrow = 0, plan = @PLAN@, hold = @HOLD@,
      keys = { [0] = inp.code('@KEY0@'), [1] = inp.code('@KEY1@') },
      ez = @ENTERZERO@, eh = @ENTERHOOK@, enter_done = false }
_G['@TAP@'] = T
local function stamp() return string.format('%.6f', clk()) end
local function push(r)
  T.n = T.n + 1
  r.seq = T.n
  r.f = T.frame
  T.ring[#T.ring + 1] = r
  if #T.ring > T.max then table.remove(T.ring, 1) end
end
local function sample()
  local s = { ph = m.read_int32(@PHASE@), win = m.read_int32(@WINDOW@), dir = -1, st = -1, mx = -1, gold = 0, tk = 0 }
  local p = m.read_uint32(@FIGHT@)
  if p ~= 0 then
    s.dir = m.read_int32(p + @DIR@)
    s.st = m.read_int32(p + @CUR@)
    s.mx = m.read_int32(p + @MAX@)
  end
  local g = m.read_uint32(@GOLDEN@)
  if g ~= 0 then s.gold = m.read_int32(g + @GFLAG@) end
  local tm = m.read_uint32(@TIMING@)
  if tm ~= 0 then s.tk = m.read_float(tm + @TICKS@) end
  return s
end
local function packet(dir, e)
  if not ((dir == 'in' and e.id == 0x115) or (dir == 'out' and e.id == 0x110)) then return end
  local d, h = e.data or '', {}
  for i = 1, math.min(#d, 32) do h[#h + 1] = string.format('%02x', d:byte(i)) end
  if dir == 'in' and e.id == 0x115 then T.hook_t = clk() end
  push({ k = 'pkt', t = stamp(), dir = dir, id = e.id, hex = table.concat(h) })
end
local function release(t)
  if T.down then
    inp.inject(T.down.dik, false)
    push({ k = 'up', t = t, dik = T.down.dik, a = T.down.a })
    T.down = nil
  end
end
T.last = sample()
push({ k = 's', t = stamp(), a = 0, ph = T.last.ph, win = T.last.win, dir = T.last.dir, st = T.last.st, mx = T.last.mx, gold = T.last.gold, tk = string.format('%.3f', T.last.tk) })
xi.events.on('packet_in', function(e) packet('in', e) end, '@TAP@.in')
pcall(xi.events.on, 'packet_out', function(e) packet('out', e) end, '@TAP@.out')
xi.events.on('frame', function()
  T.frame = T.frame + 1
  local s, L, now = sample(), T.last, clk()
  local t = string.format('%.6f', now)
  if s.ph == 2 and L.ph ~= 2 then
    T.arrow = T.arrow + 1
    T.onset = now
    T.act = T.plan[((T.arrow - 1) % #T.plan) + 1]
    T.fired = false
  end
  if s.ph ~= L.ph or s.st ~= L.st or s.dir ~= L.dir or s.gold ~= L.gold or (s.ph == 2 and s.win ~= L.win) then
    push({ k = 's', t = t, a = T.arrow, ph = s.ph, win = s.win, dir = s.dir, st = s.st, mx = s.mx, gold = s.gold, tk = string.format('%.3f', s.tk) })
  end
  if T.edown and now - T.edown >= 0.1 then
    inp.inject(0x1C, false)
    push({ k = 'enter_up', t = t })
    T.edown = nil
  end
  if not T.enter_done then
    if T.ez >= 0 and s.mx > 0 and s.st == 0 and not T.zero_t then T.zero_t = now end
    local by_zero = T.ez >= 0 and T.zero_t and now - T.zero_t >= T.ez
    local by_hook = T.eh >= 0 and T.hook_t and now - T.hook_t >= T.eh
    if by_zero or by_hook then
      inp.inject(0x1C, true)
      T.edown, T.enter_done = now, true
      push({ k = 'enter_down', t = t, why = by_zero and 'zero' or 'hook' })
    end
  end
  if T.down then
    if now - T.down.t0 >= T.hold then release(t) end
  elseif s.ph == 2 and T.act and not T.fired and T.act[1] ~= 'n' and (s.dir == 0 or s.dir == 1)
      and now - T.onset >= T.act[2] then
    local dik = T.act[1] == 'c' and T.keys[s.dir] or T.keys[1 - s.dir]
    inp.inject(dik, true)
    T.fired = true
    T.down = { dik = dik, t0 = now, a = T.arrow }
    push({ k = 'down', t = t, a = T.arrow, act = T.act[1], dik = dik, win = s.win, dir = s.dir })
  end
  T.last = s
end, '@TAP@.frame')
T.remove = function()
  release(stamp())
  pcall(xi.events.off, 'frame', '@TAP@.frame')
  pcall(xi.events.off, 'packet_in', '@TAP@.in')
  pcall(xi.events.off, 'packet_out', '@TAP@.out')
  _G['@TAP@'] = nil
end
return { installed = true, sig = sig, clock = stamp(), keys = { T.keys[0], T.keys[1] } }
"""

READ = r"""
local T = rawget(_G, '@TAP@')
if not T then return { installed = false } end
local out = { installed = true, clock = string.format('%.6f', xi.clock()), frame = T.frame, total = T.n, records = {} }
for _, r in ipairs(T.ring) do
  if r.seq > @SINCE@ and (@ALL@ or r.k == 'pkt') then out.records[#out.records + 1] = r end
end
return out
"""

REMOVE = "local T = rawget(_G, '@TAP@') if T then T.remove() end return { removed = T ~= nil }"

FISH = "xi.chat.run('/fish', 1) return { sent = true, clock = string.format('%.6f', xi.clock()) }"


class ArrowClockError(Exception):
    pass


def guard(code):
    """Refuse code that could write guest memory or reach the host outside xi.*."""
    for word in FORBIDDEN:
        if word in code:
            raise ArrowClockError(f"template contains forbidden text {word!r}")
    return code


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ArrowClockError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def parse_plan(text):
    """'n,c200,w500' -> [('n', 0), ('c', 200), ('w', 500)]."""
    plan = []
    for item in text.split(","):
        item = item.strip()
        mt = re.fullmatch(r"n|([cw])(\d{1,5})", item)
        if not mt:
            raise ArrowClockError(f"bad plan entry {item!r}; use n, cMS or wMS")
        plan.append(("n", 0) if item == "n" else (mt.group(1), int(mt.group(2))))
    if not plan:
        raise ArrowClockError("empty plan")
    return plan


def lua_plan(plan):
    return "{" + ",".join(f"{{'{k}',{ms / 1000:.3f}}}" for k, ms in plan) + "}"


def enter_lua(ms):
    return "-1" if ms is None else f"{ms / 1000:.3f}"


def build_install(pin, plan, hold_ms=150, keys=("numpad6", "numpad4"), enter_zero_ms=None, enter_hook_ms=None):
    """Enter (DIK 0x1C) once per install: `enter_zero_ms` after stamina reaches 0, or `enter_hook_ms` after s2c 0x115."""
    for ms in (enter_zero_ms, enter_hook_ms):
        if ms is not None and not 0 <= ms <= 60000:
            raise ArrowClockError(f"enter delay {ms} ms out of range 0-60000")
    for k in keys:
        if k not in ALLOWED_KEYS:
            raise ArrowClockError(f"key {k!r} not allowed; use one of {sorted(ALLOWED_KEYS)}")
    if not 40 <= hold_ms <= 1000:
        raise ArrowClockError(f"hold {hold_ms} ms out of range 40-1000")
    sigs = ", ".join(f"{{{a},{w0},{w1}}}" for a, w0, w1 in pin["signatures"])
    subs = {
        "@TAP@": TAP,
        "@SIGS@": sigs,
        "@PLAN@": lua_plan(plan),
        "@HOLD@": f"{hold_ms / 1000:.3f}",
        "@ENTERZERO@": enter_lua(enter_zero_ms),
        "@ENTERHOOK@": enter_lua(enter_hook_ms),
        "@KEY0@": keys[0],
        "@KEY1@": keys[1],
        "@PHASE@": str(pin["phase"]),
        "@WINDOW@": str(pin["window"]),
        "@FIGHT@": str(pin["fight_ptr"]),
        "@DIR@": str(pin["rec_dir"]),
        "@CUR@": str(pin["rec_current"]),
        "@MAX@": str(pin["rec_max"]),
        "@GOLDEN@": str(pin["golden_ptr"]),
        "@GFLAG@": str(pin["golden_flag"]),
        "@TIMING@": str(pin["timing_ptr"]),
        "@TICKS@": str(pin["timing_ticks"]),
    }
    code = INSTALL
    for key, value in subs.items():
        code = code.replace(key, value)
    if "@" in code:
        raise ArrowClockError("unresolved template token")
    return guard(code)


def build_read(since=0, packets_only=False):
    return READ.replace("@TAP@", TAP).replace("@SINCE@", str(int(since))).replace(
        "@ALL@", "false" if packets_only else "true")


def check_signature(pin, sig):
    got = [[int(w) & 0xFFFFFFFF for w in pair] for pair in (sig or [])]
    want = [[w0, w1] for _, w0, w1 in pin["signatures"]]
    if got != want:
        raise ArrowClockError(f"code signature mismatch: got {got}, want {want}; this is not the recorded build")


def _f(x):
    return float(x) if x is not None else None


def packet_mode(rec):
    """c2s 0x110 mode byte, at data offset 14 as the w98 packet ring read it."""
    h = rec.get("hex", "")
    return int(h[28:30], 16) if len(h) >= 30 else None


def summarize(records):
    """Turn the raw ring into per-arrow onset, press, resolution and end times."""
    recs = sorted(records, key=lambda r: r["seq"])
    arrows, current, prev = [], None, None
    packets = []
    for r in recs:
        k = r["k"]
        t = _f(r.get("t"))
        if k == "pkt":
            p = {"t": t, "dir": r["dir"], "id": r["id"], "hex": r.get("hex", "")}
            if r["id"] == 0x110:
                p["mode"] = packet_mode(r)
            packets.append(p)
            continue
        if k == "s":
            if r["ph"] == 2 and (prev is None or prev["ph"] != 2):
                current = {
                    "arrow": r["a"], "onset_t": t, "onset_frame": r["f"], "dir": r["dir"],
                    "golden": bool(r.get("gold")), "window_ticks": r["win"],
                    "stamina_at_onset": r["st"], "frame_ticks": _f(r.get("tk")),
                    "press": None, "resolved": None, "end_t": None, "end_frame": None,
                }
                arrows.append(current)
            elif current and r["ph"] == 2 and r["win"] == 0 and current["resolved"] is None:
                # The scorer zeroes the window only when it scores a press; expiry ends the arrow at once.
                delta = r["st"] - prev["st"] if prev and prev["st"] >= 0 else None
                current["resolved"] = {
                    "t": t, "frame": r["f"], "stamina_delta": delta,
                    "outcome": None if delta is None else ("correct" if delta < 0 else "wrong" if delta > 0 else "zero"),
                }
            elif current and r["ph"] != 2 and prev and prev["ph"] == 2:
                current["end_t"], current["end_frame"] = t, r["f"]
                current = None
            prev = r
            continue
        arrow = next((a for a in arrows if a["arrow"] == r.get("a")), None)
        if arrow is None:
            continue
        if k == "down":
            arrow["press"] = {"act": r["act"], "dik": r["dik"], "down_t": t, "down_frame": r["f"],
                              "window_left_ticks": r["win"], "up_t": None}
        elif k == "up" and arrow["press"]:
            arrow["press"]["up_t"] = t
    for a in arrows:
        on, end, p, res = a["onset_t"], a["end_t"], a["press"], a["resolved"]
        a["shown_s"] = round(end - on, 4) if end is not None else None
        a["end_reason"] = "pressed" if res else ("expired" if end is not None else "open")
        if p:
            p["delay_s"] = round(p["down_t"] - on, 4)
            p["held_s"] = round(p["up_t"] - p["down_t"], 4) if p["up_t"] is not None else None
            if res:
                p["arrival_s"] = round(res["t"] - p["down_t"], 4)
                p["arrival_frames"] = res["frame"] - p["down_frame"]
            if p["act"] in ("c", "w") and res and res["outcome"] in ("correct", "wrong"):
                p["intended_matches_outcome"] = (p["act"] == "c") == (res["outcome"] == "correct")
    return {"arrows": arrows, "packets": packets}


def fight_over(packets):
    return any(p["dir"] == "out" and p["id"] == 0x110 and p.get("mode") in (3, 4) for p in packets)


def read_raw(ctl, since=0, packets_only=False):
    res = ctl.lua(build_read(since, packets_only))
    if isinstance(res, str):
        res = json.loads(res)
    if not res.get("installed"):
        raise ArrowClockError("listener not installed")
    res["records"] = list(res.get("records") or [])
    return res


def install(ctl, pin, plan, hold_ms, keys, enter=(None, None)):
    res = ctl.lua(build_install(pin, plan, hold_ms, keys, *enter))
    if isinstance(res, str):
        res = json.loads(res)
    check_signature(pin, res.get("sig"))
    if not res.get("installed"):
        raise ArrowClockError("install refused")
    return res


def run_fight(ctl, pin, plan, hold_ms, keys, attempts=6, hook_wait=45.0, fight_wait=45.0, after=2.0,
              poll=0.5, sleep=time.sleep, now=time.monotonic, enter=(None, None)):
    """Install, cast until 0x115, record until 0x110 mode 3/4 plus `after` seconds, then remove."""
    install(ctl, pin, plan, hold_ms, keys, enter)
    try:
        hooked_at = None
        for _ in range(attempts):
            # Ignore packets from earlier casts or fights: a stale c2s mode 4 would end every wait at once.
            since = read_raw(ctl, packets_only=True)["total"]
            ctl.lua(FISH)
            t0 = now()
            while now() - t0 < hook_wait:
                pk = summarize(read_raw(ctl, since, packets_only=True)["records"])["packets"]
                if any(p["dir"] == "in" and p["id"] == 0x115 for p in pk):
                    hooked_at = now()
                    break
                if any(p["dir"] == "out" and p.get("mode") == 4 for p in pk):
                    break  # released without a bite; cast again
                sleep(poll)
            if hooked_at is not None:
                break
            sleep(5.0)
        if hooked_at is None:
            raise ArrowClockError(f"no s2c 0x115 after {attempts} casts")
        ended = None
        while now() - hooked_at < fight_wait:
            pk = summarize(read_raw(ctl, since, packets_only=True)["records"])["packets"]
            if ended is None and fight_over(pk):
                ended = now()
            if ended is not None and now() - ended >= after:
                break
            sleep(poll)
        offset, err = clock_offset(ctl)
        raw = read_raw(ctl)
    finally:
        ctl.lua(REMOVE.replace("@TAP@", TAP))
    raw["clock_offset"] = {"xi_minus_monotonic_s": offset, "error_s": err}
    return raw


def read_stamp_commit(reference_root, port=None):
    """Commit stamped in the tree; no root means the tree of the reference listening on `port`."""
    stamp = Path(resolve_reference_root(reference_root, port)) / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
    return json.loads(stamp.read_text())["commit"]


def evidence(raw, pin, commit, game, plan, hold_ms, keys, scenario):
    s = summarize(raw["records"])
    arrows = s["arrows"]
    return {
        "identity": {
            "bead": "kuluu-next-dwfc.2.9",
            "tool": "scripts/reference_fishing_arrow_clock.py",
            "host": platform.node(),
            "reference": commit,
            "game": game,
            "clock": "xi.clock() host CLOCK_MONOTONIC seconds; every stamp below is on it",
            "locators": {k: (hex(v) if isinstance(v, int) else [[hex(x) for x in s] for s in v])
                         for k, v in pin.items()},
            "plan": [f"{k}{ms if k != 'n' else ''}" for k, ms in plan],
            "hold_ms": hold_ms,
            "dir_keys": {"0": keys[0], "1": keys[1]},
            "scenario": scenario,
            "clock_offset": raw.get("clock_offset"),
        },
        "rules": {
            "onset": "first frame with phase 2",
            "end": "first frame with phase not 2",
            "press_down": "frame where the listener called xi.input.inject(key, true)",
            "resolved": "first phase-2 frame with window 0 (the scorer zeroes it only when it scores a press)",
            "resolution": "one frame",
        },
        "arrows": arrows,
        "packets": s["packets"],
        "counts": {
            "arrows": len(arrows),
            "pressed": sum(1 for a in arrows if a["press"]),
            "resolved": sum(1 for a in arrows if a["resolved"]),
            "expired": sum(1 for a in arrows if a["end_reason"] == "expired"),
        },
        "raw_records": raw["records"],
    }


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, help="control port of a reference you own")
    ap.add_argument("--reference-root", default=None)
    ap.add_argument("--game-build", default="30261102_0")
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("fight", "install"):
        p = sub.add_parser(name)
        p.add_argument("--plan", default="n,c150,w300,n,c600,w900,c1200,n,w150,c450")
        p.add_argument("--hold-ms", type=int, default=150)
        p.add_argument("--enter-after-zero-ms", type=int, help="press Enter this long after stamina reaches 0 (catch attempt)")
        p.add_argument("--enter-after-hook-ms", type=int, help="press Enter this long after s2c 0x115 (early Enter ends the fight as a line break, 60)")
        p.add_argument("--dir-keys", default="numpad6,numpad4", help="key for direction 0, then direction 1")
        if name == "fight":
            p.add_argument("--out", required=True)
            p.add_argument("--scenario", default="")
            p.add_argument("--attempts", type=int, default=6)
    p = sub.add_parser("read")
    p.add_argument("--out")
    sub.add_parser("remove")
    p = sub.add_parser("summarize")
    p.add_argument("raw")
    args = ap.parse_args(argv)
    try:
        if args.cmd == "summarize":
            raw = json.loads(Path(args.raw).read_text())
            print(json.dumps(summarize(raw.get("records") or raw.get("raw_records")), indent=1))
            return 0
        if args.port is None:
            raise ArrowClockError("--port is required")
        commit = read_stamp_commit(args.reference_root, args.port)
        pin = lookup_pin(commit, args.game_build)
        ctl = Control(args.port)
        if args.cmd in ("fight", "install"):
            plan = parse_plan(args.plan)
            keys = tuple(args.dir_keys.split(","))
            if len(keys) != 2:
                raise ArrowClockError("--dir-keys takes two keys")
            enter = (args.enter_after_zero_ms, args.enter_after_hook_ms)
            if args.cmd == "install":
                print(json.dumps(install(ctl, pin, plan, args.hold_ms, keys, enter)))
                return 0
            raw = run_fight(ctl, pin, plan, args.hold_ms, keys, attempts=args.attempts, enter=enter)
            doc = evidence(raw, pin, commit, args.game_build, plan, args.hold_ms, keys, args.scenario)
            Path(args.out).write_text(json.dumps(doc, indent=1) + "\n")
            print(json.dumps({"out": args.out, "counts": doc["counts"]}))
        elif args.cmd == "read":
            text = json.dumps(read_raw(ctl), indent=1)
            if args.out:
                Path(args.out).write_text(text + "\n")
            else:
                print(text)
        else:
            print(json.dumps(ctl.lua(REMOVE.replace("@TAP@", TAP))))
    except (ArrowClockError, OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"reference_fishing_arrow_clock: {err}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
