#!/usr/bin/env python3
"""Wait for a zone change on proof of arrival instead of a fixed sleep.

Kuluu logs ARRIVED when it tells the server that the arrival is ready. The reference publishes no state that
shows when it takes input again, so its side keeps a floor in seconds from the send.

No wait here is longer than the fixed wait it replaces, unless the client is not yet in the zone by then.
"""
import time

# kuluu/src/view_native/zone_transition.rs
ARRIVED = "zone-in: reported the arrival ready to the session"
# Seconds after ARRIVED before the next GM line. Unmeasured; the live check of kuluu-next-f6s0.76.1 decides it.
ARRIVED_MARGIN = 3.0
# Seconds after the send in which the reference can drop input. In three zone changes on a loaded Mac mini it
# accepted its first chat line and key 5 to 6 s after the send (2026-12-29); the rest is margin.
REFERENCE_FLOOR = 10.0


def in_zone(state, zone):
    """True when a `world_input` reply shows the player in `zone` and taking input."""
    session = state.get("session") or {}
    return state.get("zone_id") == zone and state.get("input_mode") is not None and session.get("status") == "in_zone"


def wait(zone, sent, fixed, state=None, read_log=None, reference=False, margin=ARRIVED_MARGIN,
         floor=REFERENCE_FLOOR, timeout=60.0, clock=time.monotonic, sleep=time.sleep):
    """Return the seconds after `sent` at which the next line can go to the clients.

    `fixed` is the sleep this wait replaces. `state` reads Kuluu `world_input` (None without a Kuluu side).
    `read_log` returns the Kuluu log written since the send. A move inside one zone logs no arrival and
    takes the whole `fixed` wait. Raise TimeoutError when Kuluu is not in `zone` after `fixed` + `timeout`.
    """
    arrived = None
    while True:
        now = clock()
        if state and arrived is None and read_log and ARRIVED in read_log():
            arrived = now
        kuluu_ready = state is None or (
            (now >= sent + fixed or (arrived is not None and now >= arrived + margin)) and in_zone(state(), zone))
        reference_ready = not reference or now >= sent + min(floor, fixed)
        # With no Kuluu side nothing proves arrival, so the fixed wait stands.
        if state is None and now < sent + fixed:
            kuluu_ready = False
        if kuluu_ready and reference_ready:
            return now - sent
        if now >= sent + fixed + timeout:
            raise TimeoutError(f"Kuluu did not reach zone {zone} in {fixed + timeout:g}s")
        sleep(0.25)


def wait_until(ready, cap, clock=time.monotonic, sleep=time.sleep):
    """Poll `ready` for at most `cap` seconds; True when it held."""
    end = clock() + cap
    while not ready():
        if clock() >= end:
            return False
        sleep(0.25)
    return True
