#!/usr/bin/env python3
"""Read spell and ability recast timers from an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only xi.memory reads.
Guest addresses live in PINS, keyed by the pinned reference commit and the game build. A different
pin, or code bytes that differ from the recorded signature, fails closed.

Layout evidence (reference/xi-on-anything, pin 4cb22de; paths are tracked files in that submodule):
the addon game layer host/addons/game.c names two byte patterns that resolve the tables, and
documents the layouts: spell recasts are int16[1025] indexed by spell id, ability recasts are
abilityrecast_t[31] (8 bytes each, recast group id at +3) followed by u32 timers[31] at +0xF8.
Both timer arrays count 1/60 s ticks (host/addons/game.h). That layer lists addresses for an
older image, so the addresses here come from scanning the pinned build's unpacked image
(game 30261102_0) for those two patterns. Each pattern has one match.

The layout is unchecked live. Uncertain: whether a spell counter and an ability timer are the
remaining time at the instant of the read, and the group id of slots beyond the ones in use.

Usage:
  python3 scripts/reference_recast.py --port PORT
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402
from reference_readback import ReadbackError, guard, read_stamp_commit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
TICKS_PER_SECOND = 60

PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "spell_table": 0x10668398,
        "spell_count": 1025,
        "ability_table": 0x10668078,
        "ability_slots": 31,
        "ability_stride": 8,
        "ability_group": 3,  # u8 recast group id inside one abilityrecast_t
        "ability_timers": 0xF8,  # u32 timers[31] follow the 31 records
        # Code words that must match before any read: (address, little-endian word). The table
        # addresses are the immediates of the two instructions that load them.
        "signature": (
            (0x10225D2B, 0xE9244189),
            (0x10225D44, 0x10668078),
            (0x1022C8A0 + 2, 0x10668398),
            (0x1022C8A0 + 4, 0x83661066),
        ),
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]

TEMPLATE = """
local m = xi.memory
local out = { sig = {}, spells = {}, abilities = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
local ok, err = pcall(function()
  for id = 0, @SPELLS@ - 1 do
    local t = m.read_int16(@STABLE@ + id * 2)
    if t > 0 then out.spells[#out.spells + 1] = { id = id, ticks = t } end
  end
  for slot = 0, @SLOTS@ - 1 do
    local t = m.read_uint32(@ATABLE@ + @TIMERS@ + slot * 4)
    if t > 0 then
      out.abilities[#out.abilities + 1] = { slot = slot, ticks = t,
        id = m.read_uint8(@ATABLE@ + slot * @STRIDE@ + @GROUP@) }
    end
  end
end)
if not ok then out.error = tostring(err) end
return out
"""


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no recast layout for reference {commit[:7]} game {game}; known: {known}")
    return pin


def build_code(pin):
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in pin["signature"]),
        "@SPELLS@": pin["spell_count"], "@STABLE@": pin["spell_table"],
        "@SLOTS@": pin["ability_slots"], "@ATABLE@": pin["ability_table"],
        "@TIMERS@": pin["ability_timers"], "@STRIDE@": pin["ability_stride"],
        "@GROUP@": pin["ability_group"],
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def check_signature(pin, sig):
    expected = [word for _, word in pin["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        raise ReadbackError(
            f"code signature mismatch at {pin['signature'][0][0]:#x}: got {[hex(g) for g in got]}; "
            "this is not the recorded build"
        )


def seconds(ticks):
    """Whole seconds still to wait, rounded up, so a running timer never reads as zero."""
    return -(-int(ticks) // TICKS_PER_SECOND)


def recasts_of(reply, pin):
    """Normalised timers from one template reply: running timers only, sorted by id.

    Raises ReadbackError on a bad reply. An ability slot that shares a group id with another
    keeps the longer timer.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected recast reply: {reply!r}"[:200])
    check_signature(pin, reply["sig"])
    if reply.get("error"):
        raise ReadbackError(f"recast walk failed: {reply['error']}")
    spells = {row["id"]: seconds(row["ticks"]) for row in reply.get("spells") or []}
    abilities = {}
    for row in reply.get("abilities") or []:
        abilities[row["id"]] = max(abilities.get(row["id"], 0), seconds(row["ticks"]))
    return {
        "spells": [{"id": i, "remaining_seconds": s} for i, s in sorted(spells.items())],
        "abilities": [{"id": i, "remaining_seconds": s} for i, s in sorted(abilities.items())],
    }


def read_recasts(ctl, pin):
    reply = ctl.lua(build_code(pin))
    return recasts_of(reply, pin)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--reference-root", default=None,
                    help="default: tree of the reference listening on --port, else reference/baseline.json")
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    args = ap.parse_args(argv)
    try:
        commit = read_stamp_commit(args.reference_root, args.port)
        result = read_recasts(Control(args.port), lookup_pin(commit, args.game_build))
    except (ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_recast: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
