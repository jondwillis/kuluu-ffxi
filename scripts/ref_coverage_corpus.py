#!/usr/bin/env python3
"""Emit the fixed reference coverage replay corpus as pair_drive.py script steps.

Bead kuluu-next-f6s0.69. The corpus drives the reference only, from a fresh login on an
ephemeral local server. See docs/ref-coverage.md, section Replay corpus, for the run order.

    python3 scripts/ref_coverage_corpus.py > build/<actor>/corpus.jsonl
    python3 scripts/pair_drive.py --side ref --ref-port PORT script build/<actor>/corpus.jsonl

`--digest` prints the sha1 of the emitted steps, to compare corpus versions between builds.
"""
from __future__ import annotations

import argparse
import hashlib
import json

HOLD_MOB = "!exec local m=GetMobByID(17187262);m:setMobMod(xi.mobMod.NO_MOVE,1);m:setMobMod(xi.mobMod.NO_DESPAWN,1)"
KILL_MOB = "!exec GetMobByID(17187262):setHP(0)"
PAGE1_ROWS = 12
# The second page ends with Shut Down and Log Out. The corpus logs out last.
PAGE2_ROWS = 10


def step(do: str, **kw) -> dict:
    return {"do": do, **kw}


def sweep(rows: int) -> list[dict]:
    """Open each row of the open menu page, close it, and move down one row."""
    out = []
    for i in range(rows):
        out += [
            step("key", keys=["enter"]),
            step("sleep", s=1.5),
            step("state", path="menu"),
            step("key", keys=["escape"]),
            step("sleep", s=1.0),
            step("key", keys=["down"]),
            step("sleep", s=0.4),
        ]
    return out


def say(line: str, settle: float = 1.0) -> dict:
    return step("slash", line=line, timeout=6, settle=settle)


def gm(line: str, pause: float = 2.0) -> list[dict]:
    assert len(line.encode()) <= 129, line
    return [step("chat", line=line), step("sleep", s=pause)]


def corpus() -> list[dict]:
    out = [
        step("note", text="login and zone-in are the launch itself: run-reference.py --coverage"),
        step("state", path="zone"),
        step("sleep", s=3),
        # Main menu, page 1 (Status .. Map), then page 2 (Missions .. Communication).
        # The cursor is shared by both pages and starts on row 0 after a fresh login.
        step("key", keys=["menu"]),
        step("sleep", s=1.5),
        *sweep(PAGE1_ROWS),
        step("key", keys=["right"]),
        step("sleep", s=1.0),
        *sweep(PAGE2_ROWS),
        step("key", keys=["escape", "escape", "escape"], gap=0.5),
        step("sleep", s=1.0),
        # Chat channels, informational commands, emotes and a self-cast spell.
        say("/help"),
        say("/sh coverage corpus"),
        say("/s coverage corpus"),
        say("/y coverage corpus"),
        say("/p coverage corpus"),
        say("/t Shadecheck coverage corpus"),
        say("/check <me>"),
        say("/wave"),
        say("/bow"),
        say("/sit"),
        say("/sit off"),
        say("/heal on"),
        say("/heal off"),
        say("/ma Cure <me>", settle=6.0),
        step("sleep", s=5),
        # NPC talk that opens a menu: Zurim, the Norg vendor, after a zone change.
        *gm("!pos 20.5 -0.23 23.41 252"),
        step("sleep", s=20),
        step("state", path="zone"),
        say("/targetnpc"),
        step("key", keys=["enter"]),
        step("sleep", s=4),
        step("state", path="menu"),
        step("key", keys=["enter"]),
        step("sleep", s=3),
        step("key", keys=["escape", "escape", "escape", "escape"], gap=0.7),
        step("sleep", s=2),
        # Zone change, then a held mob: target, engage, kill, disengage.
        *gm("!pos 147 -49.7 116 100"),
        step("sleep", s=20),
        step("state", path="zone"),
        *gm("!spawnmob 17187262", pause=3.0),
        *gm("!mobhere 17187262", pause=3.0),
        *gm(HOLD_MOB),
        say("/targetnpc"),
        step("sleep", s=1),
        say("/attack <t>"),
        step("sleep", s=6),
        step("state", path="target"),
        step("key", keys=["enter"]),
        step("sleep", s=2),
        step("key", keys=["escape"]),
        step("sleep", s=1),
        *gm(KILL_MOB),
        step("sleep", s=6),
        say("/attack off"),
        *gm("!despawnmob 17187262"),
        # A second zone change.
        *gm("!pos 0 0 0 230"),
        step("sleep", s=20),
        step("state", path="zone"),
        # Logout: the client returns to the title flow, then the caller stops it.
        say("/logout", settle=2.0),
        step("sleep", s=40),
        step("state", path="login_status"),
    ]
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--digest", action="store_true", help="print the sha1 of the steps")
    args = ap.parse_args()
    lines = [json.dumps(s, separators=(",", ":")) for s in corpus()]
    text = "\n".join(lines) + "\n"
    if args.digest:
        print(hashlib.sha1(text.encode()).hexdigest())
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
