#!/usr/bin/env python3
"""Read Config option values and the model-pass counter from an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only
xi.memory.read_uint32 and xi.memory.read_int32. Guest addresses live in PINS
below, keyed by the pinned reference commit and the game build. A different
pin, or code bytes that differ from the recorded signature, fails closed.

Usage:
  python3 scripts/reference_readback.py --port PORT --option 0x3c --option 0x3e --models
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# Addresses observed on the running game (kuluu-next-1tch, survey-485f-w37).
# The generated C tree describes a different layout, so they are not taken from it.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "config_singleton": 0x10663884,  # pointer to the config object; +4 holds the entry array
        "entry_stride": 44,
        "entry_value": 8,
        "model_counter": 0x1048B500,
        "model_limit": 0x1048B504,
        # Code bytes that must match before any read: address, two little-endian words.
        "signature": (0x10082D70, 0xC73C6A56, 0x48B50005),
    },
}

FORBIDDEN = ("write_", "alloc", "ffi.cast", "ffi.", "os.", "io.", "require", "load")

TEMPLATE = """
local m = xi.memory
local out = { sig = { m.read_uint32(@SIG_ADDR@), m.read_uint32(@SIG_ADDR@ + 4) }, options = {} }
local base = m.read_uint32(m.read_uint32(@SINGLETON@) + 4)
for _, n in ipairs({ @OPTIONS@ }) do
  out.options[tostring(n)] = m.read_int32(base + @STRIDE@ * n + @VALUE@)
end
out.counter = m.read_int32(@COUNTER@)
out.limit = m.read_int32(@LIMIT@)
return out
"""


class ReadbackError(Exception):
    pass


def guard(code):
    """Refuse templates that could write or reach outside xi.memory reads."""
    for word in FORBIDDEN:
        if word in code:
            raise ReadbackError(f"template contains forbidden text {word!r}")
    return code


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def build_code(pin, options):
    for n in options:
        if not isinstance(n, int) or not 0 <= n < 0x400:
            raise ReadbackError(f"option number out of range: {n!r}")
    sig_addr, _, _ = pin["signature"]
    subs = {
        "@SIG_ADDR@": str(sig_addr),
        "@SINGLETON@": str(pin["config_singleton"]),
        "@OPTIONS@": ", ".join(str(n) for n in options),
        "@STRIDE@": str(pin["entry_stride"]),
        "@VALUE@": str(pin["entry_value"]),
        "@COUNTER@": str(pin["model_counter"]),
        "@LIMIT@": str(pin["model_limit"]),
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, value)
    return guard(code)


def check_signature(pin, sig):
    _, w0, w1 = pin["signature"]
    got = [int(x) & 0xFFFFFFFF for x in sig]
    if got != [w0, w1]:
        raise ReadbackError(
            f"code signature mismatch at {pin['signature'][0]:#x}: got {got[0]:#x} {got[1]:#x}; "
            "this is not the recorded build"
        )


def read_stamp_commit(reference_root):
    stamp = Path(reference_root) / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
    return json.loads(stamp.read_text())["commit"]


def readback(ctl, pin, options, models=True):
    code = build_code(pin, options)
    res = ctl.lua(code)
    if isinstance(res, str):
        res = json.loads(res)
    check_signature(pin, res["sig"])
    out = {"options": {f"{int(k):#x}": v for k, v in res["options"].items()}}
    if models:
        out["models"] = {"counter": res["counter"], "limit": res["limit"]}
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--option", action="append", default=[], help="option number, for example 0x3c")
    ap.add_argument("--models", action="store_true", help="also print the model-pass counter and limit")
    ap.add_argument("--reference-root", default=str(REPO / "reference/xi-on-anything"))
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    args = ap.parse_args(argv)
    try:
        commit = read_stamp_commit(args.reference_root)
        pin = lookup_pin(commit, args.game_build)
        options = [int(x, 0) for x in args.option]
        result = readback(Control(args.port), pin, options, models=args.models)
    except (ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_readback: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
