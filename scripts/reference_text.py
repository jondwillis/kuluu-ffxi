#!/usr/bin/env python3
"""Type text and press scancodes in an owned reference through SDL events (kuluu-next-e4n2).

The game reads characters as WM_CHAR and Tab, Backspace and Enter as WM_KEYDOWN. The host posts
both only from SDL events, so the `keys` control command (DirectInput state) never reaches a
text field. This tool pushes SDL3 text and key events with SDL_PushEvent through one `lua`
control action built from a fixed template. It is a stopgap until the host has a typed command.

Rules recorded by earlier trials (kuluu-next-e4n2, kuluu-next-0x8c.9):
  menu text fields (linkshell name, delivery Recipient) take text events only;
  the closed chat line needs --keys so '/' opens it; Backspace is a key event (scancode 42).

  reference_text.py --port P text 'Surveyls'
  reference_text.py --port P text --keys '/p '      # key down/up around each character
  reference_text.py --port P keys enter tab backspace

`text` without --keys is refused in zone when no field is in edit mode: press `keys enter` on a menu
field first. The input-line state (4 or 5 while a field takes characters) is read at the address
that the host's own byte pattern finds, so no fixed address is used. The state counts only when it
is 1 to 5 and agrees with the host's `xi.chat.input()` open flag. Otherwise the tool refuses only
when the chat line is closed and no menu is open.

A non-ASCII character goes as one text event. The host passes Latin-1 to the game and '?' for the rest.
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import tab_stack_guard  # noqa: E402
from reference_packet_tap import Control  # noqa: E402

MAX_TEXT = 64
# The pattern and offset that the host uses for the input-line object (host/addons/hooks.c chat_manager).
# The object's state is 1 while closed; the game inserts typed characters only in states 4 and 5.
FIELD_STATE = r"""
local m = xi.memory
local _, open = xi.chat.input()
local out = { open = open == true }
local at = m.find(0, 0, '8B0D????????6A??53538B11536A??6A??536A', 2, 0)
if not at or at == 0 then return out end
local global = m.read_uint32(at)
local line = global ~= 0 and m.read_uint32(global) or 0
if line ~= 0 then out.state = m.read_uint32(line + 0xF108) end
return out
"""
CLOSED_STATE, ALL_STATES, EDIT_STATES = 1, (1, 2, 3, 4, 5), (4, 5)

SCANCODES = {"enter": 40, "escape": 41, "backspace": 42, "tab": 43, "space": 44, "plus": 87,
             "home": 74, "pageup": 75, "end": 77, "pagedown": 78, "right": 79, "left": 80, "down": 81, "up": 82}

def scancode_for(ch):
    """USB scancode of an unshifted ASCII character, or 0 when none is known."""
    if "a" <= ch <= "z":
        return 4 + ord(ch) - ord("a")
    if "1" <= ch <= "9":
        return 30 + ord(ch) - ord("1")
    return {"0": 39, " ": 44, "/": 56, "-": 45, ".": 55}.get(ch, 0)

# SDL3 layout: type u32 @0, windowID u32 @16. Text event: const char* @24. Key event: scancode u32 @24,
# key u32 @28, down u8 @36. Types: key down 0x300, key up 0x301, text 0x303.
TEMPLATE = r"""
local ffi = require('ffi')
pcall(ffi.cdef, [[ bool SDL_PushEvent(void* e); void** SDL_GetWindows(int* count);
  uint32_t SDL_GetWindowID(void* w); ]])
local n = ffi.new('int[1]')
local wins = ffi.C.SDL_GetWindows(n)
if wins == nil or n[0] < 1 then return { ok = false, why = 'no window' } end
local wid = ffi.C.SDL_GetWindowID(wins[0])
local e = ffi.new('uint8_t[128]')
local u32 = ffi.cast('uint32_t*', e)
local function key(sc, down)
  ffi.fill(e, 128)
  u32[0], u32[4], u32[6] = down and 0x300 or 0x301, wid, sc
  e[36] = down and 1 or 0
  return ffi.C.SDL_PushEvent(ffi.cast('void*', e))
end
local keep = {}
local function text(s)
  ffi.fill(e, 128)
  local buf = ffi.new('char[8]', s)
  keep[#keep + 1] = buf
  u32[0], u32[4] = 0x303, wid
  ffi.cast('const char**', e + 24)[0] = buf
  return ffi.C.SDL_PushEvent(ffi.cast('void*', e))
end
local mode, with_keys, items, scans = '@MODE@', @WITHKEYS@, { @ITEMS@ }, { @SCANS@ }
local pushed = 0
for i, v in ipairs(items) do
  if mode == 'keys' then
    key(v, true); key(v, false)
  else
    if with_keys then key(scans[i], true) end
    text(type(v) == 'number' and string.char(v) or v)
    if with_keys then key(scans[i], false) end
  end
  pushed = pushed + 1
end
return { ok = true, pushed = pushed }
"""


class TextError(Exception):
    pass


def build_code(mode, items, with_keys=False):
    """Return the Lua for `text` (one character per event; ints are ASCII codes, str items are
    other characters) or `keys` (scancodes)."""
    if mode not in ("text", "keys"):
        raise TextError(f"unknown mode {mode!r}")
    if not items or len(items) > MAX_TEXT:
        raise TextError(f"need 1 to {MAX_TEXT} items")
    if any(not (mode == "text" and isinstance(i, str)) and not (isinstance(i, int) and 0 < i < 256)
           for i in items):
        raise TextError("items must be ints in 1..255")
    scans = [scancode_for(i if isinstance(i, str) else chr(i)) for i in items] if mode == "text" else []
    if with_keys and 0 in scans:
        raise TextError("--keys needs characters with a known scancode: a-z 0-9 space / - .")
    return (TEMPLATE.replace("@MODE@", mode).replace("@WITHKEYS@", "true" if with_keys else "false")
            .replace("@ITEMS@", ", ".join(lua_item(i) for i in items)).replace("@SCANS@", ", ".join(map(str, scans))))


def lua_item(item):
    if isinstance(item, int):
        return str(item)
    return "'" + "".join(f"\\{b}" for b in item.encode("utf-8")) + "'"


def text_items(text):
    if not all(c.isprintable() or c == "\xa0" or c == "\xad" for c in text):
        raise TextError("text must be printable")
    return [ord(c) if c.isascii() else c for c in text]


def key_items(names):
    out = []
    for name in names:
        if name not in SCANCODES:
            raise TextError(f"unknown key {name!r}; known: {', '.join(SCANCODES)}")
        out.append(SCANCODES[name])
    return out


def require_field(control):
    """Raise TextError in zone when no field takes characters, so typed text would go nowhere."""
    state = control.request("state", {})
    if not isinstance(state, dict) or not state.get("player"):
        return
    field = control.lua(FIELD_STATE)
    if not isinstance(field, dict):
        return
    opened, line = field.get("open"), field.get("state")
    if line in ALL_STATES and opened is (line != CLOSED_STATE):
        if line not in EDIT_STATES:
            raise TextError(f"no text field is in edit mode (input state {int(line)}): "
                            "press `keys enter` on the field first")
    elif opened is False and not state.get("menu"):
        raise TextError("no text field has focus: no menu is open and the chat line is closed")


def run(port, mode, items, with_keys=False):
    control = Control(port)
    code = build_code(mode, items, with_keys)
    if mode == "text" and not with_keys:
        require_field(control)
    if mode == "keys" and SCANCODES["tab"] in items:
        try:
            tab_stack_guard.check(control.request, ["tab"])
        except tab_stack_guard.StackedActors as err:
            raise TextError(str(err))
    res = control.lua(code)
    if not (isinstance(res, dict) and res.get("ok") is True):
        raise TextError(f"push refused: {res}")
    return res


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--port", type=int, required=True)
    sub = ap.add_subparsers(dest="mode", required=True)
    t = sub.add_parser("text")
    t.add_argument("text")
    t.add_argument("--keys", action="store_true", help="wrap each character in key down/up")
    k = sub.add_parser("keys")
    k.add_argument("names", nargs="+")
    a = ap.parse_args(argv)
    try:
        if a.mode == "text":
            res = run(a.port, "text", text_items(a.text), a.keys)
        else:
            res = run(a.port, "keys", key_items(a.names))
    except (TextError, OSError, RuntimeError) as err:
        print(f"error: {err}", file=sys.stderr)
        return 1
    print(res)
    return 0


if __name__ == "__main__":
    sys.exit(main())
