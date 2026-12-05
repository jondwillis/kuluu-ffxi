#!/usr/bin/env python3
"""Record which actor models an instrumented reference submits in each frame.

The reference must be built with scripts/reference-patches/model-draws.patch. The
patch adds the Lua table xi.models to the control port. It records every call
from the game's actor draw routine into its model render routine for a few
whole frames. Each call carries:

- the call site: "budget" (counted against Character Models Displayed),
  "exempt" (drawn without the limit test, still counted) or "other";
- the model counter and limit at the call;
- the primitive count the render routine stored for the model. 0 means its cull
  test dropped the model; more than 0 means it submitted geometry;
- the entity map entry whose actor pointer is the call's actor.

This tool checks the code bytes, arms a capture, waits for it, and classifies
each call (CLASS_RULE below). It can also read Config options 0x3c (Character
Models Displayed) and 0x3e (Clipping Plane) through reference_readback.py.

It writes no guest memory. Arming installs the patch's hook for the captured
frames only; the hook removes itself when the capture ends.

Usage:
  python3 scripts/reference_model_draws.py --port PORT --reference-root CLONE --frames 4
  python3 scripts/reference_model_draws.py --port PORT --reference-root CLONE --option 0x3c --option 0x3e
"""
import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_readback as rb  # noqa: E402
from reference_packet_tap import Control  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# The pinned reference the patch applies to; reference_readback's option table is keyed by it.
BASE_PIN = "4cb22de1a9997df324e0b25e77bd2eda1dac0ef2"

# Commits known to be BASE_PIN plus model-draws.patch. A build from another commit is accepted
# only when its host reports these addresses and the code bytes match; its commit is recorded.
PATCH_COMMITS = {
    "4b0789eecb3799dd5a8123d2db2957de50616167": "model-draws.patch at 4cb22de (/Volumes/Kuluu/src/xi-ref-modeldraw)",
}

# From a static reading of the pinned unpacked FFXiMain.dll (image base 0x10000000). The call
# sites and fields are described in the patch's host/addons/model_draws.c header.
PINS = {
    "30261102_0": {
        "build": "2026-11-02",
        "addresses": {
            "model_draw": 0x1002B6E0,  # model render routine; ecx = model, first stack argument = actor
            "budget_ret": 0x100CCDC6,  # return address of the counted call
            "exempt_ret": 0x100CCDFA,  # return address of the exempt call
            "count": 0x1048B500,  # model counter, reset each frame pass
            "limit": 0x1048B504,  # limit, loaded from option 0x3c each frame pass
            "prims_ofs": 0xB4,  # model object: primitives submitted by the last render call
        },
        "actor_model_ofs": 0x674,  # the model object's offset inside the actor
        # Code words that must match before arming: (address, little-endian word).
        "signature": (
            (0x1002B6E0, 0x8B7CEC83),  # model render routine entry
            (0x1002B7B0, 0x458658A1),  # ... reads the frame's primitive total
            (0x1002B7B6, 0x00B48589),  # ... stores it at model +0xB4
            (0x100CCD3C, 0x48B500A1),  # actor draw: reads the counter
            (0x100CCD41, 0xB5040D8B),  # ... reads the limit
            (0x100CCDBB, 0x06748E8D),  # ... counted call: ecx = actor + 0x674
            (0x100CCDC1, 0xF5E91AE8),  # ... counted call to the render routine
            (0x100CCDEF, 0x06748E8D),  # ... exempt call: ecx = actor + 0x674
            (0x100CCDF5, 0xF5E8E6E8),  # ... exempt call to the render routine
            (0x100CCDFA, 0xB50005FF),  # ... exempt path: counter + 1 after the call
        ),
    },
}

# CLASS_RULE, in our words, from the actor draw routine (0x100CBDE0) and the patch:
# - "exempt": the exempt call site. The model is drawn without the limit test.
# - "admitted": the counted call site with counter < limit at the call. The counter already
#   holds this actor's increment. Exempt calls add to the same counter after their call.
# - "over_limit": the counted call site with counter >= limit. The routine still calls the
#   model when its last primitive count was 0 or 1, or for a mount or attached object in mode 4,
#   or for an extra entity flag. Actors it skips make no call. They appear only in the frame's
#   entity roster, as "not_called".
# - "other": any other caller of the render routine.
# A call is "submitted" when the render routine stored more than 0 primitives for it.
CLASSES = ("exempt", "admitted", "over_limit", "other")

FORBIDDEN = rb.FORBIDDEN

PROBE_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
if not xi.models then out.error = 'this build has no xi.models; build it with model-draws.patch' return out end
out.info = xi.models.info()
if not out.info then out.error = 'this build has no model draw addresses' return out end
out.state = { xi.models.state() }
return out
"""

ARM_TEMPLATE = """
local ok, why = xi.models.capture(@FRAMES@)
return { armed = ok == true, why = why }
"""

STATE_CODE = "local s, n, w = xi.models.state() return { state = s, frames = n, wanted = w }"

FRAMES_CODE = "return { frames = xi.models.frames() }"


class ModelDrawError(Exception):
    pass


def guard(code):
    try:
        return rb.guard(code)
    except rb.ReadbackError as err:
        raise ModelDrawError(str(err)) from err


def lookup_pin(game):
    pin = PINS.get(game)
    if pin is None:
        raise ModelDrawError(f"no model draw table for game {game}; known: {', '.join(PINS)}")
    return pin


def probe_code(pin):
    return guard(PROBE_TEMPLATE.replace("@SIGADDRS@", ", ".join(str(a) for a, _ in pin["signature"])))


def arm_code(frames, max_frames=16):
    if not isinstance(frames, int) or not 1 <= frames <= max_frames:
        raise ModelDrawError(f"frames must be 1 to {max_frames}: {frames!r}")
    return guard(ARM_TEMPLATE.replace("@FRAMES@", str(frames)))


def check_probe(pin, reply):
    """Fail unless the code bytes, the host's addresses and its relocation match `pin`."""
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ModelDrawError(f"unexpected probe reply: {reply!r}"[:200])
    expected = [word for _, word in pin["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in reply["sig"] or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        where = pin["signature"][min(bad, len(expected) - 1)][0]
        raise ModelDrawError(f"code signature mismatch at {where:#x}; this is not the recorded build")
    if reply.get("error"):
        raise ModelDrawError(reply["error"])
    info = reply.get("info")
    if not isinstance(info, dict):
        raise ModelDrawError("probe reply has no xi.models info")
    if info.get("build") != pin["build"]:
        raise ModelDrawError(f"host build {info.get('build')!r} is not {pin['build']!r}")
    for key, value in pin["addresses"].items():
        if int(info.get(key, -1)) != value:
            raise ModelDrawError(f"host address {key} is {info.get(key)!r}, expected {value:#x}")
    if int(info.get("reloc", 0)) != 0:
        raise ModelDrawError("the image is relocated; the signature reads assume the preferred base")
    return info


def classify(call, pin):
    """One call record with its class, submission and join checks added (CLASS_RULE)."""
    out = dict(call)
    site, count, limit = call.get("site"), call.get("count"), call.get("limit")
    if site == "exempt":
        cls = "exempt"
    elif site == "budget":
        cls = "admitted" if count < limit else "over_limit"
    else:
        cls = "other"
    out["class"] = cls
    out["submitted"] = int(call.get("prims", 0)) > 0
    out["model_matches_actor"] = int(call.get("model", 0)) == int(call.get("actor", 0)) + pin["actor_model_ofs"]
    out["joined"] = int(call.get("joins", 0)) == 1 and int(call.get("index", -1)) >= 0
    for key in ("ret", "actor", "model"):
        if key in out:
            out[key] = f"{int(out[key]):#010x}"
    return out


def as_list(value):
    """A Lua array from the control port: an empty Lua table can arrive as {}."""
    return value if isinstance(value, list) else []


def entity_key(call):
    if call["joined"]:
        return f"index:{int(call['index'])}"
    return f"actor:{call['actor']}"


def summarize(frames, pin):
    """Classified frames, a per-frame summary, a per-entity summary and a problem list."""
    problems, out_frames, per_frame = [], [], []
    entities = {}
    for f in frames:
        calls = [classify(c, pin) for c in as_list(f.get("calls"))]
        roster = [int(i) for i in as_list(f.get("entities"))]
        called = {int(c["index"]) for c in calls if c["joined"]}
        counts = {cls: sum(1 for c in calls if c["class"] == cls) for cls in CLASSES}
        submitted = {cls: sum(1 for c in calls if c["class"] == cls and c["submitted"]) for cls in CLASSES}
        if f.get("dropped"):
            problems.append(f"frame {f.get('frame')}: {f['dropped']} calls dropped past the record limit")
        for c in calls:
            if c["class"] != "other" and not c["model_matches_actor"]:
                problems.append(f"frame {f.get('frame')}: model {c['model']} is not actor {c['actor']} + 0x674")
            if not c["joined"]:
                problems.append(f"frame {f.get('frame')}: actor {c['actor']} has {c.get('joins')} entity map joins")
            e = entities.setdefault(entity_key(c), {
                "index": c.get("index"), "server_id": c.get("server_id"), "target_index": c.get("target_index"),
                "name": c.get("name"), "frames_called": 0, "frames_submitted": 0, "classes": {},
            })
            e["classes"][c["class"]] = e["classes"].get(c["class"], 0) + 1
        for key in {entity_key(c) for c in calls}:
            entities[key]["frames_called"] += 1
        for key in {entity_key(c) for c in calls if c["submitted"]}:
            entities[key]["frames_submitted"] += 1
        per_frame.append({
            "frame": f.get("frame"), "count_end": f.get("count"), "limit_end": f.get("limit"),
            "calls": counts, "submitted": submitted, "dropped": f.get("dropped", 0),
            "entities_with_actor": len(roster),
            "not_called": sorted(set(roster) - called),
        })
        out_frames.append({k: v for k, v in f.items() if k not in ("calls", "entities")}
                          | {"entities": roster, "calls": calls})
    return {
        "frames": out_frames,
        "per_frame": per_frame,
        "entities": sorted(entities.values(), key=lambda e: (e["index"] is None, e["index"])),
        "problems": problems,
    }


def capture(ctl, pin, frames, timeout=10.0, poll=0.1, sleep=time.sleep, clock=time.monotonic):
    """Probe, arm, wait and fetch. Returns (info, raw frames)."""
    info = check_probe(pin, ctl.lua(probe_code(pin)))
    reply = ctl.lua(arm_code(frames, int(info.get("max_frames", 16))))
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not reply.get("armed"):
        raise ModelDrawError(f"capture refused: {reply.get('why')}")
    deadline = clock() + timeout
    while True:
        state = ctl.lua(STATE_CODE)
        if isinstance(state, str):
            state = json.loads(state)
        if state.get("state") == "done":
            break
        if clock() > deadline:
            raise ModelDrawError(f"capture not done after {timeout} s: {state}")
        sleep(poll)
    got = ctl.lua(FRAMES_CODE)
    if isinstance(got, str):
        got = json.loads(got)
    raw = got.get("frames") if isinstance(got, dict) else None
    if not isinstance(raw, list) or len(raw) != frames:
        raise ModelDrawError(f"expected {frames} frames, got {raw!r}"[:200])
    return info, raw


def read_options(ctl, game, options):
    """Config option values through reference_readback's pinned template, keyed '0x3c'."""
    try:
        return rb.readback(ctl, rb.lookup_pin(BASE_PIN, game), options, models=False)["options"]
    except rb.ReadbackError as err:
        raise ModelDrawError(str(err)) from err


def identity(reference_root, game):
    commit = rb.read_stamp_commit(reference_root)
    return {
        "reference": commit,
        "reference_root": str(reference_root),
        "known_patch_commit": PATCH_COMMITS.get(commit),
        "game": game,
    }


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--reference-root", required=True, help="the clone built with model-draws.patch")
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    ap.add_argument("--frames", type=int, default=4, help="whole frames to record, 1 to 16")
    ap.add_argument("--option", action="append", default=[], help="also read a Config option, for example 0x3c")
    ap.add_argument("--timeout", type=float, default=10.0, help="seconds to wait for the capture")
    args = ap.parse_args(argv)
    try:
        ident = identity(args.reference_root, args.game_build)
        pin = lookup_pin(args.game_build)
        ctl = Control(args.port)
        options = read_options(ctl, args.game_build, [int(x, 0) for x in args.option]) if args.option else {}
        info, raw = capture(ctl, pin, args.frames, args.timeout)
        result = summarize(raw, pin)
    except (ModelDrawError, OSError, KeyError, ValueError, RuntimeError) as err:
        print(f"reference_model_draws: {err}", file=sys.stderr)
        return 2
    result["options"] = options
    result["identity"] = ident | {"build": info.get("build")}
    result["t"] = round(time.time(), 3)
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
