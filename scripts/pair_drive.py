#!/usr/bin/env python3
"""Drive one reference client and one Kuluu client with a single vocabulary.

Use this instead of a per-worker driver script. It attaches to clients you already
launched with run-reference.py and run-client.py. It never launches, stops, or leases anything.

Connections (flags, or the environment variable in brackets):
  --ref-port PORT      reference control port [XI_CONTROL_PORT]. There is no default port.
  --ref-character NAME refuse unless that reference is in zone as NAME [XI_CONTROL_CHARACTER].
  --agent PATH         Kuluu agent socket, a Unix path of 103 bytes or less [FFXI_AGENT_LISTEN]
  --key-drive PORT     Kuluu key-drive TCP port [FFXI_KEY_DRIVE]

Verbs (--side ref|kuluu|both, default both):
  key KEY...           tap keys; --hold S holds each one. The walk key is numpad8, not W.
                       To walk to a point, use scripts/waypoint_walk.py (pass a negative waypoint as --wp=-2,140).
                       Zone-line rectangles: ffxi-zone zone_lines_for(zone), generated as zonelines_table.rs.
  chat LINE            send a chat or GM line by the route that works on that side
  slash LINE           close menus, send LINE, print only the chat lines it caused per side (--timeout, --settle)
  face X Y Z TX TZ     put each leased character at X Y Z (setPos coordinates) turned toward TX TZ (!exec player:setPos
                       with a rotation), so /attack sees the target. Run after !pos; untested live
  hold-mob ID X Y Z    pin a spawned mob (NO_MOVE, unkillable) and place it at X Y Z, sent once from --side
                       (default ref): GM lines change the server, not one client. Held a spawned mob 10+ s live (w74); run it after !mobhere has settled
  target ID            make the actor with server id ID the target on each side; --index reads ID as a zone
                       index. Kuluu: key-drive {"target":...}, refused while a menu, event or lock holds the
                       target. Reference: scripts/reference_target.py's set, read back from its Target window
                       (unchecked live for an id and for a player)
  text TEXT            type literal text into an open text field
  state [--path P]     print the side state as JSON; --scene adds entities, chat and config
  wait EXPR            wait until a state predicate holds, with a required --timeout
  capture              capture a matched pair of frames and check they are fresh
  compare --path P...  diff state paths across both sides; P, REF_PATH=KULUU_PATH, or a JSON spec
  preflight            first step of a paired trial: print zone, camera focal, Vana hour, weekday, Effects word, Clipping Plane
                       and anon flag for both sides, and exit 6 when a field differs (--time-tol, --focal-tol, --strict).
                       --match-focal first sets the Kuluu zoom to the reference focal.
                       Unavailable: weekday and anon on the reference
  golden NAME          with the reference attached, record its values for --path into
                       docs/trial-goldens/NAME.json; with only Kuluu attached, check Kuluu against it.
                       --from-record SPEC builds NAME from a stored observation record, with no reference
                       --check compares each attached --side with the stored golden, never writes it, and
                       exits 6 on a difference, also with the reference attached
  menu-seek LABEL      seek a row label on both sides, paging with Left when it is not on the page
                       (--kuluu-label / --reference-label override LABEL per side)
  menu-goto LABEL      put the menu cursor on the row named LABEL and verify it by readback
                       (--no-reset keeps the cursor; --mirror-ref sends the same presses to the reference)
  font-color-set CHANNEL R G B   with the Font Colors list open, edit row CHANNEL to R G B (0 to 255)
                       key by key with readback on both sides; --apply presses OK at the end
  pad BUTTON [SECONDS] hold a synthetic Kuluu gamepad button (dpad_up, south, ...) for SECONDS (default 0.1), then release.
                       Connects the pad first; the Kuluu side only
  replay-keys FILE     re-run an event with a recorded key schedule: run its setup steps, send its start line, then
                       send each key at its time in seconds after the start send, on each --side on its own clock.
                       --no-setup skips the setup. Exit 1 when a key goes out more than --max-late (default 0.5 s) late
  reset                release held keys
  norm KEY...          show how each side spells a key
  script FILE|-        run JSON-line steps on one or both sides
  trade|burst|windows|keydrive|motion|walk|cast ARGS...   run the existing tool unchanged
                       (walk is waypoint_walk.py: a closed-loop waypoint walk on one side;
                       cast is cast_capture.py: a frame burst on both clients fired with a cast)

Keys use one set of names. Case does not matter. Aliases resolve per side:
  up down left right enter escape tab space backspace delete home end pageup pagedown
  numpad0..numpad9 numpad- numpad+ numpad* numpadenter f1..f12, single characters, ctrl+KEY chords.
  ArrowDown, Return, Esc, minus, subtract, NumpadSubtract, add and NumpadAdd are accepted.
  "minus" is the main-row "-". "subtract" and "menu" are the numpad minus key that opens the menu.
  A key a side cannot take raises an error. The Kuluu driver drops unknown names without one.

Kuluu launcher paths (key-drive world_input; the reference publishes none, so a golden over them
comes from a stored record with --from-record and replays with Kuluu alone):
  launcher.state   launcher.roster.cursor (slot from 0)   launcher.delete.step (ask, gate, countdown)
  launcher.delete.countdown (seconds left). launcher is null outside the launcher screens.

Scene paths (read on both sides through scripts/pair_state.py, only when a path names them):
  entities[i].name|id|model|pos.x|anim   chat[i].mode|text   config.OPTION
  menu_stack.open|depth|top.title|top.row|top.label|levels[i].title   cursor.title|row|label
  recasts.spells[id=N].remaining_seconds   recasts.abilities[id=N].remaining_seconds   (reference_recast.py, unchecked live)
  effect_draws.elements[class=screen-copy].rect_px.x   Kuluu only (harness query); the reference side raises a drive error
  sun_screen.x|y|u|v|on_screen   both sides; Kuluu physical px (harness query), reference viewport px (reference_readback.py, unchecked live)
  clock_hold.active|override_ticks|hour|minute   both sides; the event clock hold (reference_readback.py clock: sync flag and scene clock; env_override_ticks reference only), Kuluu also origin
  unity_info.cursor|cursor_label|rows[label=Ranking].value|rows[label=...].current   Kuluu only (harness query); the reference side raises a drive error
  sun_screen.sun_altitude|box_px   Kuluu only (the sun glare box: scripts/sun_glare_box.py reads both sides)
  env.wind.a|b|saved.active   reference: scene wind pair, raw u32 (reference_readback.py, unchecked live); Kuluu: the 0x97 override during an event (saved.a/b the rest pair), else the rest pair 4/10
  env.weather.tag|weather|weight|objects[0].remaining|server.weather   reference: environment weather list and 0x057 globals; Kuluu: event_state sky blend, server pending not_exposed
  actors[index=N].flags|event_bit|floor_snap_hold|words.0x12c   reference: flag words of loaded actor slot N; Kuluu: not_modelled (same readback, unchecked live)
  event_actors[index=N].name_colour|field_20c|link_index|motion_tag   both sides: event 0xAE sub-effect fields (reference_readback.py --event-ae; Kuluu key-drive event_actors)
  Reference menu rows come from reference_menu.py and are unchecked live; an unknown build gives the name only.
  [i] is an index, -1 (the last item), or FIELD=VALUE, for example entities[name=Funguar].anim
  or chat[mode=20].text. Particle paths name a directory and generator ID, for example
  particles.m_up.up10.running and particles.m_up.up10.live. compare and golden take --tol N
  for numbers such as positions.

Predicates for wait: PATH, !PATH, PATH==V, PATH!=V, PATH~=REGEX, PATH>=N, PATH<=N, PATH>N, PATH<N.
PATH is dotted with [i] indexes, for example menu or player.zone. V is JSON or a bare string.

Script steps are JSON lines. A line starting with # is a comment. Each step has "do" and
optional "side". Fields by verb:
  {"do":"key","keys":["down","enter"],"hold":0.08,"gap":0.12}   (after a key step that ends in enter, a step that starts
     with an arrow waits up to 5 s for a reference menu. With no menu, the arrow turns the reference camera; the result
     then has a "warning". Add "no_menu":true when the arrow is meant for the camera or the character. The result
     includes "sent_mono" per side on the host uptime clock, the same clock as capture frame t_mono)
  {"do":"chat","line":"!pos 0 0 0 230","ref_line":"...","kuluu_line":"...","route":"auto"}
  {"do":"slash","line":"/help","timeout":8,"settle":1.0}   (Escape until no menu is open, send, then return only the new chat_log lines
     per side; a side whose chat_log seq never grows records "timeout":true and no lines)
  {"do":"target","id":17719297}   (or "index":7)
  {"do":"text","text":"abc"}   {"do":"reset"}   {"do":"sleep","s":1.5}
  {"do":"state","path":"menu"}   {"do":"wait","expr":"menu==handover","timeout":20}
  {"do":"capture","name":"a1","out":"DIR","expect_change":true,"max_skew":0.5}
  {"do":"compare","paths":["menu","cursor=ui.cursor"],"loose":true,"require_match":false}
  {"do":"compare","paths":[{"name":"readies","path":"chat","contains":"readies Ka-thwack"}]}
     The same projection works in golden. It checks a literal fragment in any text row.
  {"do":"golden","name":"equip-menu-open","paths":["menu"]}   (records with the reference attached, checks without)
  {"do":"golden","name":"equip-menu-open","check":true,"side":"ref"}   (compares only, never writes)
  {"do":"audio","phase":"calibrate","logs":{"ref":"REF.log","kuluu":"KULUU.log"},
   "health":{"ref":"1234abcd","kuluu":2},"cue":{"ref":"8765abcd","kuluu":3}}
  {"do":"audio","phase":"start"}   {"do":"audio","phase":"end"}   {"do":"audio","phase":"verify"}
     Open a window around the action. Play the known health cue before start and after end.
     After verify, state, compare and golden can read audio.cue_start_count or audio.starts.
     The reference records buffer fingerprints. Kuluu records IDs from nonempty sound sinks.
     Omit cue until the reviewed mapping is known. Keep background audio stable.
     For a request-only Kuluu log, set "kuluu_mode":"request" on calibrate. Its fields
     have request in their names and count requests only.
     A golden replay with only Kuluu supplies only the Kuluu log, health cue and target cue.
  {"do":"note","text":"free text for the log"}
  {"do":"walk","waypoints":[[-74,77],[-89,100]],"out":"DIR","name":"w1","motionlog":"F","params":{"radius":1.0}}
     (waypoint_walk.py on each side at once; one trace per side in DIR/NAME_SIDE.json; the result is
      the status and stop pose. Add "require_arrival":true to fail the step unless every side arrives)
  {"do":"hold","mods":["ctrl"],"side":"kuluu"}   ... steps ...   {"do":"release"}
     (holds ctrl, alt or shift down for the following steps. Kuluu sends every later key-drive line of
      the script on the one held connection; the reference holds through its `key` command. The script
      releases at its end, also after a failed step. `walk` is refused while Kuluu holds.)
Add "optional":true to a step to continue after its failure. Each step prints one result line.

`script --check FILE` parses every step and its key names without a client.

Exit codes: 0 ok, 1 drive error, 2 usage, 3 wait timeout, 4 producer died, 5 capture not fresh, 6 state mismatch or failed preflight.
"""
import argparse
import datetime
import hashlib
import json
import math
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
import client_pacing  # noqa: E402
import key_drive_reply  # noqa: E402
import pair_audio  # noqa: E402
import pair_state  # noqa: E402
import reference_target  # noqa: E402
import reference_text  # noqa: E402
import slash_line  # noqa: E402
import tab_stack_guard  # noqa: E402
import trial_timing  # noqa: E402
import world_state_guard  # noqa: E402
import wait_for  # noqa: E402

EXIT_OK, EXIT_ERROR, EXIT_USAGE, EXIT_TIMEOUT, EXIT_DEAD, EXIT_STALE = 0, 1, 2, wait_for.EXIT_TIMEOUT, wait_for.EXIT_DEAD, 5
EXIT_MISMATCH = 6
# Goldens hold reference-side state values only (no frames), so they are small and shared through Git.
GOLDEN_DIR = ROOT / "docs" / "trial-goldens"

# The GM server rejects a line of 129 bytes and takes 115, so longer lines are refused here.
MAX_LINE_BYTES = 115
# A Unix socket path of 104 bytes or more does not fit sockaddr_un on macOS.
MAX_SOCKET_PATH = 103
# A capture after a send can show the previous state for about 0.3 s, so wait longer than that.
SETTLE_AFTER_SEND = 0.6
MENU_OPEN_TIMEOUT = 5.0
MAX_PAIR_SKEW = 0.3
# The default skew limit is raised to the measured reference capture latency plus this margin.
SKEW_MARGIN = 0.1
# A single side capture slower than this is a stall, not ordinary latency.
MAX_CAPTURE_LATENCY = 1.0
# Mean luma under this value (0 to 255) is a dark frame, not a scene.
DARK_LUMA = 6.0
# Reference commands the control chat action ignores; they work as typed key events.
KEY_ONLY_COMMANDS = ("/trade",)

PASSTHROUGH = {
    "trade": "reference_trade.py",
    "burst": "burst_capture.py",
    "windows": "capture_windows.py",
    "keydrive": "capture_keydrive.py",
    "motion": "motion_pair.py",
    "walk": "waypoint_walk.py",
    "cast": "cast_capture.py",
}


class DriveError(Exception):
    pass


class WaitTimeout(DriveError):
    pass


class ProducerDied(DriveError):
    pass


class StateMismatch(DriveError):
    """A compare or golden step with require_match found a differing path."""


class CaptureNotFresh(DriveError):
    pass


# --- key names ---------------------------------------------------------------------------------

ALIASES = {
    "arrowup": "up", "arrowdown": "down", "arrowleft": "left", "arrowright": "right",
    "return": "enter", "esc": "escape", "del": "delete", "pgup": "pageup", "pgdn": "pagedown",
    "prior": "pageup", "next": "pagedown", "back": "backspace", "minus": "-", "dash": "-",
    "subtract": "numpad-", "numpadsubtract": "numpad-", "numpadminus": "numpad-", "menu": "numpad-",
    "add": "numpad+", "plus": "numpad+", "+": "numpad+", "numpadadd": "numpad+", "numpadplus": "numpad+",
    "multiply": "numpad*", "numpadmultiply": "numpad*",
    "slash": "/", "period": ".", "comma": ",",
    "equal": "=", "equals": "=", "semicolon": ";", "backslash": "\\", "quote": "'", "apostrophe": "'",
    "backquote": "`", "backtick": "`", "grave": "`", "ins": "insert",
}
MODIFIERS = {"ctrl": "ctrl", "control": "ctrl", "shift": "shift", "alt": "alt", "cmd": "cmd", "win": "cmd"}
COMMON = (["enter", "escape", "tab", "space", "backspace", "delete", "home", "end", "pageup", "pagedown",
           "up", "down", "left", "right", "numpadenter", "numpad-", "numpad+", "numpad*"]
          + [f"numpad{i}" for i in range(10)] + [f"f{i}" for i in range(1, 13)])
KULUU_NAMES = set(COMMON) | {"insert", "printscreen", "scrolllock"}
KULUU_CHARS = set("abcdefghijklmnopqrstuvwxyz0123456789/,.-[]=;'`\\")
REF_NAMES = set(COMMON) | {"insert", "numpad.", "numpad/", "printscreen"}
REF_CHARS = KULUU_CHARS
# Source: the key-drive resolver and the reference key table. Reference chords split on "+",
# so numpad+ is spelled "add" there.
KULUU_SPELLING = {"numpad-": "NumpadSubtract", "numpad+": "NumpadAdd", "numpad*": "NumpadMultiply",
                  "numpadenter": "NumpadEnter"}
REF_SPELLING = {"numpad+": "add"}


ARROWS = [([], key) for key in ("up", "down", "left", "right")]


def parse_key(name):
    """Return (modifiers, canonical key) for one key spec such as "ArrowDown" or "ctrl+a"."""
    text = str(name).strip().lower()
    if not text:
        raise DriveError("empty key name")
    if text in ALIASES:
        return [], ALIASES[text]
    parts = text.split("+") if "+" in text[:-1] else [text]
    mods = []
    for part in parts[:-1]:
        if part not in MODIFIERS:
            raise DriveError(f"unknown modifier {part!r} in key {name!r}")
        mods.append(MODIFIERS[part])
    key = parts[-1]
    return mods, ALIASES.get(key, key)


def kuluu_key(name):
    """Return (key-drive name, modifiers) for `name`, or raise DriveError when Kuluu cannot take it."""
    mods, key = parse_key(name)
    if key not in KULUU_NAMES and key not in KULUU_CHARS:
        raise DriveError(f"Kuluu key-drive has no key {name!r}; it drops unknown names silently")
    return KULUU_SPELLING.get(key, key), mods


def ref_key(name):
    """Return the reference `keys` spelling for `name`, or raise DriveError when it has none."""
    mods, key = parse_key(name)
    if key not in REF_NAMES and key not in REF_CHARS:
        raise DriveError(f"the reference has no key {name!r}")
    return "+".join(mods + [REF_SPELLING.get(key, key)])


# Kuluu resolves no bare modifier, so a hold sends a chord on a key with no modified bind.
HOLD_KEY = "f12"
HOLD_MODIFIERS = {"ctrl": "lctrl", "alt": "lalt", "shift": "lshift"}


def hold_modifiers(mods):
    """The canonical modifier list of a hold step, or raise DriveError."""
    if isinstance(mods, str):
        mods = [mods]
    names = [MODIFIERS.get(str(m).strip().lower(), str(m)) for m in mods or []]
    bad = [m for m in names if m not in HOLD_MODIFIERS]
    if not names or bad or len(set(names)) != len(names):
        raise DriveError(f"hold takes distinct modifiers from ctrl, alt and shift, not {mods!r}")
    return names


def normalise(name):
    out = {"input": name}
    for side, fn in (("ref", ref_key), ("kuluu", lambda n: (lambda k, m: {"key": k, "modifiers": m} if m else k)(*kuluu_key(n)))):
        try:
            out[side] = fn(name)
        except DriveError as err:
            out[side] = None
            out[side + "_error"] = str(err)
    return out


# --- state predicates --------------------------------------------------------------------------

MISSING = object()
PREDICATE = re.compile(r"^\s*(?P<neg>!)?(?P<path>[A-Za-z_](?:[\w.]|\[[^\]]*\])*)\s*(?:(?P<op>==|!=|~=|>=|<=|>|<)\s*(?P<val>.*?))?\s*$")


def lookup(state, path):
    """Follow a dotted path with [i] indexes; MISSING when any step is absent."""
    cur = state
    parts, depth, start = [], 0, 0
    for i, ch in enumerate(path):  # a "." inside [] belongs to a selector value, not the path
        depth += (ch == "[") - (ch == "]")
        if ch == "." and depth == 0:
            parts.append(path[start:i])
            start = i + 1
    parts.append(path[start:])
    for part in parts:
        m = re.match(r"^([^\[]*)((?:\[[^\]]*\])*)$", part)
        if not m:
            return MISSING
        if m[1]:
            if not isinstance(cur, dict) or m[1] not in cur:
                return MISSING
            cur = cur[m[1]]
        for idx in re.findall(r"\[([^\]]*)\]", m[2]):
            if not isinstance(cur, list):
                return MISSING
            if idx.isdigit():
                if int(idx) >= len(cur):
                    return MISSING
                cur = cur[int(idx)]
            else:
                cur = select(cur, idx)
                if cur is MISSING:
                    return MISSING
    return cur


def select(items, selector):
    """First item whose field equals the value in a `field=value` selector; `-1` is the last item."""
    if selector == "-1":
        return items[-1] if items else MISSING
    field, eq, want = selector.partition("=")
    if not eq:
        return MISSING
    for item in items:
        if isinstance(item, dict) and field in item and str(item[field]) == want:
            return item
    return MISSING


def parse_path_spec(spec):
    """Return (name, ref_path, kuluu_path). 'P' uses P on both sides; 'R=K' names each side's path."""
    if isinstance(spec, dict):
        ref, kul = spec.get("ref") or spec.get("path"), spec.get("kuluu") or spec.get("path")
        return spec.get("name") or ref, ref, kul
    text = str(spec)
    depth = 0
    for i, ch in enumerate(text):  # an "=" inside [] is a selector, not the side separator
        depth += (ch == "[") - (ch == "]")
        if ch == "=" and depth == 0:
            return text[:i], text[:i], text[i + 1:] or text[:i]
    return text, text, text


def cli_path_specs(values):
    """Turn --path values into specs. A value that starts with '{' is a JSON spec, such as one with "contains"."""
    specs = []
    for value in values or []:
        if value.lstrip().startswith("{"):
            try:
                spec = json.loads(value)
            except json.JSONDecodeError as error:
                raise DriveError(f"--path {value!r} is not valid JSON: {error}") from error
            if not isinstance(spec, dict) or not (spec.get("path") or spec.get("ref") or spec.get("kuluu")):
                raise DriveError(f"--path {value!r} needs \"path\", or \"ref\" and \"kuluu\"")
            specs.append(spec)
        else:
            specs.append(value)
    return specs or None


def contains_text(rows, fragment):
    """Project a complete text array to presence, preserving unavailable input."""
    if not isinstance(fragment, str) or not fragment:
        raise DriveError("contains requires a nonempty literal string")
    if not isinstance(rows, list) or any(
        not isinstance(row, dict) or not isinstance(row.get("text"), str)
        for row in rows
    ):
        return MISSING
    return any(fragment in row["text"] for row in rows)


def _norm(value, loose):
    if loose and isinstance(value, str):
        return " ".join(value.split()).casefold()
    if loose and isinstance(value, list):
        return [_norm(v, loose) for v in value]
    return value


def _same(r, k, loose, tol):
    """Equal after the loose fold; numbers within `tol` (positions need it), recursing into lists and dicts."""
    if tol and isinstance(r, (int, float)) and isinstance(k, (int, float)) and not isinstance(r, bool) and not isinstance(k, bool):
        return abs(r - k) <= tol
    if isinstance(r, list) and isinstance(k, list):
        return len(r) == len(k) and all(_same(a, b, loose, tol) for a, b in zip(r, k))
    if isinstance(r, dict) and isinstance(k, dict):
        return r.keys() == k.keys() and all(_same(r[x], k[x], loose, tol) for x in r)
    return _norm(r, loose) == _norm(k, loose)


def _on_circle(name, r, k):
    """`k` moved by whole turns to within half a turn of `r` for a yaw path, else `k`. Kuluu's chase
    yaw is continuous, so it can read a whole turn from the reference's angle."""
    if not name.endswith("_yaw") or any(isinstance(v, bool) or not isinstance(v, (int, float)) for v in (r, k)):
        return k
    return r + math.remainder(k - r, math.tau)


def spec_tolerances(specs, tol=0.0):
    """{name: tolerance} for the specs that carry their own "tol". `tol` can only widen one."""
    own = {}
    for spec in specs or ():
        if isinstance(spec, dict) and "tol" in spec:
            value = spec["tol"]
            if isinstance(value, bool) or not isinstance(value, (int, float)) or not 0 <= value < math.inf:
                raise DriveError(f"a path tolerance is a number of 0 or more, not {value!r}")
            own[parse_path_spec(spec)[0]] = max(tol, value)
    return own


def diff_values(ref_values, kuluu_values, loose=False, tol=0.0, specs=None):
    """Compare two {name: value} maps. MISSING on either side counts as a difference."""
    diffs = []
    own = spec_tolerances(specs, tol)
    for name in ref_values:
        r, k = ref_values[name], kuluu_values.get(name, MISSING)
        if r is MISSING or k is MISSING or not _same(r, _on_circle(name, r, k), loose, own.get(name, tol)):
            diffs.append({"path": name, "ref": None if r is MISSING else r, "kuluu": None if k is MISSING else k,
                          "missing": [s for s, v in (("ref", r), ("kuluu", k)) if v is MISSING]})
    return diffs


def golden_path(name, directory=None):
    if not re.fullmatch(r"[A-Za-z0-9._-]+", name):
        raise DriveError(f"golden name {name!r} may hold only letters, digits, '.', '_' and '-'")
    return Path(directory or GOLDEN_DIR) / f"{name}.json"


def write_golden(path, name, specs, values, loose=False, tol=0.0, note="", recorded_at=None, extra=None):
    """Write one golden. It is the only writer, so a golden from a stored record keeps the recorded shape.

    `values` maps each spec's name to its reference value, or MISSING. `extra` holds the optional
    `source` and `keys` fields, which the check does not read.
    """
    names = [parse_path_spec(spec)[0] for spec in specs]
    if not names or len(set(names)) != len(names) or set(names) != set(values):
        raise DriveError(f"a golden needs one value for each distinct spec name, not specs {names} and values {list(values)}")
    if isinstance(tol, bool) or not isinstance(tol, (int, float)) or not 0 <= tol < math.inf:
        raise DriveError(f"a golden tolerance is a number of 0 or more, not {tol!r}")
    if not isinstance(loose, bool) or not isinstance(note, str):
        raise DriveError('a golden needs a true or false "loose" and a text "note"')
    data = {"name": name, "specs": specs, "loose": loose, "tol": tol, "note": note,
            "recorded_at": int(time.time()) if recorded_at is None else recorded_at,
            "ref": {k: (None if v is MISSING else v) for k, v in values.items()},
            "ref_missing": [k for k, v in values.items() if v is MISSING], **(extra or {})}
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n")
    return data


def load_golden(path, loose=False, tol=0.0):
    """Read a golden as (specs, values, loose, tol). The caller's `loose` and `tol` can only widen the recorded ones."""
    if not path.exists():
        raise DriveError(f"no golden {path}; record it on a paired run first")
    data = json.loads(path.read_text())
    if "specs" not in data or "ref" not in data:
        raise DriveError(f"{path} is an evidence record, not a pair_drive golden (no specs/ref); record one on a paired run")
    values = {k: (MISSING if k in data.get("ref_missing", []) else v) for k, v in data["ref"].items()}
    return data["specs"], values, data.get("loose", loose) or loose, max(tol, data.get("tol", 0.0))


def _json_object(path, what):
    try:
        data = json.loads(Path(path).read_text())
    except (OSError, ValueError) as err:
        raise DriveError(f"{what} {path}: {err}")
    if not isinstance(data, dict):
        raise DriveError(f"{what} {path} is not a JSON object")
    return data


def golden_from_record(spec):
    """Turn a --from-record spec (an object, or the path of one) into write_golden arguments.

    The spec names the stored `record`, the `paths` with a `value` each, and optionally `tol`, `loose`,
    `note` and `keys`. The reference identity and the date come from the record, never from the spec.
    """
    if not isinstance(spec, dict):
        spec = _json_object(spec, "record spec")
    unknown = set(spec) - {"record", "paths", "tol", "loose", "note", "keys"}
    if unknown:
        raise DriveError(f"record spec has unknown fields {sorted(unknown)}")
    if not isinstance(spec.get("record"), str) or not spec["record"]:
        raise DriveError('a record spec needs "record", the stored observation file')
    root = ROOT.resolve()
    record = (root / spec["record"]).resolve()
    if not record.is_relative_to(root):
        raise DriveError(f"record {record} is outside the repository, so other hosts cannot read it")
    stored = _json_object(record, "record")
    reference = stored.get("reference")
    if not isinstance(reference, dict) or not all(isinstance(reference.get(f), str) and reference[f] for f in ("pin", "game")):
        raise DriveError(f'record {spec["record"]} names no reference identity ("reference" with "pin" and "game")')
    try:
        day = datetime.datetime.strptime(stored.get("date"), "%Y-%m-%d").replace(tzinfo=datetime.timezone.utc)
    except (TypeError, ValueError):
        raise DriveError(f'record {spec["record"]} needs a "date" as YYYY-MM-DD')
    entries = spec.get("paths")
    if not isinstance(entries, list) or not entries:
        raise DriveError('a record spec needs a list of "paths"')
    specs, values = [], {}
    for entry in entries:
        if not isinstance(entry, dict) or "value" not in entry or not (entry.get("path") or entry.get("ref")):
            raise DriveError(f'record spec path {entry!r} needs "path" (or "ref" and "kuluu") and "value"')
        path_spec = {k: v for k, v in entry.items() if k != "value"}
        name = parse_path_spec(path_spec)[0]
        if name in values:
            raise DriveError(f"record spec names {name!r} twice")
        specs.append(path_spec["path"] if set(path_spec) == {"path"} else path_spec)
        values[name] = entry["value"]
    extra = {"source": {"record": record.relative_to(root).as_posix(),
                        "reference": {f: reference[f] for f in ("pin", "game", "build", "platform") if f in reference}}}
    if "keys" in spec:
        keys = spec["keys"]
        if not isinstance(keys, list) or not keys or not all(isinstance(k, str) and k for k in keys):
            raise DriveError('record spec "keys" is a list of key or button names')
        extra["keys"] = keys
    return {"specs": specs, "values": values, "loose": spec.get("loose", False), "tol": spec.get("tol", 0.0),
            "note": spec.get("note", ""), "recorded_at": int(day.timestamp()), "extra": extra}


def parse_value(text):
    try:
        return json.loads(text)
    except ValueError:
        return text


def predicate(expr):
    """Compile a wait expression into a function from a state dict to (met, observed value)."""
    m = PREDICATE.match(expr)
    if not m:
        raise DriveError(f"bad predicate {expr!r}")
    path, op, neg = m["path"], m["op"], bool(m["neg"])
    want = parse_value(m["val"]) if op else None
    if op == "~=":
        try:
            rx = re.compile(m["val"])
        except re.error as err:
            raise DriveError(f"bad regex in predicate: {err}")

    def check(state):
        got = lookup(state, path)
        if op is None:
            return (got is not MISSING and bool(got)) != neg, got
        if got is MISSING:
            return op == "!=", None
        if op == "==":
            return got == want or str(got) == m["val"], got
        if op == "!=":
            return not (got == want or str(got) == m["val"]), got
        if op == "~=":
            return bool(rx.search(str(got))), got
        try:
            a, b = float(got), float(want)
        except (TypeError, ValueError):
            return False, got
        return {">=": a >= b, "<=": a <= b, ">": a > b, "<": a < b}[op], got

    return check


def wait_until(getter, expr, timeout, interval=0.5, pids=(), clock=time.monotonic, sleep=time.sleep):
    """Poll `getter()` until `expr` holds. Raise WaitTimeout, or ProducerDied when a pid exits."""
    if timeout <= 0:
        raise DriveError("--timeout must be positive")
    check = predicate(expr)
    start = clock()
    last = None
    while True:
        try:
            met, last = check(getter())
        except (OSError, DriveError, pair_state.SceneUnavailable) as err:
            met, last = False, f"unreadable: {err}"
        if met:
            return {"expr": expr, "value": last, "elapsed_s": round(clock() - start, 3)}
        for pid in pids:
            if not wait_for.pid_alive(pid):
                raise ProducerDied(f"pid {pid} is no longer alive")
        left = timeout - (clock() - start)
        if left <= 0:
            raise WaitTimeout(f"timeout after {timeout:g}s waiting for {expr!r}; last value {last!r}")
        sleep(min(interval, left))


# --- frames ------------------------------------------------------------------------------------

PNG_MAGIC = b"\x89PNG\r\n\x1a\n"
PNG_END = b"\0\0\0\0IEND\xaeB`\x82"
# A PNG is complete when it ends in its IEND chunk; another file is complete when its size holds this long.
SCREENSHOT_POLL, SCREENSHOT_QUIET = 0.02, 0.15
CHANNELS = {0: 1, 2: 3, 4: 2, 6: 4}


def _unfilter(kind, line, prev, ch):
    row = bytearray(line)
    if kind == 0:
        return row
    if kind == 2:
        return bytearray((a + b) & 255 for a, b in zip(row, prev))
    for i in range(len(row)):
        left = row[i - ch] if i >= ch else 0
        up = prev[i]
        if kind == 1:
            row[i] = (row[i] + left) & 255
        elif kind == 3:
            row[i] = (row[i] + (left + up) // 2) & 255
        elif kind == 4:
            ul = prev[i - ch] if i >= ch else 0
            p = left + up - ul
            pa, pb, pc = abs(p - left), abs(p - up), abs(p - ul)
            pred = left if pa <= pb and pa <= pc else up if pb <= pc else ul
            row[i] = (row[i] + pred) & 255
        else:
            raise DriveError(f"bad PNG filter {kind}")
    return row


def _unfilter_numpy(raw, height, stride, ch):
    """Every unfiltered row as one bytes-like object, or None without numpy.

    A pixel depends on its left and upper neighbours, so all pixels of one anti-diagonal are solved together.
    """
    try:
        import numpy as np
    except ImportError:
        return None
    width = stride // ch
    scan = np.frombuffer(raw, np.uint8, height * (stride + 1)).reshape(height, stride + 1)
    kinds = scan[:, 0]
    ys = np.arange(height)[:, None]
    waves = ys + np.arange(width)  # the anti-diagonal of each pixel
    filtered = np.zeros((width + height - 1, height, ch), np.int16)
    filtered[waves, ys] = scan[:, 1:].reshape(height, width, ch)
    # skew[x + y + 2, y + 1] is pixel (x, y), so each neighbour of a wave is a slice. Unwritten cells stay zero.
    skew = np.zeros((width + height + 1, height + 1, ch), np.int16)
    for wave in range(width + height - 1):
        low, high = max(0, wave - width + 1), min(height, wave + 1)
        left, up, corner = skew[wave + 1, low + 1:high + 1], skew[wave + 1, low:high], skew[wave, low:high]
        pa, pb = up - corner, left - corner
        pc = np.abs(pa + pb)
        pa, pb = np.abs(pa), np.abs(pb)
        pred = np.where((pa <= pb) & (pa <= pc), left, np.where(pb <= pc, up, corner))  # Paeth
        kind = kinds[low:high][:, None]
        np.copyto(pred, left, where=kind == 1)
        np.copyto(pred, up, where=kind == 2)
        np.copyto(pred, (left + up) >> 1, where=kind == 3)
        np.copyto(pred, 0, where=kind == 0)
        skew[wave + 2, low + 1:high + 1] = (filtered[wave, low:high] + pred) & 255
    rows = skew[waves + 2, ys + 1].astype(np.uint8).reshape(height, stride)
    return [memoryview(row) for row in rows]


def _unfiltered_rows(raw, height, stride, ch):
    """Yield the unfiltered rows of the inflated IDAT stream in order."""
    kinds = raw[:height * (stride + 1):stride + 1]
    for kind in kinds:
        if kind > 4:
            raise DriveError(f"bad PNG filter {kind}")
    # Sub, Average and Paeth need a per-byte loop, which takes seconds on a 1280x720 frame in plain Python.
    if any(kind in (1, 3, 4) for kind in kinds):
        rows = _unfilter_numpy(raw, height, stride, ch)
        if rows is not None:
            yield from rows
            return
    prev = bytearray(stride)
    for y in range(height):
        base = y * (stride + 1)
        prev = _unfilter(raw[base], raw[base + 1:base + 1 + stride], prev, ch)
        yield prev


def png_stats(data, col_step=8, row_step=4):
    """Return width, height, mean luma and luma spread of an 8-bit non-interlaced PNG, by sampling."""
    if data[:8] != PNG_MAGIC:
        raise DriveError("not a PNG file")
    pos, idat, head = 8, [], None
    while pos + 8 <= len(data):
        size, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + size]
        pos += 12 + size
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
    if head is None or not idat:
        raise DriveError("truncated PNG")
    width, height, depth, ctype, _, _, interlace = head
    if depth != 8 or interlace or ctype not in CHANNELS:
        raise DriveError("PNG format not handled (needs 8-bit, not interlaced)")
    ch = CHANNELS[ctype]
    stride = width * ch
    try:
        raw = zlib.decompress(b"".join(idat))
    except zlib.error as err:
        raise DriveError(f"truncated PNG data: {err}")
    if len(raw) < height * (stride + 1):
        raise DriveError("truncated PNG data")
    total = count = 0
    low, high = 255.0, 0.0
    for y, prev in enumerate(_unfiltered_rows(raw, height, stride, ch)):
        if y % row_step:
            continue
        for x in range(0, width, col_step):
            px = prev[x * ch:x * ch + ch]
            v = px[0] if ch < 3 else (299 * px[0] + 587 * px[1] + 114 * px[2]) / 1000
            total += v
            count += 1
            low, high = min(low, v), max(high, v)
    return {"width": width, "height": height, "mean_luma": total / count if count else 0.0,
            "spread": high - low if count else 0.0}


# Where a reference root keeps xi_mcp.py: the pinned layout, then the upstream layout from v0.4.28.
XI_MCP_DIRS = ("tools", "tools/debug")


def xi_mcp_dir(root):
    """The folder of `root` that holds xi_mcp.py, or None."""
    for name in XI_MCP_DIRS:
        if (Path(root) / name / "xi_mcp.py").is_file():
            return Path(root) / name
    return None


def find_xi_mcp():
    """Import the reference host's frame converter; it needs only the standard library."""
    roots = [os.environ.get("XI_REFERENCE_ROOT"), ROOT / "reference/xi-on-anything"]
    parts = ROOT.parts
    if ".claude" in parts and "worktrees" in parts:
        roots.append(Path(*parts[:parts.index(".claude")]) / "reference/xi-on-anything")
    for root in roots:
        tools = xi_mcp_dir(root) if root else None
        if tools:
            sys.path.insert(0, str(tools))
            import xi_mcp
            return xi_mcp
    raise DriveError("reference xi_mcp.py not found under tools/ or tools/debug/; "
                     "set XI_REFERENCE_ROOT to the reference checkout")


def reference_capture_path():
    """An absolute, process-unique scratch path for the reference's frame file.

    The reference process writes the file from its own working directory, so a relative or
    output-directory path made its capture fail. The MCP screenshot tool uses TMPDIR the same way.
    """
    return Path(os.environ.get("TMPDIR") or "/tmp").resolve() / f"pair_drive_ref_{os.getpid()}.xif"


def xif_to_png(xif_path, png_path):
    png = find_xi_mcp().frame_png(str(xif_path), 0)[0]
    Path(png_path).write_bytes(png)


def _screenshot_head_tail(path):
    """(size, first bytes, last bytes) of the file, or zeros while it does not exist."""
    try:
        with open(path, "rb") as fh:
            head = fh.read(len(PNG_MAGIC))
            size = fh.seek(0, os.SEEK_END)
            fh.seek(max(0, size - len(PNG_END)))
            return size, head, fh.read()
    except FileNotFoundError:
        return 0, b"", b""


def inspect_frame(path):
    data = Path(path).read_bytes()
    info = png_stats(data)
    info["sha1"] = hashlib.sha1(data).hexdigest()
    info["bytes"] = len(data)
    return info


# --- clients -----------------------------------------------------------------------------------

def _json_lines(buf):
    out = []
    for line in buf.split(b"\n"):
        try:
            out.append(json.loads(line))
        except ValueError:
            continue
    return out


class Reference:
    """The reference control port: one JSON line per request, one connection per call."""

    def __init__(self, port, timeout=30.0):
        self.port, self.timeout = int(port), timeout

    def call(self, cmd, args=None):
        if cmd in ("chat_send", "chat_input"):
            guard_line((args or {}).get("line") or (args or {}).get("text"), self.port)
        try:
            with socket.create_connection(("127.0.0.1", self.port), timeout=self.timeout) as s:
                s.sendall((json.dumps({"id": 1, "cmd": cmd, "args": args or {}}) + "\n").encode())
                buf = b""
                while b"\n" not in buf:
                    chunk = s.recv(1 << 22)
                    if not chunk:
                        break
                    buf += chunk
        except OSError as err:
            raise DriveError(f"reference control port {self.port}: {err}")
        replies = _json_lines(buf.split(b"\n")[0])
        if not replies or not replies[0].get("ok"):
            raise DriveError(f"reference {cmd} failed: {replies[0] if replies else 'no reply'}")
        return replies[0].get("result")

    def state(self):
        return self.call("state")

    def scene(self, sections, degrade=False):
        return pair_state.read_sections(pair_state.REF_READERS, self.call, sections, degrade)

    def guard_keys(self, names):
        try:
            tab_stack_guard.check(self.call, names)
        except tab_stack_guard.StackedActors as err:
            raise DriveError(str(err))

    def keys(self, names, hold=0.08, gap=0.12, guard=True):
        if guard:
            self.guard_keys(names)
        self.call("keys", {"keys": [ref_key(n) for n in names], "hold_ms": int(hold * 1000), "gap_ms": int(gap * 1000)})

    def reset(self):
        self.call("release_keys")

    def hold(self, mods):
        for m in mods:
            self.call("key", {"key": HOLD_MODIFIERS[m], "down": True})

    def release(self, mods):
        for m in reversed(mods):
            self.call("key", {"key": HOLD_MODIFIERS[m], "down": False})

    def chat(self, line, route="auto", sleep=time.sleep):
        """Send `line`. `send` is the control chat_send; `input` sets the chat line then presses Enter;
        `type` pushes key events, which the closed chat line needs for commands chat_send ignores."""
        check_line(line)
        guard_line(line, self.port)
        if route == "auto":
            route = "type" if line.split(" ")[0].lower() in KEY_ONLY_COMMANDS else "send"
        if route == "send":
            self.call("chat_send", {"line": line})
        elif route == "input":
            self.call("chat_input", {"text": line})
            self.keys(["enter"])
        elif route == "type":
            self._push("text", line, True)
            shown = (self.state() or {}).get("chat_input") or ""
            if line.strip() not in shown:
                raise DriveError(f"chat line did not open with the typed text; chat_input is {shown!r}")
            self._push("keys", ["enter"])
        else:
            raise DriveError(f"unknown reference chat route {route!r}")
        return route

    def chat_mark(self):
        """The newest chat_log seq; `chat_after` returns lines with a greater seq (0 when the log is empty)."""
        return int((self.call("chat_log", {"since": 0, "limit": 1}) or {}).get("last") or 0)

    def chat_after(self, mark, limit=100):
        reply = self.call("chat_log", {"since": mark, "limit": limit}) or {}
        lines = [{"seq": l.get("seq"), "mode": l.get("mode"), "text": l.get("text")} for l in reply.get("lines", [])]
        return lines, int(reply.get("last") or mark)

    def menu_open(self):
        return bool((self.state() or {}).get("menu"))

    def text(self, text):
        for i in range(0, len(text), reference_text.MAX_TEXT):
            self._push("text", text[i:i + reference_text.MAX_TEXT])

    def _push(self, mode, payload, with_keys=False):
        """Push SDL text or key events through reference_text, which owns the Lua template."""
        try:
            items = (reference_text.text_items if mode == "text" else reference_text.key_items)(payload)
            reference_text.run(self.port, mode, items, with_keys)
        except (reference_text.TextError, RuntimeError, OSError) as err:
            raise DriveError(f"reference {mode} push: {err}")

    def lua(self, code):
        return self.call("lua", {"code": code})

    def select_target(self, selector):
        """Make the actor named by {"id": N} or {"index": N} the target and return the Target window readback."""
        index, server_id = selector.get("index"), selector.get("id")
        try:
            if index is None:
                index = (self.lua(reference_target.find_id_code(server_id)) or {}).get("index")
                if index is None:
                    raise DriveError(f"reference has no loaded actor with id {server_id}")
            out = reference_target.select(self, index=index)
        except ValueError as err:
            raise DriveError(f"reference target: {err}")
        if not out.get("called") or (server_id is not None and out.get("id") != server_id):
            raise DriveError(f"reference did not take the target: {json.dumps(out)}")
        return out

    def screenshot(self, png_path, keep_raw=False):
        raw = reference_capture_path()
        self.call("capture", {"path": str(raw)})
        try:
            xif_to_png(raw, png_path)
        finally:
            if keep_raw:
                shutil.copyfile(raw, str(png_path) + ".xif")
            raw.unlink(missing_ok=True)
        return png_path


class Kuluu:
    """A Kuluu client: the agent Unix socket and the key-drive TCP port (either may be absent)."""

    def __init__(self, agent=None, key_port=None, timeout=10.0):
        if agent and len(os.fsencode(agent)) > MAX_SOCKET_PATH:
            raise DriveError(f"agent socket path is {len(os.fsencode(agent))} bytes; the limit is {MAX_SOCKET_PATH}. Use a short path")
        self.agent, self.key_port, self.timeout = agent, key_port and int(key_port), timeout
        self._held, self._held_buf = None, b""

    def agent_send(self, msg, read=0.0, sleep=time.sleep):
        """Send one agent command on a fresh connection and return the JSON lines read for `read` seconds.
        The socket serves one peer at a time, so the connection closes before this returns."""
        if not self.agent:
            raise DriveError("no Kuluu agent socket (--agent or FFXI_AGENT_LISTEN)")
        if msg.get("cmd") == "chat":
            guard_line(msg.get("text"), self.key_port)
        s = socket.socket(socket.AF_UNIX)
        s.settimeout(self.timeout)
        try:
            s.connect(self.agent)
            s.sendall((json.dumps(msg) + "\n").encode())
            if not read:
                sleep(0.05)
                return []
            end, buf = time.monotonic() + read, b""
            s.settimeout(0.2)
            while time.monotonic() < end:
                try:
                    data = s.recv(1 << 20)
                except socket.timeout:
                    continue
                if not data:
                    break
                buf += data
            return _json_lines(buf)
        except OSError as err:
            raise DriveError(f"Kuluu agent socket {self.agent}: {err}")
        finally:
            s.close()

    def drive(self, msgs, pause=0.05, read=0.0, sleep=time.sleep):
        """Send key-drive lines on ONE connection, so held keys release when it closes.
        While modifiers are held, every call uses the held connection: the listener serves one peer."""
        if not self.key_port:
            raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")
        try:
            if self._held:
                return self._exchange(self._held, msgs, pause, read, sleep)
            with socket.create_connection(("127.0.0.1", self.key_port), timeout=self.timeout) as s:
                return self._exchange(s, msgs, pause, read, sleep)
        except OSError as err:
            self._close_held()
            raise DriveError(f"Kuluu key-drive port {self.key_port}: {err}")

    def _exchange(self, s, msgs, pause, read, sleep):
        for m in msgs:
            if isinstance(m, (int, float)):
                sleep(m)
                continue
            s.sendall((json.dumps(m) + "\n").encode())
            sleep(pause)
        if not read:
            reason = None if s is self._held else key_drive_reply.finish(s)
            if reason:
                raise DriveError(f"Kuluu key-drive port {self.key_port}: {reason}")
            return []
        s.settimeout(read)
        held = s is self._held
        buf = self._held_buf if held else b""
        try:
            while all(key_drive_reply.accepted(r) for r in _json_lines(buf.rpartition(b"\n")[0])):
                chunk = s.recv(1 << 20)
                if not chunk:
                    break
                buf += chunk
        except socket.timeout:
            pass
        finally:
            s.settimeout(self.timeout)
        lines, newline, rest = buf.rpartition(b"\n")
        if held:
            self._held_buf = rest
        replies = [r for r in _json_lines(lines + newline) if not key_drive_reply.accepted(r)]
        for reply in replies:
            if key_drive_reply.refusal(reply):
                raise DriveError(f"Kuluu key-drive port {self.key_port}: {key_drive_reply.refusal(reply)}")
        return replies

    def hold(self, mods, sleep=time.sleep):
        if self._held:
            raise DriveError("modifiers are already held; release them first")
        if not self.key_port:
            raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")
        try:
            self._held = socket.create_connection(("127.0.0.1", self.key_port), timeout=self.timeout)
        except OSError as err:
            raise DriveError(f"Kuluu key-drive port {self.key_port}: {err}")
        self.drive([{"key": HOLD_KEY, "modifiers": mods, "down": True}], sleep=sleep)

    def release(self, mods, sleep=time.sleep):
        if not self._held:
            return
        try:
            self.drive([{"key": HOLD_KEY, "modifiers": mods, "up": True}], sleep=sleep)
        finally:
            self._close_held()

    def _close_held(self):
        if self._held:
            self._held.close()
        self._held, self._held_buf = None, b""

    @property
    def holding(self):
        return self._held is not None

    def query(self, name, **fields):
        """One reply; a queue_unavailable reply (the client held its queue lock) is asked again up to four times."""
        for attempt in range(5):
            reply = next((r for r in self.drive([{"query": name, **fields}], read=self.timeout) if r.get("query") == name), None)
            if reply is None:
                raise DriveError(f"no reply to key-drive query {name!r}")
            if reply.get("status") != "queue_unavailable":
                break
            time.sleep(0.05)
        return reply

    def select_target(self, selector):
        """Make the actor named by {"id": N} or {"index": N} the target; the client's reply names both."""
        for reply in self.drive([{"target": selector}], read=self.timeout):
            if reply.get("query") == "target":
                return reply
        raise DriveError("no reply to the key-drive target line")

    def state(self):
        if self.key_port:
            return self.query("world_input")
        for ev in self.agent_send({"cmd": "snapshot"}, read=2.0):
            if ev.get("type") == "snapshot":
                return ev
        raise DriveError("no snapshot event from the agent socket")

    def scene(self, sections, degrade=False):
        try:
            return pair_state.read_sections(pair_state.KULUU_READERS, self.query, sections, degrade)
        except pair_state.SceneUnavailable as err:
            raise DriveError(str(err))

    def require(self, op, line="", route="auto"):
        """Raise before any send when this side lacks the connection `op` needs."""
        if op == "chat":
            typed = route == "type" or (route == "auto" and line.startswith("/") and self.key_port)
            if typed and not self.key_port:
                raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")
            if not typed and not self.agent:
                raise DriveError("no Kuluu agent socket (--agent or FFXI_AGENT_LISTEN)")
        elif not self.key_port:
            raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")

    def keys(self, names, hold=0.0, gap=0.12, sleep=time.sleep):
        msgs = []
        for n in names:
            key, mods = kuluu_key(n)
            base = {"key": key, **({"modifiers": mods} if mods else {})}
            if hold:
                msgs += [dict(base, down=True), hold, dict(base, up=True), gap]
            else:
                msgs += [base, gap]
        self.drive(msgs, sleep=sleep)

    def reset(self):
        self.drive([{"reset": True}])
        self._close_held()

    def menu_cursor_reset(self):
        self.drive([{"menu_cursor_reset": True}])

    def chat(self, line, route="auto", sleep=time.sleep):
        """Send `line`. GM and plain lines go through the agent `chat` action: typed `!` text acts as hotkeys.
        A `/` line is typed through key-drive, which opens the chat line itself."""
        check_line(line)
        guard_line(line, self.key_port)
        if route == "auto":
            route = "type" if line.startswith("/") and self.key_port else "agent"
        if route == "agent":
            self.agent_send({"cmd": "chat", "kind": 0, "text": line})
        elif route == "type":
            first, pause, last = slash_line.kuluu_steps(line)
            self.drive(first)
            sleep(pause)
            mode, status = self.chat_mode(sleep)
            if mode != "chat":
                why = f"; the world_input query failed (status {status!r}), retry when the client is not stalled" if mode is None else ""
                raise DriveError(f"chat line did not open (input_mode {mode}); close menus and clear the target{why}")
            self.drive(last)
        else:
            raise DriveError(f"unknown Kuluu chat route {route!r}")
        return route

    def chat_mark(self):
        """The first chat_log seq not yet published; `chat_after` returns lines from it on (Kuluu `since` is inclusive)."""
        last = self.query("chat_log", since=0, limit=1).get("last")
        return 0 if last is None else int(last) + 1

    def chat_after(self, mark, limit=100):
        reply = self.query("chat_log", since=mark, limit=limit)
        if reply.get("status", "ok") != "ok":
            raise DriveError(f"Kuluu chat_log query status {reply.get('status')!r}")
        # A hidden line is not drawn; a held battle-log entry also prints again as a toast.
        lines = [{"seq": l.get("seq"), "mode": l.get("mode"), "text": l.get("text")}
                 for l in reply.get("lines", []) if l.get("hidden") is not True]
        last = reply.get("last")
        return lines, mark if last is None else int(last) + 1

    def chat_mode(self, sleep=time.sleep, tries=6, gap=0.4):
        """Read input_mode after typing `/`. A busy client answers world_input with a failed status and a null
        input_mode, which is not a closed chat line; read again before judging."""
        reply = {}
        for attempt in range(tries):
            reply = self.query("world_input")
            if reply.get("input_mode") is not None:
                break
            if attempt + 1 < tries:
                sleep(gap)
        return reply.get("input_mode"), reply.get("status")

    def menu_open(self):
        return self.query("world_input").get("input_mode") != "world"

    def text(self, text, sleep=time.sleep):
        self.drive([{"text": text}])
        sleep(max(0.2, 0.06 * len(text)))

    def screenshot(self, png_path, wait=8.0, clock=time.monotonic, sleep=time.sleep):
        """Request a key-drive screenshot and wait for a complete new file. This is the fallback
        for dark or blank ScreenCaptureKit windows. The client limits the rate to about 12 fps."""
        path = Path(png_path).absolute()
        path.unlink(missing_ok=True)
        self.drive([{"screenshot": str(path)}])
        end, size, since = clock() + wait, -1, 0.0
        while clock() < end:
            now, head, tail = _screenshot_head_tail(path)
            if now != size:
                size, since = now, clock()
            if head == PNG_MAGIC:
                if tail == PNG_END:
                    return png_path
            elif now and clock() - since >= SCREENSHOT_QUIET:
                return png_path
            sleep(SCREENSHOT_POLL)
        raise DriveError(f"no screenshot file at {path} after {wait:g}s")


def _with_status_server(state, call):
    """Add player.status_server to a reference state; leave it absent when it cannot be read."""
    player = state.get("player")
    if not isinstance(player, dict) or type(player.get("index")) is not int:
        return state
    try:
        value = pair_state.ref_server_status(call, player["index"])
    except DriveError:
        return state
    return state if value is None else {**state, "player": {**player, "status_server": value}}


def ref_windows(call):
    """Every open reference window as {"name", "hud"}, from reference_menu's window walk.

    Returns None when the build has no menu layout or the reply cannot be read, so a state dump
    never fails on this field.
    """
    import reference_menu as rm
    try:
        pin = pair_state._default_menu_pin(call)
        reply = call("lua", {"code": rm.build_code(pin)})
        if isinstance(reply, str):
            reply = json.loads(reply)
        rm.check_signature(pin, reply["sig"])
        if reply.get("error"):
            return None
        return [{"name": rm.short_name(w.get("name")), "hud": bool(w.get("flags", 0) & 1)}
                for w in reply.get("windows") or [] if rm.short_name(w.get("name"))]
    except (rm.ReadbackError, OSError, KeyError, ValueError, TypeError, AttributeError):
        return None


def facing_rotation(dx, dz):
    """Server rotation byte (0..255) for a character that looks along (dx, dz) in setPos x/z terms."""
    return round(math.atan2(-dz, dx) / (2 * math.pi) * 256) % 256


def face_line(x, y, z, tx, tz):
    """GM line that puts a character at (x, y, z) facing (tx, tz). Same x y z as the staging setPos."""
    if (tx, tz) == (x, z):
        raise DriveError("face target is at the character's own position")
    return f"!exec player:setPos({x:g},{y:g},{z:g},{facing_rotation(tx - x, tz - z)})"


def hold_mob_lines(mob_id, x, y, z):
    """GM lines that stop a mob roaming, keep it alive, and put it at (x, y, z) in setPos coordinates.

    Pin before placing: a placed mob that can still move walks off before the next line. NO_MOVE alone leaves a path
    that is under way, so the roam distance goes to 0 and the path is cleared. NO_DESPAWN keeps a mob that now stands
    far from home. A respawn restores the mob's own mods, so send these again after one.
    Lines go 2.2 s apart, as GM lines need. Each `!exec` runs in its own environment, so each line looks the mob up again.
    """
    mob = f"local m=GetMobByID({int(mob_id)})"
    return [f"!exec {mob};m:setMobMod(xi.mobMod.NO_MOVE,1);m:setUnkillable(true)",
            f"!exec {mob};m:setMobMod(xi.mobMod.NO_DESPAWN,1);m:setMobMod(xi.mobMod.ROAM_DISTANCE,0)",
            f"!exec {mob};m:clearPath();m:setPos({x:g},{y:g},{z:g},0)"]


def check_line(line, limit=MAX_LINE_BYTES):
    if not isinstance(line, str) or not line:
        raise DriveError("chat line must be a non-empty string")
    size = len(line.encode())
    if size > limit:
        raise DriveError(f"chat line is {size} bytes; the GM server rejects 129 and takes 115. Split the line")


def guard_line(line, port):
    """Refuse a world-state GM line for a client on shared xi-trial; see world_state_guard."""
    try:
        world_state_guard.check(line, port)
    except world_state_guard.WorldStateRefused as err:
        raise DriveError(str(err))


# --- the pair ----------------------------------------------------------------------------------

COLOR_LEVELS = 63
EDITOR_CHANNELS = ("R", "G", "B")


# Font Colors chat list rows, top to bottom, as the reference draws them. Neither client reports row text there.
FONT_COLOR_ROWS = ("Say", "Tell", "Party", "Linkshell", "Linkshell 2", "Assist J", "Assist E", "Unity",
                   "Emotes", "Message", "NPC")


def font_color_row(row):
    """The 0-based Font Colors list row for a label from FONT_COLOR_ROWS or a number.

    A number also reaches rows of the For Self, For Others and System lists, which have no labels here.
    """
    text = str(row).strip()
    if text.isdigit():
        return int(text)
    for index, name in enumerate(FONT_COLOR_ROWS):
        if name.lower() == text.lower():
            return index
    raise DriveError(f"unknown Font Colors row {row!r}; use a number or one of {', '.join(FONT_COLOR_ROWS)}")


def level_of(value):
    """The editor level 0..63 for a 0..255 colour value."""
    if not 0 <= value <= 255:
        raise DriveError(f"colour value {value} is outside 0..255")
    return round(value * COLOR_LEVELS / 255)


def focus_keys(current, target):
    """The keys that move the editor focus from `current` to the channel `target` (R, G or B).

    Left from OK and Right from Cancel enter the bars on G. Up and Down cycle the bars.
    """
    keys = []
    if current == "OK":
        keys, current = ["left"], "G"
    elif current == "Cancel":
        keys, current = ["right"], "G"
    delta = (EDITOR_CHANNELS.index(target) - EDITOR_CHANNELS.index(current)) % 3
    if delta:
        keys.append("down" if delta == 1 else "up")
    return keys


# Preflight fields, in print order. Each side reads a field through an existing route or reports it unavailable.
PREFLIGHT_FIELDS = ("zone", "focal", "vana_hour", "weekday", "effects", "clipping", "keyboard", "anon")
EFFECTS_OPTION = 0x92
# Kuluu config keys in Effects row order; row n is bit n of option 0x92, and ON is the set bit
# (docs/config-effects-toggles-research-20261202.md).
KULUU_EFFECT_KEYS = ("effect_all_effects_during_battle",) + tuple(
    f"effect_{source}_to_{target}" for source in ("you", "monster", "party", "non_party_pc")
    for target in ("you", "monster", "party", "non_party_pc")) + ("effect_screen_shaking",)
# Config Clipping Plane slider, 0 to 25 on both sides.
CLIPPING_OPTION = 0x3E
# Config Keyboard Size. A fresh reference USER folder starts at Compact 2; run-client.py seeds Full.
KEYBOARD_OPTION = 0x42
KEYBOARD_SIZES = {0: "Full", 1: "Compact 1", 2: "Compact 2"}
# The reference projection value m22 is the focal over 192, so Kuluu view_focal equals m22 times this.
FOCAL_PER_PROJECTION = 192.0


class Unavailable(Exception):
    """A preflight field that a side has no read route for, or whose read failed. The text is the reason."""


def _readable(read):
    """Run one field read. Any failure to read becomes Unavailable, so the other fields still print."""
    import reference_readback as rb
    try:
        return read()
    except Unavailable:
        raise
    except (DriveError, pair_state.SceneUnavailable, rb.ReadbackError, OSError, KeyError, IndexError, ValueError,
            TypeError) as err:
        raise Unavailable(str(err) or type(err).__name__) from err


def _no_route(why):
    def read():
        raise Unavailable(why)
    return read


def _ref_lua(ref, build, pin):
    reply = ref.call("lua", {"code": build(pin)})
    return json.loads(reply) if isinstance(reply, str) else reply


def ref_preflight(ref):
    """{field: value or Unavailable} for the reference, from the control port and reference_readback."""
    import reference_readback as rb
    pins = []

    def pin():
        if not pins:
            pins.append(pair_state._default_pin(ref.call))
        return pins[0]

    def zone():
        value = ref.state().get("zone")
        if isinstance(value, dict):
            # The control port reports {"id": 100, "name": "West Ronfaure"}; Kuluu reports the id.
            value = value.get("id")
        if value is None:
            raise Unavailable("state has no zone")
        return value

    def focal():
        reply = _ref_lua(ref, rb.build_moon_code, pin())
        rb.check_sun_signature(pin(), reply["sig"])
        rb.check_moon_signature(pin(), reply["moonsig"])
        if reply.get("error"):
            raise Unavailable(f"moon template: {reply['error']}")
        return round(float(reply["proj"][5]) * FOCAL_PER_PROJECTION, 2)

    def vana_hour():
        clock = rb.clock_of(_ref_lua(ref, rb.build_clock_code, pin()), pin())
        return round(clock["hour"] + clock["minute"] / 60.0, 3)

    def effects():
        reply = _ref_lua(ref, lambda p: rb.build_code(p, [EFFECTS_OPTION]), pin())
        rb.check_signature(pin(), reply["sig"])
        return int({int(k): v for k, v in reply["options"].items()}[EFFECTS_OPTION])

    def clipping():
        reply = _ref_lua(ref, lambda p: rb.build_code(p, [CLIPPING_OPTION]), pin())
        rb.check_signature(pin(), reply["sig"])
        return int({int(k): v for k, v in reply["options"].items()}[CLIPPING_OPTION])

    def keyboard():
        reply = _ref_lua(ref, lambda p: rb.build_code(p, [KEYBOARD_OPTION]), pin())
        rb.check_signature(pin(), reply["sig"])
        value = int({int(k): v for k, v in reply["options"].items()}[KEYBOARD_OPTION])
        return KEYBOARD_SIZES.get(value, value)

    return _read_all({
        "zone": zone, "focal": focal, "vana_hour": vana_hour, "effects": effects, "clipping": clipping,
        "keyboard": keyboard,
        "weekday": _no_route("the scene clock holds ticks of one day only, and no pinned readback holds the date"),
        "anon": _no_route("no pinned readback or control field names the entity's anon bit"),
    })


def kuluu_preflight(kuluu):
    """{field: value or Unavailable} for Kuluu, from the key-drive queries."""
    cache = {}

    def query(name):
        if name not in cache:
            cache[name] = kuluu.query(name)
        if cache[name].get("status", "ok") != "ok":
            raise Unavailable(f"{name} query status {cache[name].get('status')!r}")
        return cache[name]

    def zone():
        value = query("world_input").get("zone_id")
        if value is None:
            raise Unavailable("world_input has no zone_id")
        return value

    def focal():
        value = (query("world_input").get("camera") or {}).get("view_focal")
        if value is None:
            raise Unavailable("world_input has no camera.view_focal")
        return round(float(value), 2)

    def vana_hour():
        value = query("sun_screen").get("hour")
        if value is None:
            raise Unavailable("sun_screen has no hour")
        return round(float(value), 3)

    def clipping():
        value = (query("config").get("options") or {}).get("clipping_plane")
        if value is None:
            raise Unavailable("config has no clipping_plane")
        return int(value)

    def weekday():
        value = query("clock_hold").get("weekday")
        if value is None:
            raise Unavailable("clock_hold has no weekday")
        return value

    def effects():
        options = query("config").get("options") or {}
        missing = [key for key in KULUU_EFFECT_KEYS if key not in options]
        if missing:
            raise Unavailable(f"config has no {missing[0]}")
        return sum((int(options[key]) & 1) << bit for bit, key in enumerate(KULUU_EFFECT_KEYS))

    def anon():
        own = query("world_input").get("self_char_id")
        rows = query("entities").get("entities") or []
        value = next((row.get("anonymous") for row in rows if own is not None and row.get("id") == own), None)
        if value is None:
            raise Unavailable("entities has no anonymous flag for the own character")
        return bool(value)

    return _read_all({
        "zone": zone, "focal": focal, "vana_hour": vana_hour, "weekday": weekday, "effects": effects,
        "clipping": clipping, "anon": anon,
        "keyboard": _no_route("no key-drive query reports the preset; run-client.py seeds Full unless --keyboard names another"),
    })


def _read_all(reads):
    out = {}
    for name in PREFLIGHT_FIELDS:
        try:
            out[name] = _readable(reads[name])
        except Unavailable as err:
            out[name] = err
    return out


def _hour_gap(a, b):
    gap = abs(a - b) % 24.0
    return min(gap, 24.0 - gap)


def _shown(value):
    return f"unavailable ({value})" if isinstance(value, Unavailable) else value


def preflight_rows(ref_values, kuluu_values, time_tol, focal_tol):
    """One row per field: {"field", "ref", "kuluu", "status"} with status match, differ or unavailable."""
    rows = []
    for name in PREFLIGHT_FIELDS:
        ref, kul = ref_values[name], kuluu_values[name]
        if isinstance(ref, Unavailable) or isinstance(kul, Unavailable):
            status = "unavailable"
        elif name == "vana_hour":
            status = "match" if _hour_gap(ref, kul) <= time_tol else "differ"
        elif name == "focal":
            status = "match" if abs(ref - kul) <= focal_tol else "differ"
        else:
            status = "match" if ref == kul else "differ"
        rows.append({"field": name, "ref": _shown(ref), "kuluu": _shown(kul), "status": status})
    return rows


class Pair:
    def __init__(self, ref=None, kuluu=None, clock=time.monotonic, sleep=time.sleep):
        self.ref, self.kuluu, self.clock, self.sleep = ref, kuluu, clock, sleep
        self.last_send = float("-inf")
        self.sent_mono = {}
        self.last_hash = {}
        self.audio_capture = None
        self.capture_timing = {}
        self.held = {}
        self.enter_pending = False

    def sides(self, side="both"):
        if side not in ("both", "ref", "kuluu"):
            raise DriveError(f"side must be ref, kuluu or both, not {side!r}")
        picked = [(n, c) for n, c in (("ref", self.ref), ("kuluu", self.kuluu)) if c and side in ("both", n)]
        if not picked or (side != "both" and len(picked) != 1):
            raise DriveError(f"side {side!r} is not attached")
        return picked

    def key(self, names, side="both", hold=0.0, gap=0.12):
        for n in names:  # validate every name on every side first, so one side never moves alone
            for name, _ in self.sides(side):
                (ref_key if name == "ref" else kuluu_key)(n)
        self._require(side, "key")
        sent = {}
        for name, client in self.sides(side):
            sent[name] = self.clock()
            if name == "ref":
                client.keys(names, hold or 0.08, gap)
            else:
                client.keys(names, hold, gap, sleep=self.sleep)
        self.sent_mono = sent
        self.last_send = self.clock()

    def await_menu_for_arrow(self, keys, side="both", timeout=MENU_OPEN_TIMEOUT):
        """Hold an arrow that follows Enter until the reference shows a menu. Return a warning when none opens."""
        if not (keys and self.enter_pending and self.ref and side in ("both", "ref") and parse_key(keys[0]) in ARROWS):
            return None
        deadline = self.clock() + timeout
        while not self.ref.menu_open():
            if self.clock() >= deadline:
                return f"no reference menu opened in {timeout:g} s after enter; {keys[0]} can turn the reference camera"
            self.sleep(0.25)
        return None

    def _require(self, side, op, line="", route="auto"):
        if self.kuluu and side in ("both", "kuluu"):
            self.kuluu.require(op, line, route)

    def chat(self, line, side="both", ref_line=None, kuluu_line=None, route="auto"):
        self._require(side, "chat", kuluu_line or line, route)
        used = {}
        for name, client in self.sides(side):
            used[name] = client.chat((ref_line if name == "ref" else kuluu_line) or line, route, sleep=self.sleep)
        self.last_send = self.clock()
        return used

    def face(self, x, y, z, tx, tz, side="both"):
        """Re-place each leased character at (x, y, z) turned toward (tx, tz), so /attack can see the mob.

        `!pos` ignores heading and a GM lookAt is overwritten by the client, so the line is `player:setPos`
        with a rotation. Pass the coordinates the character already stands on.
        """
        line = face_line(x, y, z, tx, tz)
        return {"line": line, "routes": self.chat(line, side)}

    def hold_mob(self, mob_id, x, y, z, side="ref"):
        """Pin and place one mob through one side. Sending from both sides would run each line twice."""
        if side == "both":
            raise DriveError("hold-mob changes the server; send it from one side (ref or kuluu)")
        lines = hold_mob_lines(mob_id, x, y, z)
        for index, line in enumerate(lines):
            if index:
                self.sleep(2.2)
            self.chat(line, side)
        return {"lines": lines, "side": side}

    def close_menus(self, side="both", tries=8):
        """Press Escape until the side is back in the world: a Kuluu input_mode of world, a reference state with no menu."""
        for name, client in self.sides(side):
            for _ in range(tries):
                if not client.menu_open():
                    break
                if name == "ref":
                    client.keys(["escape"], 0.08, 0.3)
                else:
                    client.keys(["escape"], 0.0, 0.3, sleep=self.sleep)
                self.sleep(0.3)
            else:
                if client.menu_open():
                    raise DriveError(f"{name} still has a menu or input mode open after {tries} Escape presses")

    def slash(self, line, side="both", ref_line=None, kuluu_line=None, route="auto", timeout=8.0, settle=1.0, interval=0.25):
        """Send one line per side and return only the chat lines it caused.

        Each side's chat_log sequence is marked first, after the menu-close guard. The step then waits until
        the sequence grows, and `settle` seconds after the last new line. A side whose count never grows by
        `timeout` records timeout true and no lines; it never returns a line from before the send.
        """
        self._require(side, "chat", kuluu_line or line, route)
        self._require(side, "slash")
        picked = self.sides(side)
        self.close_menus(side)
        marks = {name: client.chat_mark() for name, client in picked}
        out = {name: {"lines": [], "timeout": False} for name, _ in picked}
        for name, client in picked:
            out[name]["route"] = client.chat((ref_line if name == "ref" else kuluu_line) or line, route, sleep=self.sleep)
        self.last_send = self.clock()
        start, quiet_since, done = self.clock(), {}, set()
        while len(done) < len(picked):
            self.sleep(interval)
            now = self.clock()
            for name, client in picked:
                if name in done:
                    continue
                new, marks[name] = client.chat_after(marks[name])
                if new:
                    out[name]["lines"] += new
                    quiet_since[name] = now
                elif name in quiet_since and now - quiet_since[name] >= settle:
                    done.add(name)
                elif name not in quiet_since and now - start >= timeout:
                    out[name]["timeout"] = True
                    done.add(name)
        self.last_send = self.clock()
        return out

    def target(self, selector, side="both"):
        """Select one actor on each side by {"id": N} or {"index": N}."""
        self.sides(side)
        self._require(side, "target")
        out = {name: client.select_target(selector) for name, client in self.sides(side)}
        self.last_send = self.clock()
        return out

    def text(self, text, side="both"):
        self.sides(side)
        self._require(side, "text")
        for _, client in self.sides(side):
            client.text(text)
        self.last_send = self.clock()

    def reset(self, side="both"):
        self.sides(side)
        self._require(side, "reset")
        for name, client in self.sides(side):
            client.reset()
            self.held.pop(name, None)

    def hold(self, mods, side="both"):
        """Hold modifiers down on each side until `release`."""
        names = hold_modifiers(mods)
        picked = self.sides(side)
        if self.held:
            raise DriveError("modifiers are already held; release them first")
        self._require(side, "hold")
        for name, client in picked:
            self.held[name] = names
            if name == "ref":
                client.hold(names)
            else:
                client.hold(names, sleep=self.sleep)
        self.last_send = self.clock()
        return names

    def release(self):
        """Release every held side. One side's failure does not leave the other side held."""
        errors = []
        for name, client in (("ref", self.ref), ("kuluu", self.kuluu)):
            names = self.held.pop(name, None)
            if names is None:
                continue
            try:
                if name == "ref":
                    client.release(names)
                else:
                    client.release(names, sleep=self.sleep)
            except DriveError as err:
                errors.append(str(err))
        self.last_send = self.clock()
        if errors:
            raise DriveError("; ".join(errors))

    def state(self, side="both", sections=(), degrade=False):
        """Each side's state, plus the normalised scene sections (entities, chat, config) asked for.

        With `degrade`, a section a side cannot read reports {"unavailable": reason}.
        """
        return {name: self._side_state(client, sections, degrade) for name, client in self.sides(side)}

    def state_for_paths(self, side, paths):
        wants_audio = any(path == "audio" or path.startswith("audio.") for path in paths)
        if not wants_audio:
            return self.state(side, pair_state.sections_for(paths))
        if self.audio_capture is None:
            raise pair_audio.AudioUnavailable("calibrate and verify an audio window first")
        ordinary = [path for path in paths if path != "audio" and not path.startswith("audio.")]
        state = self.state(side, pair_state.sections_for(ordinary)) if ordinary else {
            name: {} for name, _ in self.sides(side)
        }
        return {name: {**fields, "audio": self.audio_capture.value(name)} for name, fields in state.items()}

    def audio_mark(self, phase, step):
        if phase == "calibrate":
            self.audio_capture = None
            if set(step["logs"]) != {name for name, _ in self.sides()}:
                raise ValueError("audio logs must cover the attached sides")
            self.audio_capture = pair_audio.AudioCapture(
                step["logs"], step["health"], step.get("cue"), step.get("kuluu_mode", "start"),
            )
        elif self.audio_capture is None:
            raise pair_audio.AudioUnavailable("calibrate the audio window first")
        else:
            self.audio_capture.advance(phase)

    @staticmethod
    def _side_state(client, sections, degrade=False):
        state = client.state()
        if isinstance(client, Reference):
            windows = ref_windows(client.call)
            if windows is not None:
                state = {**state, "windows": windows}
            state = _with_status_server(state, client.call)
        if sections:
            state = {**state, **client.scene(sections, degrade)}
        return state

    def wait(self, expr, side="both", timeout=30.0, interval=0.5, pids=()):
        """Wait on each side in turn under one shared deadline."""
        end = self.clock() + timeout
        out = {}
        sections = pair_state.sections_for([expr])
        for name, client in self.sides(side):
            out[name] = wait_until(lambda c=client: self._side_state(c, sections), expr, max(0.001, end - self.clock()), interval, pids, self.clock, self.sleep)
        return out

    def menu_goto(self, label, reset=True, max_steps=40, mirror_ref=False, settle=0.15):
        """Move the Kuluu menu cursor to the row named `label` and verify it with menu_stack.

        With `reset` it homes the top level to row 0 first. It presses down and reads the row back
        after each press, so a wrapped or skipped row cannot pass. It raises when the label is not
        in the top level. With `mirror_ref` the reference gets the same number of down presses.
        The reference top level is read back after them; `ref.verified` holds only when its row text
        equals `label`, and `ref.reason` says why it does not.
        """
        if not self.kuluu:
            raise DriveError("menu_goto needs the Kuluu side attached")
        self.kuluu.require("key")
        if reset:
            self.kuluu.menu_cursor_reset()
            self.sleep(settle)
        steps = 0
        while True:
            top = pair_state.kuluu_menu_stack(self.kuluu.query).get("top")
            if not top:
                raise DriveError(f"no Kuluu menu is open; cannot go to {label!r}")
            if top["label"] == label:
                break
            length = top["length"] or max_steps
            if steps >= min(max_steps, length):
                raise DriveError(f"menu row {label!r} not found in {top['title']!r} after {steps} presses (row {top['row']}, label {top['label']!r})")
            self.kuluu.keys(["down"], 0.0, 0.12, sleep=self.sleep)
            self.sleep(settle)
            steps += 1
        out = {"kuluu": {"title": top["title"], "row": top["row"], "label": top["label"], "steps": steps, "verified": True}}
        if self.ref:
            ref_steps = self._ref_seek(label, steps, max_steps, settle) if mirror_ref else 0
            seen = pair_state.ref_menu_stack(self.ref.call)["top"] or {}
            out["ref"] = {"title": seen.get("title"), "row": seen.get("row"), "label": seen.get("label"),
                          "verified": seen.get("label") == label}
            if not out["ref"]["verified"]:
                out["ref"]["reason"] = ("the reference reports no row text" if seen.get("label") is None
                                        else "the reference row text differs from the label")
            if mirror_ref and ref_steps:
                out["ref"]["steps"] = ref_steps
        self.last_send = self.clock()
        return out

    GUARDED_LABELS = ("Shut Down", "Log Out")
    # A reference row takes about 1.1 s of key and readback, and a row on root page 2 needs up to 26 presses.
    SEEK_TIMEOUT = 45.0

    def _seek_label(self, side, read, press, label, page_key, timeout, settle):
        """Seek `label` on one side by reading the cursor label after every key.

        It scans down one lap of the current page. When the label is absent it presses `page_key`
        and scans again. It stops with an error that names the reached label when the page key
        lands on a row already seen, when a page shows no row text, or at the deadline. It sends
        only down and page keys, never Enter, so a Shut Down or Log Out row is never confirmed.
        """
        end = self.clock() + timeout
        seen, presses, paged = set(), 0, 0

        def top():
            got = read()
            if not got:
                raise DriveError(f"{side}: no menu is open; cannot seek {label!r}")
            return got

        def fail(why, at):
            read_rows = ", ".join(sorted(repr(row) for row in seen))
            raise DriveError(f"{side}: menu row {label!r} not reached ({why}); cursor on {at.get('label')!r} "
                             f"(row {at.get('row')}, {at.get('title')!r}) after {presses} presses, {paged} page keys; "
                             f"rows read: {read_rows}")
        at = top()
        while True:
            lap = (at.get("length") or 0) + 1
            for _ in range(lap):
                if at.get("label") is None:
                    fail("the side reports no row text", at)
                if at["label"] == label:
                    return {"title": at.get("title"), "row": at.get("row"), "label": at["label"],
                            "presses": presses, "page_keys": paged, "verified": True}
                seen.add(at["label"])
                if self.clock() >= end:
                    fail("deadline", at)
                press(["down"])
                self.sleep(settle)
                presses += 1
                at = top()
            before = at.get("label")
            if self.clock() >= end:
                fail("deadline", at)
            press([page_key])
            self.sleep(settle)
            presses += 1
            paged += 1
            at = top()
            if at.get("label") in seen and paged >= 2:
                fail("paging only reaches rows already seen", at)
            if at.get("label") == before and paged >= 2:
                fail("the page key did not move the cursor", at)

    # (Kuluu label, reference label) pairs where the reference shows an internal name.
    MENU_LABEL_ALIASES = (("Bazaar", "Set Bazaar"), ("Macros", "MacroPalette"), ("Magic", "Magic List"))

    @classmethod
    def menu_side_labels(cls, label, kuluu_label=None, reference_label=None):
        """Return the (Kuluu, reference) row labels for one seek, refusing guarded labels.

        Each side uses `label` unless the built-in alias table maps it. An explicit per-side
        override wins over both. Shut Down and Log Out are refused on every name involved.
        """
        kul = ref = label
        for kuluu_name, ref_name in cls.MENU_LABEL_ALIASES:
            if label in (kuluu_name, ref_name):
                kul, ref = kuluu_name, ref_name
                break
        kul = kuluu_label if kuluu_label is not None else kul
        ref = reference_label if reference_label is not None else ref
        for name in (label, kul, ref):
            if name in cls.GUARDED_LABELS:
                raise DriveError(f"menu_seek refuses to target {name!r}")
        return kul, ref

    def menu_seek(self, label, page_key="left", timeout=SEEK_TIMEOUT, settle=0.15, side="both",
                  kuluu_label=None, reference_label=None):
        """Put each side's top-level menu cursor on its row label, paging when needed.

        Unlike menu_goto it does not wrap at one page: it reads the row label after each key on
        each side (so the sides need not start on the same row) and presses `page_key` to reach
        the other root-menu page. Left reaches root-menu page 2 on both clients. The sides may
        use different labels: `kuluu_label` and `reference_label` override `label` per side, and
        the alias table covers known renames. It refuses the Shut Down and Log Out labels as
        targets and never presses Enter.
        """
        kul_label, ref_label = self.menu_side_labels(label, kuluu_label, reference_label)
        out = {}
        if side in ("both", "kuluu") and self.kuluu:
            self.kuluu.require("key")
            out["kuluu"] = self._seek_label(
                "kuluu", lambda: pair_state.kuluu_menu_stack(self.kuluu.query).get("top"),
                lambda names: self.kuluu.keys(names, 0.0, 0.12, sleep=self.sleep), kul_label, page_key, timeout, settle)
        if side in ("both", "ref") and self.ref:
            out["ref"] = self._seek_label(
                "ref", lambda: pair_state.ref_menu_stack(self.ref.call).get("top"),
                lambda names: self.ref.keys(names), ref_label, page_key, timeout, settle)
        if not out:
            raise DriveError("menu_seek needs an attached side")
        self.last_send = self.clock()
        return out

    def _editors(self):
        """Both sides' editor readings, raising when either cannot be read."""
        read = {"kuluu": pair_state.kuluu_color_editor(self.kuluu.query)}
        if self.ref:
            read["ref"] = pair_state.ref_color_editor(self.ref.call)
        return read

    def _press(self, key, expect, side="both", settled=()):
        """Send one key, read both editors back, and require the same focus and the same settled levels.

        `expect(reading)` is checked on the Kuluu reading, or on the reference reading when only
        the reference was pressed, so a key that did nothing is caught. `settled` lists the channel
        indexes already set, which must agree between the sides.
        """
        self.key([key], side=side)
        self.sleep(0.15)
        read = self._editors()
        if "ref" in read:
            ref, kul = read["ref"], read["kuluu"]
            if ref["focus"] != kul["focus"] or any(ref["rgb"][i] != kul["rgb"][i] for i in settled):
                raise StateMismatch(json.dumps({"after_key": key, **read}))
        checked = read["ref"] if side == "ref" else read["kuluu"]
        if not expect(checked):
            raise StateMismatch(json.dumps({"after_key": key, "unexpected": checked, "side": side}))
        return read

    def font_color_set(self, row, rgb, apply=False, reset=True):
        """Edit the Font Colors list row `row` to `rgb` (0..255), reading both editors back after every key.

        Both sides must have the Font Colors list open. Neither reports row text there, so `row` is a
        label from FONT_COLOR_ROWS or a number. Both cursors must start on row 0 of the list
        (Kuluu menu_cursor_reset wraps to the last row there, so `reset` is ignored). Both then
        press down to the row. Focus keys go to both sides and must leave the same focus.
        The sides can start at different levels, so each side steps its own bar to the goal one
        press at a time, and the bars of finished channels must agree.
        """
        if not self.kuluu:
            raise DriveError("font-color-set needs the Kuluu side attached")
        goal = [level_of(v) for v in rgb]
        index = font_color_row(row)
        if index:
            self.key(["down"] * index)
            self.sleep(0.15)
        self.key(["enter"])
        self.sleep(0.2)
        read = self._editors()
        steps = 0
        settled = []
        for channel, level in zip(EDITOR_CHANNELS, goal):
            at = EDITOR_CHANNELS.index(channel)
            for key in focus_keys(read["kuluu"]["focus"], channel):
                read = self._press(key, lambda r: True, settled=settled)
                steps += 1
            if read["kuluu"]["focus"] != channel:
                raise StateMismatch(json.dumps({"want_focus": channel, "got": read["kuluu"]}))
            read = self._press("enter", lambda r: r["grabbed"], settled=settled)
            while True:
                pending = [side for side, got in read.items() if got["rgb"][at] != level]
                if not pending:
                    break
                for side in pending:
                    now = read[side]["rgb"][at]
                    key = "right" if now < level else "left"
                    want = now + (1 if key == "right" else -1)
                    read = self._press(key, lambda r, w=want: r["rgb"][at] == w, side=side, settled=settled)
                    steps += 1
            settled.append(at)
            read = self._press("escape", lambda r: not r["grabbed"], settled=settled)
        if apply:
            read = self._press("right", lambda r: r["focus"] == "OK", settled=settled)
            self.key(["enter"])
        return {"row": row, "levels": goal, "steps": steps, "editor": None if apply else read["kuluu"],
                "applied": apply, "ref_verified": bool(self.ref), "ref_editor": None if apply else read.get("ref")}

    def _ref_seek(self, label, steps, max_steps, settle):
        """Press down on the reference until its top row text equals `label`. Returns the presses.

        The reference cursor is not homed and its rows can skip, so a fixed press count from Kuluu
        misses. When the reference reports no row text, it sends `steps` blind presses instead.
        """
        seen = pair_state.ref_menu_stack(self.ref.call)["top"] or {}
        if seen.get("label") is None:
            if steps:
                self.ref.keys(["down"] * steps)
                self.sleep(settle)
            return steps
        presses = 0
        limit = min(max_steps, (seen.get("length") or max_steps) + 1)
        while seen.get("label") != label and presses < limit:
            self.ref.keys(["down"])
            self.sleep(settle)
            presses += 1
            seen = pair_state.ref_menu_stack(self.ref.call)["top"] or {}
        return presses

    def side_values(self, side, specs):
        index = 1 if side == "ref" else 2
        paths = [parse_path_spec(spec) for spec in specs]
        state = self.state_for_paths(side, [path[index] for path in paths])[side]
        values = {}
        for spec, path in zip(specs, paths):
            value = lookup(state, path[index])
            if isinstance(spec, dict) and "contains" in spec:
                value = contains_text(value, spec["contains"])
            values[path[0]] = value
        return values

    def preflight(self, time_tol=0.1, focal_tol=1.0, strict=False, match_focal=False):
        """Read the setup fields that most often differ between the sides and compare them.

        `time_tol` is Vana'diel hours; `focal_tol` is reference focal units. A field a side cannot read is
        `unavailable`, which fails only with `strict`. Both sides must be attached. With `match_focal`,
        Kuluu takes the reference focal first: the reference restores each character's saved zoom, and a
        verification launch of Kuluu starts with no saved zoom
        (docs/zone-in-focal-rule-observations-20261222.json).
        """
        if not (self.ref and self.kuluu):
            raise DriveError("preflight needs both sides attached (--ref-port and --agent or --key-drive)")
        ref_values = ref_preflight(self.ref)
        if match_focal and not isinstance(ref_values["focal"], Unavailable):
            self.kuluu.drive([{"camera": {"focal": ref_values["focal"]}}, 0.3])
        rows = preflight_rows(ref_values, kuluu_preflight(self.kuluu), time_tol, focal_tol)
        bad = [r["field"] for r in rows if r["status"] == "differ" or (strict and r["status"] == "unavailable")]
        return {"ok": not bad, "failed": bad, "rows": rows}

    def compare(self, specs, loose=False, require_match=False, tol=0.0):
        """Read each path on both sides now and report the differences. `tol` is the allowed numeric gap."""
        diffs = diff_values(self.side_values("ref", specs), self.side_values("kuluu", specs), loose, tol, specs)
        result = {"match": not diffs, "paths": len(specs), "diffs": diffs}
        if diffs and require_match:
            raise StateMismatch(json.dumps(result))
        return result

    def golden(self, name, specs=None, loose=False, require_match=False, directory=None, note="", tol=0.0,
               from_record=None, check=False, side="both"):
        """Record the reference side, or check Kuluu against an earlier record.

        With the reference attached it writes the golden, then compares Kuluu when that is attached too.
        With only Kuluu attached it loads the golden and compares, so a re-check needs no reference client.
        With `from_record` it writes the golden from a stored observation and reads no reference client.
        With `check` it writes nothing: it compares each attached `side` with the golden and raises
        StateMismatch on a difference. `side` applies to `check` only.
        """
        path = golden_path(name, directory)
        if check:
            if from_record is not None:
                raise DriveError("--check compares and never writes; do not pass a record spec with it")
            return self._check_golden(path, loose, tol, side)
        if from_record is not None:
            if specs or loose or tol or note:
                raise DriveError("a record spec gives the paths, loose, tol and note; do not pass them with it")
            built = golden_from_record(from_record)
            write_golden(path, name, **built)
            specs, values, loose, tol = built["specs"], built["values"], built["loose"], built["tol"]
            mode = "from-record"
        elif self.ref:
            if not specs:
                raise DriveError("recording a golden needs paths")
            values = self.side_values("ref", specs)
            write_golden(path, name, specs, values, loose, tol, note)
            mode = "record"
        else:
            specs, values, loose, tol = load_golden(path, loose, tol)
            mode = "check"
        result = {"mode": mode, "golden": str(path)}
        if self.kuluu:
            diffs = diff_values(values, self.side_values("kuluu", specs), loose, tol, specs)
            result.update(match=not diffs, paths=len(specs), diffs=diffs)
            if diffs and require_match:
                raise StateMismatch(json.dumps(result))
        return result

    def _check_golden(self, path, loose, tol, side):
        specs, values, loose, tol = load_golden(path, loose, tol)
        diffs = []
        sides = [name for name, _ in self.sides(side)]
        for name in sides:
            for diff in diff_values(values, self.side_values(name, specs), loose, tol, specs):
                diffs.append({"side": name, "path": diff["path"], "golden": diff["ref"], "live": diff["kuluu"],
                              "missing": ["golden" if s == "ref" else "live" for s in diff["missing"]]})
        result = {"mode": "check", "golden": str(path), "sides": sides, "match": not diffs, "paths": len(specs),
                  "diffs": diffs}
        if diffs:
            raise StateMismatch(json.dumps(result))
        return result

    def capture(self, out_dir, name, settle=None, expect_change=False, min_luma=DARK_LUMA, max_skew=None, retries=2):
        """Capture one frame from each attached side, then check both are usable.

        It waits until `settle` seconds (default 0.6) after the last send. It retries when a frame is
        dark, flat, identical to the previous one (with expect_change), or the two frames are more than
        the skew limit apart, measured between per-side capture midpoints. An explicit `max_skew` is the limit.
        Otherwise it is max(MAX_PAIR_SKEW, slowest side latency + SKEW_MARGIN), because the sides are
        captured one after the other and a slow frame on either side moves the midpoints apart.
        A side capture slower than MAX_CAPTURE_LATENCY fails as a stall.
        The report records each side's latency, midpoint and the measured skew.
        Kuluu comes from key-drive screenshots, the reference from its control capture.
        """
        Path(out_dir).mkdir(parents=True, exist_ok=True)
        delay = self.last_send + (SETTLE_AFTER_SEND if settle is None else settle) - self.clock()
        # Where this call's seconds went, for trial_timing; retries add up.
        spent = self.capture_timing = {"settle_s": max(0.0, delay), "shot_ref_s": 0.0, "shot_kuluu_s": 0.0,
                                       "inspect_s": 0.0, "attempts": 0}
        if delay > 0:
            self.sleep(delay)
        report = {"name": name, "attempts": 0, "sides": {}}
        for attempt in range(retries + 1):
            report["attempts"] = spent["attempts"] = attempt + 1
            problems, times = [], {}
            for side, client in self.sides("both"):
                png = str(Path(out_dir) / f"{name}_{side}.png")
                t0 = self.clock()
                client.screenshot(png) if side == "ref" else client.screenshot(png, clock=self.clock, sleep=self.sleep)
                t1 = self.clock()
                info = inspect_frame(png)
                spent[f"shot_{side}_s"] += t1 - t0
                spent["inspect_s"] += self.clock() - t1
                times[side] = (t0 + t1) / 2
                info.update(path=png, t_start=t0, t_done=t1, latency=t1 - t0, t_mid=times[side])
                if t1 - t0 > MAX_CAPTURE_LATENCY:
                    problems.append(f"{side} capture took {t1 - t0:.2f}s (stall)")
                if info["mean_luma"] < min_luma:
                    problems.append(f"{side} frame is dark (mean luma {info['mean_luma']:.1f})")
                elif info["spread"] == 0:
                    problems.append(f"{side} frame is flat")
                if expect_change and self.last_hash.get(side) == info["sha1"]:
                    problems.append(f"{side} frame is identical to the previous capture (stale)")
                self.last_hash[side] = info["sha1"]
                report["sides"][side] = info
            if len(times) == 2:
                skew = abs(times["ref"] - times["kuluu"])
                limit = max_skew
                if limit is None:
                    slowest = max(report["sides"][side]["latency"] for side in times)
                    limit = max(MAX_PAIR_SKEW, slowest + SKEW_MARGIN)
                report.update(skew=skew, max_skew=limit)
                if skew > limit:
                    problems.append(f"frames are {skew:.2f}s apart (limit {limit:.2f})")
            report["problems"] = problems
            report["ok"] = not problems
            if not problems:
                break
        return report

    def walk(self, waypoints, side="both", out=None, name="walk", motionlog=None, params=None,
             walk_key="numpad8", require_arrival=False):
        """Walk the waypoints on each attached side at the same time with waypoint_walk.py.

        Returns {side: result}. Each side's trace goes to OUT/NAME_SIDE.json when `out` is set.
        A stop short of the route is an observation, not a drive error, unless `require_arrival`.
        """
        import concurrent.futures
        import dataclasses
        import waypoint_walk  # imported here: waypoint_walk imports this module
        try:
            route = [waypoint_walk.parse_waypoint(w) if isinstance(w, str) else [float(w[0]), float(w[1])]
                     for w in waypoints]
            limits = waypoint_walk.Params(**(params or {}))
            limits.check()
        except (waypoint_walk.WalkError, TypeError, ValueError, IndexError) as err:
            raise DriveError(f"walk: {err}")
        jobs = {}
        for side_name, client in self.sides(side):
            if side_name == "ref":
                conn = {"port": client.port, "motionlog": motionlog, "walk_key": walk_key}
            else:
                if not client.key_port:
                    raise DriveError("no Kuluu key-drive port (--key-drive or FFXI_KEY_DRIVE)")
                if client.holding:
                    raise DriveError("walk opens its own key-drive connection; release the held modifiers first")
                conn = {"key_drive": client.key_port, "walk_key": walk_key}
            jobs[side_name] = conn
        results = {}
        with concurrent.futures.ThreadPoolExecutor(max_workers=len(jobs)) as pool:
            futures = {s: pool.submit(waypoint_walk.run_side, s, conn, route, dataclasses.replace(limits))
                       for s, conn in jobs.items()}
            for side_name, future in futures.items():
                try:
                    trace = future.result()
                except (waypoint_walk.WalkError, OSError) as err:
                    raise DriveError(f"walk on {side_name}: {err}")
                result = dict(trace["result"])
                if out:
                    path = Path(out) / f"{name}_{side_name}.json"
                    waypoint_walk.write_trace(trace, path)
                    result["trace"] = str(path)
                results[side_name] = result
        self.last_send = self.clock()
        missed = {s: r["status"] for s, r in results.items() if r["status"] != "arrived"}
        if missed and require_arrival:
            raise StateMismatch(json.dumps({"walk": results}))
        return results


# --- script mode -------------------------------------------------------------------------------

def run_step(pair, step):
    verb, side = step.get("do"), step.get("side", "both")
    if verb == "key":
        warning = None if step.get("no_menu") else pair.await_menu_for_arrow(step["keys"], side)
        pair.key(step["keys"], side, step.get("hold", 0.0), step.get("gap", 0.12))
        pair.enter_pending = [parse_key(k) for k in step["keys"][-1:]] == [([], "enter")]
        result = {"sent_mono": {name: round(t, 6) for name, t in pair.sent_mono.items()}}
        if warning:
            result["warning"] = warning
        return result
    elif verb == "chat":
        return {"routes": pair.chat(step["line"], side, step.get("ref_line"), step.get("kuluu_line"), step.get("route", "auto"))}
    elif verb == "slash":
        return {"slash": pair.slash(step["line"], side, step.get("ref_line"), step.get("kuluu_line"), step.get("route", "auto"),
                                    float(step.get("timeout", 8)), float(step.get("settle", 1.0)))}
    elif verb == "face":
        return {"face": pair.face(*(float(step[k]) for k in ("x", "y", "z", "tx", "tz")), side)}
    elif verb == "hold-mob":
        return {"hold_mob": pair.hold_mob(int(step["id"]), *(float(step[k]) for k in ("x", "y", "z")),
                                          step.get("side", "ref"))}
    elif verb == "target":
        return {"target": pair.target(step_selector(step), side)}
    elif verb == "text":
        pair.text(step["text"], side)
    elif verb == "reset":
        pair.reset(side)
    elif verb == "hold":
        return {"held": pair.hold(step["mods"], side)}
    elif verb == "release":
        pair.release()
    elif verb == "sleep":
        pair.sleep(float(step["s"]))
    elif verb == "audio":
        pair.audio_mark(step["phase"], step)
    elif verb == "state":
        state = pair.state_for_paths(side, [step["path"]] if step.get("path") else [])
        if step.get("path"):
            state = {k: (None if (v := lookup(s, step["path"])) is MISSING else v) for k, s in state.items()}
        return {"state": state}
    elif verb == "wait":
        return {"met": pair.wait(step["expr"], side, float(step.get("timeout", 30)), float(step.get("interval", 0.5)))}
    elif verb == "capture":
        report = pair.capture(step.get("out", "."), step["name"], step.get("settle"), step.get("expect_change", False),
                              max_skew=step.get("max_skew"))
        if not report["ok"]:
            raise CaptureNotFresh("; ".join(report["problems"]))
        return {"capture": report}
    elif verb == "compare":
        return {"compare": pair.compare(step["paths"], step.get("loose", False), step.get("require_match", False), step.get("tol", 0.0))}
    elif verb == "golden":
        return {"golden": pair.golden(step["name"], step.get("paths"), step.get("loose", False),
                                      step.get("require_match", False), step.get("dir"), step.get("note", ""), step.get("tol", 0.0),
                                      step.get("from_record"), step.get("check", False), side)}
    elif verb == "menu_goto":
        return {"menu_goto": pair.menu_goto(step["label"], step.get("reset", True), step.get("max_steps", 40), step.get("mirror_ref", False))}
    elif verb == "menu_seek":
        return {"menu_seek": pair.menu_seek(step["label"], step.get("page_key", "left"), step.get("timeout", Pair.SEEK_TIMEOUT), side=step.get("side", "both"),
                                            kuluu_label=step.get("kuluu_label"), reference_label=step.get("reference_label"))}
    elif verb == "font_color_set":
        return {"font_color_set": pair.font_color_set(step["row"], step["rgb"], step.get("apply", False), step.get("reset", True))}
    elif verb == "walk":
        return {"walk": pair.walk(step["waypoints"], side, step.get("out"), step.get("name", "walk"),
                                  step.get("motionlog"), step.get("params"), step.get("walk_key", "numpad8"),
                                  step.get("require_arrival", False))}
    elif verb == "note":
        pass
    else:
        raise DriveError(f"unknown step verb {verb!r}")
    return {}


def step_selector(step):
    """The {"id": N} or {"index": N} a target step names."""
    picked = {key: int(step[key]) for key in ("id", "index") if key in step}
    if len(picked) != 1:
        raise DriveError("target takes exactly one of id, index")
    return picked


def error_code(err):
    return {WaitTimeout: EXIT_TIMEOUT, ProducerDied: EXIT_DEAD, CaptureNotFresh: EXIT_STALE,
            StateMismatch: EXIT_MISMATCH}.get(type(err), EXIT_ERROR)


STEP_FIELDS = {
    "key": ("keys",), "chat": ("line",), "slash": ("line",), "face": ("x", "y", "z", "tx", "tz"),
    "hold-mob": ("id", "x", "y", "z"), "target": (), "text": ("text",), "reset": (), "hold": ("mods",), "release": (),
    "sleep": ("s",), "audio": ("phase",), "state": (), "wait": ("expr",), "capture": ("name",),
    "compare": ("paths",), "golden": ("name",), "menu_goto": ("label",), "menu_seek": ("label",),
    "font_color_set": ("row", "rgb"), "walk": ("waypoints",), "note": (),
}


def check_script(lines):
    """Parse steps without a client. Return one "line N: cause" string per bad step."""
    problems, held = [], False
    for number, raw in enumerate(lines, 1):
        raw = raw.strip()
        if not raw or raw.startswith("#"):
            continue
        try:
            step = json.loads(raw)
            verb, side = step.get("do"), step.get("side", "both")
            if verb not in STEP_FIELDS:
                raise DriveError(f"unknown step verb {verb!r}")
            missing = [f for f in STEP_FIELDS[verb] if f not in step]
            if missing:
                raise DriveError(f"{verb} lacks {', '.join(missing)}")
            if side not in ("both", "ref", "kuluu"):
                raise DriveError(f"side must be ref, kuluu or both, not {side!r}")
            if verb == "key":
                for name in step["keys"]:
                    if side != "ref":
                        kuluu_key(name)
                    if side != "kuluu":
                        ref_key(name)
            elif verb == "target":
                step_selector(step)
            elif verb == "wait":
                predicate(step["expr"])
            elif verb == "hold":
                hold_modifiers(step["mods"])
                if held:
                    raise DriveError("hold without a release of the previous hold")
                held = True
            elif verb in ("release", "reset"):
                held = False
            elif verb == "walk" and held:
                raise DriveError("walk is refused while modifiers are held")
        except (ValueError, TypeError, AttributeError, DriveError) as err:
            problems.append(f"line {number}: {err}")
    return problems


def run_script(pair, lines, emit=print):
    """Run JSON-line steps in order. Return 0, or the exit code of the first failed required step.
    Held modifiers are released when the script ends, on success or failure."""
    try:
        return _run_steps(pair, lines, emit)
    finally:
        if pair.held:
            try:
                pair.release()
            except DriveError as err:
                print(f"pair_drive: release failed: {err}", file=sys.stderr)


def _run_steps(pair, lines, emit):
    code = EXIT_OK
    started = time.monotonic()
    steps = 0
    for number, raw in enumerate(lines, 1):
        raw = raw.strip()
        if not raw or raw.startswith("#"):
            continue
        steps += 1
        t0 = time.monotonic()
        try:
            step = json.loads(raw)
            result = {"step": number, "do": step.get("do"), "ok": True, **run_step(pair, step)}
        except (ValueError, KeyError, TypeError, AttributeError) as err:
            step, result = {}, {"step": number, "ok": False, "error": f"bad step: {err!r}"}
            code = EXIT_USAGE
        except (DriveError, pair_state.SceneUnavailable, pair_audio.AudioUnavailable) as err:
            result = {"step": number, "do": step.get("do"), "ok": False, "error": str(err)}
            code = error_code(err)
        result["dt"] = round(time.monotonic() - t0, 3)
        spent = _timing_fields(pair.capture_timing) if result.get("do") == "capture" else {}
        trial_timing.record("step", result["dt"], verb=result.get("do") or "-", ok=result["ok"], **spent)
        emit(json.dumps(result))
        if not result["ok"] and not step.get("optional"):
            trial_timing.record("script", time.monotonic() - started, steps=steps, ok=False)
            return code
        if not result["ok"]:
            code = EXIT_OK
    trial_timing.record("script", time.monotonic() - started, steps=steps, ok=True)
    return code


# --- event key replay --------------------------------------------------------------------------

def parse_schedule(data):
    """Check a key schedule and return it with `keys` as (t, key) pairs, `t` in seconds after the start send."""
    if not isinstance(data, dict):
        raise DriveError("a key schedule is a JSON object")
    event = data.get("event")
    if not isinstance(event, dict) or not all(isinstance(event.get(f), int) for f in ("zone", "id")):
        raise DriveError("schedule event needs integer zone and id")
    start = data.get("start")
    if not isinstance(start, str) or not start.strip():
        raise DriveError("schedule start must be the chat line that starts the event")
    setup = data.get("setup", [])
    if not isinstance(setup, list):
        raise DriveError("schedule setup must be a list of script steps")
    problems = check_script([json.dumps(step) for step in setup])
    if problems:
        raise DriveError("schedule setup: " + "; ".join(problems))
    keys = []
    for number, entry in enumerate(data.get("keys") or [], 1):
        t, key = (entry.get("t"), entry.get("key")) if isinstance(entry, dict) else (None, None)
        if isinstance(t, bool) or not isinstance(t, (int, float)) or not 0 <= t < math.inf or not isinstance(key, str):
            raise DriveError(f"schedule key {number} needs a time t of 0 or more and a key name")
        if keys and t <= keys[-1][0]:
            raise DriveError(f"schedule key {number} at {t} s is not after the key before it")
        parse_key(key)
        keys.append((float(t), key))
    if not keys:
        raise DriveError("schedule has no keys")
    mark = data.get("mark")
    if mark is not None:
        text, at = (mark.get("chat"), mark.get("t")) if isinstance(mark, dict) else (None, None)
        if not isinstance(text, str) or not text.strip() or isinstance(at, bool) or not isinstance(at, (int, float)):
            raise DriveError("schedule mark needs a chat text and its time t on the key clock")
        if not 0 <= at < keys[0][0]:
            raise DriveError(f"schedule mark at {at} s must be before the first key")
    return {"event": event, "setup": setup, "start": start, "keys": keys, "mark": mark}


def load_schedule(path):
    try:
        data = json.loads(Path(path).read_text())
    except (OSError, ValueError) as err:
        raise DriveError(f"key schedule {path}: {err}")
    return parse_schedule(data)


MARK_POLL = 0.1


def await_mark(pair, client, since, text, timeout):
    """Poll the chat log from `since` until a line holds `text`; return the clock reading then."""
    deadline = pair.clock() + timeout
    while True:
        lines, since = client.chat_after(since)
        if any(text in (line["text"] or "") for line in lines):
            return pair.clock()
        if pair.clock() >= deadline:
            raise DriveError(f"no chat line with {text!r} within {timeout} s of the start line")
        pair.sleep(MARK_POLL)


def replay_keys(pair, schedule, side="both", setup=True, max_late=0.5, emit=print, anchor="send", mark_timeout=120.0):
    """Start the schedule's event and send its keys at their times. Each side runs on its own thread and
    clock, so one side's send latency does not shift the other side's keys.

    `anchor="send"` counts the key times from the start line's send. `anchor="mark"` counts them from the
    first chat line that holds the schedule's `mark.chat` on that side, which stands at `mark.t` on the key
    clock, so a slow participant load does not move the keys against the event."""
    sides = pair.sides(side)
    mark = schedule.get("mark")
    if anchor == "mark" and not mark:
        raise DriveError("the schedule has no mark to anchor on")
    for name, _ in sides:
        for _, key in schedule["keys"]:
            (ref_key if name == "ref" else kuluu_key)(key)
    pair._require(side, "key")
    pair._require(side, "chat", schedule["start"])
    for step in schedule["setup"] if setup else []:
        run_step(pair, {**step, "side": side})
    late_keys, errors = [], []
    # The stacked-actor probe takes control round trips, so it runs before the clock starts, not at a key's time.
    for name, client in sides:
        if name == "ref":
            client.guard_keys([key for _, key in schedule["keys"]])

    def run(name, client):
        try:
            since = client.chat_mark() if anchor == "mark" else None
            started = pair.clock()
            client.chat(schedule["start"], "auto", sleep=pair.sleep)
            if anchor == "mark":
                seen = await_mark(pair, client, since, mark["chat"], mark_timeout)
                emit(json.dumps({"side": name, "mark": mark["chat"], "after_start": round(seen - started, 3)}))
                started = seen - mark["t"]
            for t, key in schedule["keys"]:
                delay = started + t - pair.clock()
                if delay > 0:
                    pair.sleep(delay)
                late = round(pair.clock() - started - t, 3)
                if name == "ref":
                    client.keys([key], guard=False)
                else:
                    client.keys([key], sleep=pair.sleep)
                if late > max_late:
                    late_keys.append(f"{name} {key} at {t} s was {late} s late")
                emit(json.dumps({"side": name, "t": t, "key": key, "late": late}))
        except DriveError as err:
            errors.append(err)

    threads = [threading.Thread(target=run, args=s, daemon=True) for s in sides]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    if errors:
        raise errors[0]
    if late_keys:
        raise DriveError("the run does not match the schedule: " + "; ".join(late_keys))


# --- command line ------------------------------------------------------------------------------

def key_drive_port(spec):
    """The port of an FFXI_KEY_DRIVE value. Kuluu accepts `PORT`, `:PORT`, or `HOST:PORT`."""
    return spec.rpartition(":")[2] if spec else spec


def build_pair(args):
    ref_port = args.ref_port or os.environ.get("XI_CONTROL_PORT")
    agent = args.agent or os.environ.get("FFXI_AGENT_LISTEN")
    key_port = args.key_drive or key_drive_port(os.environ.get("FFXI_KEY_DRIVE"))
    if agent == "auto":
        agent = None
    ref = Reference(ref_port) if ref_port else None
    expected = getattr(args, "ref_character", None) or os.environ.get("XI_CONTROL_CHARACTER")
    if ref and expected and args.side != "kuluu":
        refusal = client_pacing.character_refusal(ref.state(), ref.port, expected)
        if refusal:
            raise DriveError(refusal)
    kuluu = Kuluu(agent, key_port) if (agent or key_port) else None
    return Pair(ref, kuluu)


def build_parser():
    # The connection flags work before or after the verb; SUPPRESS keeps a value given first.
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--ref-port", type=int, default=argparse.SUPPRESS)
    common.add_argument("--ref-character", default=argparse.SUPPRESS,
                        help="refuse unless the reference on the control port is in zone as this character")
    common.add_argument("--agent", default=argparse.SUPPRESS)
    common.add_argument("--key-drive", type=int, default=argparse.SUPPRESS)
    common.add_argument(world_state_guard.OVERRIDE_FLAG, action="store_true", default=argparse.SUPPRESS,
                        help="send !addtime, !setweather and SetTimeOffset lines to a client on shared xi-trial")
    common.add_argument("--side", choices=("ref", "kuluu", "both"), default=argparse.SUPPRESS)
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter, parents=[common])
    sub = p.add_subparsers(dest="verb", required=True)
    k = sub.add_parser("key", parents=[common])
    k.add_argument("keys", nargs="+")
    k.add_argument("--hold", type=float, default=0.0)
    k.add_argument("--gap", type=float, default=0.12)
    c = sub.add_parser("chat", parents=[common])
    c.add_argument("line")
    c.add_argument("--ref-line")
    c.add_argument("--kuluu-line")
    c.add_argument("--route", default="auto")
    sl = sub.add_parser("slash", parents=[common])
    sl.add_argument("line")
    sl.add_argument("--ref-line")
    sl.add_argument("--kuluu-line")
    sl.add_argument("--route", default="auto")
    sl.add_argument("--timeout", type=float, default=8.0)
    sl.add_argument("--settle", type=float, default=1.0)
    fc = sub.add_parser("face", parents=[common])
    for name in ("x", "y", "z", "tx", "tz"):
        fc.add_argument(name, type=float)
    hm = sub.add_parser("hold-mob", parents=[common])
    hm.add_argument("id", type=int)
    for name in ("x", "y", "z"):
        hm.add_argument(name, type=float)
    tg = sub.add_parser("target", parents=[common], help="select an actor by server id or zone index")
    tg.add_argument("id", type=int)
    tg.add_argument("--index", action="store_true", help="read ID as a zone index (ActIndex)")
    sub.add_parser("text", parents=[common]).add_argument("text")
    s = sub.add_parser("state", parents=[common])
    s.add_argument("--path")
    s.add_argument("--scene", action="store_true", help="add the entities, chat, config, menu_stack and cursor sections")
    w = sub.add_parser("wait", parents=[common])
    w.add_argument("expr")
    w.add_argument("--timeout", type=float, required=True)
    w.add_argument("--interval", type=float, default=0.5)
    w.add_argument("--pid", type=int, action="append", default=[])
    cp = sub.add_parser("capture", parents=[common])
    cp.add_argument("--out", required=True)
    cp.add_argument("--name", default="pair")
    cp.add_argument("--settle", type=float)
    cp.add_argument("--expect-change", action="store_true")
    cp.add_argument("--max-skew", type=float, help="seconds between side midpoints; default max(0.3, slowest side latency + 0.1)")
    cm = sub.add_parser("compare", parents=[common], help="diff state paths across both sides")
    cm.add_argument("--path", action="append", required=True,
                    help='P, REF_PATH=KULUU_PATH, or a JSON spec such as {"name":"n","path":"chat","contains":"text"}; repeatable')
    cm.add_argument("--loose", action="store_true", help="fold case and whitespace in strings")
    cm.add_argument("--require-match", action="store_true")
    cm.add_argument("--tol", type=float, default=0.0, help="numbers differing by at most this match")
    pf = sub.add_parser("preflight", parents=[common], help="compare setup fields of both sides before a paired trial")
    pf.add_argument("--time-tol", type=float, default=0.1, help="Vana'diel hours the clocks may differ (default 0.1, about 15 s)")
    pf.add_argument("--focal-tol", type=float, default=1.0, help="reference focal units the cameras may differ")
    pf.add_argument("--strict", action="store_true", help="fail on a field a side cannot report")
    pf.add_argument("--match-focal", action="store_true",
                    help="set the Kuluu view zoom to the reference focal before comparing (each reference character restores its saved zoom)")
    g = sub.add_parser("golden", parents=[common], help="record reference state, or check Kuluu against it")
    g.add_argument("name")
    g.add_argument("--path", action="append", help="as for compare; needed to record; ignored on check")
    g.add_argument("--loose", action="store_true")
    g.add_argument("--require-match", action="store_true")
    g.add_argument("--check", action="store_true",
                   help="compare each attached --side with the stored golden; never write it; exit 6 on a difference")
    g.add_argument("--tol", type=float, default=0.0)
    g.add_argument("--dir")
    g.add_argument("--note", default="")
    g.add_argument("--from-record", metavar="SPEC",
                   help="JSON file that names a stored observation record, its paths and values; builds the golden with no reference")
    ms = sub.add_parser("menu-seek", parents=[common], help="seek a menu row label on each side, paging when needed")
    ms.add_argument("label")
    ms.add_argument("--page-key", default="left")
    ms.add_argument("--timeout", type=float, default=Pair.SEEK_TIMEOUT)
    ms.add_argument("--kuluu-label", help="Kuluu row label, overriding LABEL on the Kuluu side")
    ms.add_argument("--reference-label", help="reference row label, overriding LABEL on the reference side")
    mg = sub.add_parser("menu-goto", parents=[common], help="move the Kuluu menu cursor to a row label and verify it")
    mg.add_argument("label")
    mg.add_argument("--no-reset", action="store_true", help="start from the current row")
    mg.add_argument("--max-steps", type=int, default=40)
    mg.add_argument("--mirror-ref", action="store_true", help="send the same down presses to the reference, unverified")
    fc = sub.add_parser("font-color-set", parents=[common], help="step the Font Colors editor sliders to R G B with readback")
    fc.add_argument("row", metavar="CHANNEL", help="the Font Colors list row label, for example Tell")
    fc.add_argument("rgb", type=int, nargs=3, metavar=("R", "G", "B"))
    fc.add_argument("--apply", action="store_true", help="press OK at the end")
    fc.add_argument("--no-reset", action="store_true", help="start from the current list row")
    pd = sub.add_parser("pad", parents=[common], help="hold a synthetic Kuluu gamepad button, then release it")
    pd.add_argument("button")
    pd.add_argument("seconds", type=float, nargs="?", default=0.1)
    rk = sub.add_parser("replay-keys", parents=[common], help="start an event and send its recorded key schedule")
    rk.add_argument("schedule", help="JSON key schedule, for example docs/trial-goldens/event-36-ceizak-keys.json")
    rk.add_argument("--no-setup", action="store_true", help="skip the setup steps; the character is already in place")
    rk.add_argument("--max-late", type=float, default=0.5, help="seconds a key may go out late before exit 1")
    rk.add_argument("--anchor", choices=("send", "mark"), default="send",
                    help="count key times from the start send, or from the schedule's mark line on each side")
    rk.add_argument("--mark-timeout", type=float, default=120.0, help="seconds to wait for the mark line")
    sub.add_parser("reset", parents=[common])
    sub.add_parser("norm", parents=[common]).add_argument("keys", nargs="+")
    sc = sub.add_parser("script", parents=[common])
    sc.add_argument("file", help="JSON-lines step file, or - for stdin")
    sc.add_argument("--check", action="store_true", help="parse the steps and key names; send nothing")
    return p


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if argv and argv[0] in PASSTHROUGH:
        return subprocess.call([sys.executable, str(HERE / PASSTHROUGH[argv[0]]), *argv[1:]])
    try:
        args = build_parser().parse_args(argv)
    except SystemExit as exc:
        return EXIT_USAGE if exc.code else 0
    if getattr(args, "allow_shared_world_state", False):
        world_state_guard.allow_shared_world_state()
    for name, default in (("ref_port", None), ("agent", None), ("key_drive", None), ("side", "both")):
        setattr(args, name, getattr(args, name, default))
    if args.verb == "norm":
        for name in args.keys:
            print(json.dumps(normalise(name)))
        return EXIT_OK
    if args.verb == "script" and args.check:
        lines = sys.stdin.read().splitlines() if args.file == "-" else Path(args.file).read_text().splitlines()
        problems = check_script(lines)
        for problem in problems:
            print(f"pair_drive: {problem}", file=sys.stderr)
        return EXIT_USAGE if problems else EXIT_OK
    started = time.monotonic()
    try:
        return _run_verb(args)
    finally:
        # A single-verb call is the usual worker path. Script mode records its own steps and total.
        if args.verb != "script":
            trial_timing.record("call", time.monotonic() - started, verb=args.verb,
                                **_timing_fields(getattr(args, "capture_timing", None)))


def _timing_fields(spent):
    return {name: round(value, 3) for name, value in (spent or {}).items()}


def _run_verb(args):
    try:
        pair = build_pair(args)
        if args.verb == "key":
            pair.key(args.keys, args.side, args.hold, args.gap)
        elif args.verb == "chat":
            print(json.dumps(pair.chat(args.line, args.side, args.ref_line, args.kuluu_line, args.route)))
        elif args.verb == "slash":
            print(json.dumps(pair.slash(args.line, args.side, args.ref_line, args.kuluu_line, args.route, args.timeout, args.settle)))
        elif args.verb == "face":
            print(json.dumps(pair.face(args.x, args.y, args.z, args.tx, args.tz, args.side)))
        elif args.verb == "hold-mob":
            print(json.dumps(pair.hold_mob(args.id, args.x, args.y, args.z, args.side if args.side != "both" else "ref")))
        elif args.verb == "target":
            print(json.dumps(pair.target({"index" if args.index else "id": args.id}, args.side)))
        elif args.verb == "text":
            pair.text(args.text, args.side)
        elif args.verb == "state":
            state = pair.state(args.side, pair_state.sections_for([args.path] if args.path else pair_state.SECTIONS if args.scene else []), degrade=bool(args.scene and not args.path))
            if args.path:
                state = {k: (None if (v := lookup(s, args.path)) is MISSING else v) for k, s in state.items()}
            print(json.dumps(state))
        elif args.verb == "wait":
            print(json.dumps(pair.wait(args.expr, args.side, args.timeout, args.interval, args.pid)))
        elif args.verb == "capture":
            report = pair.capture(args.out, args.name, args.settle, args.expect_change, max_skew=args.max_skew)
            args.capture_timing = pair.capture_timing
            print(json.dumps(report))
            if not report["ok"]:
                print("pair_drive: " + "; ".join(report["problems"]), file=sys.stderr)
                return EXIT_STALE
        elif args.verb == "compare":
            print(json.dumps(pair.compare(cli_path_specs(args.path), args.loose, args.require_match, args.tol)))
        elif args.verb == "preflight":
            result = pair.preflight(args.time_tol, args.focal_tol, args.strict, args.match_focal)
            for row in result["rows"]:
                print(f"{row['field']}: ref={row['ref']} kuluu={row['kuluu']} {row['status']}")
            if not result["ok"]:
                print("pair_drive: preflight failed: " + ", ".join(result["failed"]), file=sys.stderr)
                return EXIT_MISMATCH
        elif args.verb == "golden":
            print(json.dumps(pair.golden(args.name, cli_path_specs(args.path), args.loose, args.require_match, args.dir, args.note, args.tol,
                                         args.from_record, args.check, args.side)))
        elif args.verb == "menu-goto":
            print(json.dumps(pair.menu_goto(args.label, not args.no_reset, args.max_steps, args.mirror_ref)))
        elif args.verb == "menu-seek":
            print(json.dumps(pair.menu_seek(args.label, args.page_key, args.timeout, side=getattr(args, "side", "both"),
                                            kuluu_label=args.kuluu_label, reference_label=args.reference_label)))
        elif args.verb == "font-color-set":
            print(json.dumps(pair.font_color_set(args.row, args.rgb, args.apply, not args.no_reset)))
        elif args.verb == "pad":
            pair.kuluu.drive([{"gamepad": {"connection": "connect"}},
                              {"gamepad": {"button": args.button, "value": 1}}, args.seconds,
                              {"gamepad": {"button": args.button, "value": 0}}])
        elif args.verb == "replay-keys":
            replay_keys(pair, load_schedule(args.schedule), args.side, not args.no_setup, args.max_late,
                        emit=lambda line: print(line, flush=True), anchor=args.anchor, mark_timeout=args.mark_timeout)
        elif args.verb == "reset":
            pair.reset(args.side)
        elif args.verb == "script":
            lines = sys.stdin if args.file == "-" else Path(args.file).read_text().splitlines()
            return run_script(pair, lines)
    except (DriveError, pair_state.SceneUnavailable) as err:
        print(f"pair_drive: {err}", file=sys.stderr)
        return error_code(err)
    return EXIT_OK


if __name__ == "__main__":
    sys.exit(main())
