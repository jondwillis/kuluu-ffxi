#!/usr/bin/env python3
"""Target a loaded NPC on an owned reference and read the Target window back (kuluu-next-0unk).

The control `target` command works with the entity's real target index (the 0x00E spawn
packet's UniqueNo low bits, as `entities` lists it) once that entity has a rendered actor.
Its own `state().target` readback reads the wrong structure on this build and stays at the
sentinel 3887118678, so this tool reads the Target window instead: xi.game.target_window
Name and ServerId, which match what the window draws.

Usage:
  python3 scripts/reference_target.py --port PORT --name Ceraule
  python3 scripts/reference_target.py --port PORT --index 129 --wait 20
  python3 scripts/reference_target.py --port PORT --read
"""
import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402

MAX_INDEX = 0x900
TRIES = 15  # frames/2 to wait for the window to fill

FIND = """
local g, want = xi.game, @NAME@
local r = {}
for i = 0, @MAX@ - 1 do
  local n = g.entity(i, 'Name')
  if n and n ~= '' and n == want then r[#r + 1] = { index = i, id = g.entity(i, 'ServerId') } end
end
return r
"""

SET = """
local g = xi.game
local called = g.set_target_index(@INDEX@)
for _ = 1, @TRIES@ do
  coroutine.sleepf(2)
  local name = g.target_window('Name')
  if name and name ~= '' then break end
end
return { called = called, name = g.target_window('Name'), id = g.target_window('ServerId'),
         hpp = g.target_window('HPPercent') }
"""

FIND_ID = """
local g = xi.game
for i = 0, @MAX@ - 1 do
  if g.entity(i, 'ServerId') == @ID@ then return { index = i } end
end
return {}
"""

READ = """
local g = xi.game
return { name = g.target_window('Name'), id = g.target_window('ServerId'), hpp = g.target_window('HPPercent') }
"""


def lua_string(text):
    return json.dumps(text)


def find_code(name):
    return FIND.replace("@NAME@", lua_string(name)).replace("@MAX@", str(MAX_INDEX))


def find_id_code(server_id):
    if not isinstance(server_id, int) or not 0 < server_id <= 0xFFFFFFFF:
        raise ValueError("server id out of range")
    return FIND_ID.replace("@ID@", str(server_id)).replace("@MAX@", str(MAX_INDEX))


def set_code(index):
    if not isinstance(index, int) or not 0 <= index < MAX_INDEX:
        raise ValueError("target index out of range")
    return SET.replace("@INDEX@", str(index)).replace("@TRIES@", str(TRIES))


def select(ctl, name=None, index=None, wait=0.0, pause=0.5):
    """Return the Target window readback after targeting a named or indexed entity.

    `called` is false while the entity has no rendered actor. `wait` retries that case for
    that many seconds, because an NPC's actor can appear a while after a position change.
    """
    deadline = time.monotonic() + wait
    while True:
        idx = index
        if idx is None:
            hits = ctl.lua(find_code(name)) or []
            if len(hits) > 1:
                raise LookupError(f"{len(hits)} loaded entities named {name!r}; pass --index")
            idx = hits[0]["index"] if hits else None
        result = ctl.lua(set_code(idx)) if idx is not None else {}
        result = result or {}
        result["index"] = idx
        if result.get("called") or time.monotonic() >= deadline:
            return result
        time.sleep(pause)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--wait", type=float, default=0.0, help="seconds to retry until the entity has an actor")
    group = ap.add_mutually_exclusive_group(required=True)
    group.add_argument("--name")
    group.add_argument("--index", type=int)
    group.add_argument("--read", action="store_true", help="read the Target window only")
    args = ap.parse_args(argv)
    ctl = Control(args.port)
    try:
        out = ctl.lua(READ) if args.read else select(ctl, args.name, args.index, args.wait)
    except (LookupError, ValueError) as exc:
        print(exc, file=sys.stderr)
        return 1
    print(json.dumps(out))
    return 0 if args.read or out.get("called") else 2


if __name__ == "__main__":
    sys.exit(main())
