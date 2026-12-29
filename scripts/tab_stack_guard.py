#!/usr/bin/env python3
"""Refuse a Tab to the reference while two other actors stand on one spot (kuluu-next-zfiw).

The reference host keeps x87 results at double precision, so two actors with one position can each
sort left of the other. The Tab walk then never ends and the game thread stops answering.
The check reads positions just before the key: an actor that arrives later is not covered.
"""
import os

CYCLE_KEYS = {"tab", "numpad0"}
RADIUS = 60.0  # the walk takes actors within 50 yalms of the camera eye; the list measures from the player
LIMIT = 1000
SAME_SPOT = 0.01  # yalms per axis; the control reply rounds, so exact equality would miss pairs
OVERRIDE = "KULUU_TAB_STACK_OK"


class StackedActors(RuntimeError):
    pass


def cycles_target(name):
    return str(name).lower().split("+")[-1] in CYCLE_KEYS


def stacked_pair(rows, own_id):
    """The first two actors, other than the player, on one spot, or None."""
    placed = [r for r in rows if r.get("position") and r.get("id") != own_id]
    for i, a in enumerate(placed):
        for b in placed[i + 1:]:
            if all(abs(a["position"][k] - b["position"][k]) <= SAME_SPOT for k in "xyz"):
                return a, b
    return None


def check(call, names):
    """Raise StackedActors when `names` holds a target-cycle key and a stacked pair is loaded.
    `call(cmd, args)` sends one control request."""
    if os.environ.get(OVERRIDE) == "1" or not any(cycles_target(n) for n in names):
        return
    state = call("state", {})
    own = ((state if isinstance(state, dict) else {}).get("player") or {}).get("id")
    if own is None:
        return
    rows = call("entities", {"radius": RADIUS, "limit": LIMIT})
    pair = stacked_pair(rows, own) if isinstance(rows, list) else None
    if pair:
        who = " and ".join(f"{r.get('name')} ({r.get('id')})" for r in pair)
        raise StackedActors(f"Tab not sent: {who} stand on one spot, which can hang the reference (kuluu-next-zfiw). "
                            f"Move one at least 1 yalm, or set {OVERRIDE}=1 if one of them cannot be targeted")
