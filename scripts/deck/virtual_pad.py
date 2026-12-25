#!/usr/bin/env python3
"""A virtual gamepad on the Steam Deck, driven by a token list.

Runs on the Deck (python-evdev and write access to /dev/uinput, both present for the
desktop user on SteamOS). `scripts/deck.py pad` streams this file over ssh, so nothing
is installed there. The pad exists only while the process runs.

Tokens:
  a b x y lb rb select start guide l3 r3   press and release a button
  up down left right                       press and release a d-pad direction
  wait:SECONDS                             pause
  hold:TOKEN:SECONDS                       hold a button or direction
"""

import argparse
import sys
import time

# Linux input event codes (include/uapi/linux/input-event-codes.h).
EV_KEY, EV_ABS = 0x01, 0x03
ABS_X, ABS_Y, ABS_Z, ABS_RX, ABS_RY, ABS_RZ, ABS_HAT0X, ABS_HAT0Y = 0, 1, 2, 3, 4, 5, 16, 17
BUTTONS = {
    "a": 0x130, "b": 0x131, "x": 0x133, "y": 0x134, "lb": 0x136, "rb": 0x137,
    "select": 0x13A, "start": 0x13B, "guide": 0x13C, "l3": 0x13D, "r3": 0x13E,
}
DIRECTIONS = {
    "up": (ABS_HAT0Y, -1), "down": (ABS_HAT0Y, 1),
    "left": (ABS_HAT0X, -1), "right": (ABS_HAT0X, 1),
}
PRESS_SECONDS = 0.1
GAP_SECONDS = 0.4


def parse(tokens):
    """[(kind, code, value, seconds)] with kind "wait", "key", or "abs"."""
    steps = []
    for token in tokens:
        parts = token.lower().split(":")
        seconds = PRESS_SECONDS
        if parts[0] == "wait" and len(parts) == 2:
            steps.append(("wait", None, None, float(parts[1])))
            continue
        if parts[0] == "hold" and len(parts) == 3:
            name, seconds = parts[1], float(parts[2])
        elif len(parts) == 1:
            name = parts[0]
        else:
            raise ValueError(f"unknown token: {token}")
        if name in BUTTONS:
            steps.append(("key", BUTTONS[name], 1, seconds))
        elif name in DIRECTIONS:
            code, value = DIRECTIONS[name]
            steps.append(("abs", code, value, seconds))
        else:
            raise ValueError(f"unknown token: {token}")
    return steps


def play(device, steps, sleep=time.sleep, say=print):
    for kind, code, value, seconds in steps:
        if kind == "wait":
            sleep(seconds)
            continue
        event = EV_KEY if kind == "key" else EV_ABS
        device.write(event, code, value)
        device.syn()
        sleep(seconds)
        device.write(event, code, 0)
        device.syn()
        say(f"{time.strftime('%H:%M:%S', time.gmtime())}Z sent {kind} {code:#x} {value}")
        sleep(GAP_SECONDS)


def open_pad():
    import evdev

    stick = evdev.AbsInfo(value=0, min=-32768, max=32767, fuzz=16, flat=128, resolution=0)
    trigger = evdev.AbsInfo(value=0, min=0, max=255, fuzz=0, flat=0, resolution=0)
    hat = evdev.AbsInfo(value=0, min=-1, max=1, fuzz=0, flat=0, resolution=0)
    capabilities = {
        EV_KEY: list(BUTTONS.values()),
        EV_ABS: [(axis, stick) for axis in (ABS_X, ABS_Y, ABS_RX, ABS_RY)]
        + [(ABS_Z, trigger), (ABS_RZ, trigger), (ABS_HAT0X, hat), (ABS_HAT0Y, hat)],
    }
    # A wired Xbox 360 pad's ids, so SDL, gilrs, and Steam Input map the buttons.
    return evdev.UInput(capabilities, name="Kuluu virtual pad", vendor=0x045E, product=0x028E,
                        version=0x0110, bustype=0x03)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tokens", nargs="+")
    ap.add_argument("--settle", type=float, default=3.0,
                    help="seconds after the pad appears before the first token (default 3)")
    args = ap.parse_args()
    try:
        steps = parse(args.tokens)
    except ValueError as error:
        sys.exit(f"virtual_pad: {error}")
    with open_pad() as device:
        print(f"virtual_pad: created {device.device.path if device.device else 'device'}", flush=True)
        time.sleep(args.settle)
        play(device, steps, say=lambda line: print(line, flush=True))
        time.sleep(1.0)


if __name__ == "__main__":
    main()
