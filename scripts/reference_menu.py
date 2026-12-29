#!/usr/bin/env python3
"""Read the reference menu stack, cursor rows and row text from an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only xi.memory reads.
Guest addresses and window layouts live in PINS below, keyed by the pinned reference commit and
the game build. A different pin, or code bytes that differ from the recorded signature, fails closed.

The layout comes from static reading of the pinned build (kuluu-next-k8se, survey-67d9-w12) and is
unchecked live. Uncertain: whether the item title text is the visible row label, the window filter
for menu levels, and the absolute row of the Magic list.
The item list row (window "inventor") was checked live on 2026-12-24 (kuluu-next-ucg3.25).

Usage:
  python3 scripts/reference_menu.py --port PORT
  python3 scripts/reference_menu.py --port PORT --probe   dump the open Font Colors editor windows
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from reference_packet_tap import Control  # noqa: E402
from reference_readback import ReadbackError, guard, read_stamp_commit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        # The window manager: a linked list of windows, bottom to top, and the focused window.
        "manager": 0x106229F0,
        "list_head": 0x00,
        "focus": 0x54,
        # List node: next pointer, data pointer, deleted byte.
        "node_next": 0x00,
        "node_data": 0x10,
        "node_dead": 0x14,
        # Window fields. The cursor and the item count are int16; the cursor counts from 1.
        "w_resource": 0x04,  # +0x46 holds the 16-byte name "menu    xxxxxxxx"
        "w_handler": 0x0C,
        "w_state": 0x10,  # 0xe is hidden
        "w_children": 0x14,
        "w_flags": 0x34,  # bit 0 marks a window that cannot take focus (HUD)
        "w_cursor": 0x4C,
        "w_length": 0x58,
        "w_layer": 0x60,
        "w_closing": 0x6E,
        "w_hold": 0x70,
        "w_focus_ok": 0x98,
        "name_offset": 0x46,
        # Row item: kind (1 is a row), index (equals the cursor value), text pointers.
        # The dynamic pointer wins over the static one when it is set.
        "item_index": 0x3A,
        "item_help": (0x4C, 0x40),
        "item_title": (0x50, 0x44),
        # Dynamic list handler: selected row from 0, scroll top, total rows, row base.
        # The handler sets the window cursor to base + selected - top.
        "list_owner": 0x08,
        "list_selected": 0x30,
        "list_top": 0x38,
        "list_total": 0x40,
        "list_base": 0x54,
        # The item list handler (window "inventor"), uint16 fields: the row after the last drawn one and the
        # first drawn row, both counted from 0. The window cursor is the selected row's place on the page.
        "items_end": 0x1C,
        "items_top": 0x1E,
        "walk_limit": 64,
        # Code bytes that must match before any read: the menu-name pattern site.
        "signature": (0x101613B2, 0x850C488B, 0x8B1F74C9),
        # The Font Colors editor, located by a live probe (kuluu-next-aazp, survey-67d9-p69).
        # The window "textcol3" holds the focus as its cursor (1 R, 2 G, 3 B, 4 OK, 5 Cancel).
        # Its handler object holds the preview colour as bytes R, G, B at 0x3C to 0x3E (0x38 holds the same colour as B, G, R, A).
        # Each byte is 4 times the level, which runs 0 to 63. A field is (offset, byte width).
        "editor": {
            "windows": ("conftxtc", "textcol1", "textcol2", "textcol3"),
            "window": "textcol3",
            "dump_words": 64,
            "child_words": 24,
            "handler_words": 16,
            "focus": (0x4C, 2),
            "focus_names": {1: "R", 2: "G", 3: "B", 4: "OK", 5: "Cancel"},
            "bars": ((0x3C, 1), (0x3D, 1), (0x3E, 1)),
            "bar_divisor": 4,
        },
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]

TEMPLATE = """
local m = xi.memory
local out = { sig = { m.read_uint32(@SIG@), m.read_uint32(@SIG@ + 4) }, windows = {} }
local function text(p, n)
  if p == 0 then return nil end
  local s = m.read_string(p, n)
  if not s then return nil end
  return (s:gsub('%z.*', ''))
end
local function pick(item, a, b)
  local p = m.read_uint32(item + a)
  if p == 0 then p = m.read_uint32(item + b) end
  return text(p, 128)
end
local ok, err = pcall(function()
  out.focus = m.read_uint32(@MGR@ + @FOCUS@)
  local node, n = m.read_uint32(@MGR@ + @HEAD@), 0
  while node ~= 0 and n < @LIMIT@ do
    n = n + 1
    if m.read_uint8(node + @NDEAD@) == 0 then
      local w = m.read_uint32(node + @NDATA@)
      local res = m.read_uint32(w + @WRES@)
      local e = { addr = w, flags = m.read_uint32(w + @WFLAGS@), state = m.read_int32(w + @WSTATE@),
        closing = m.read_uint8(w + @WCLOSE@), hold = m.read_uint8(w + @WHOLD@),
        focus_ok = m.read_uint8(w + @WFOK@), layer = m.read_uint8(w + @WLAYER@),
        cursor = m.read_int16(w + @WCUR@), length = m.read_int16(w + @WLEN@) }
      if res ~= 0 then e.name = text(res + @NAME@, 16) end
      local c = m.read_uint32(w + @WKIDS@)
      local k = 0
      while c ~= 0 and k < 512 do
        k = k + 1
        local it = m.read_uint32(c + @NDATA@)
        if m.read_uint8(c + @NDEAD@) == 0 and it ~= 0 and m.read_uint16(it) == 1
            and m.read_int16(it + @IIDX@) == e.cursor then
          e.help = pick(it, @IHELP@)
          e.title = pick(it, @ITITLE@)
          break
        end
        c = m.read_uint32(c + @NNEXT@)
      end
      local h = m.read_uint32(w + @WHAND@)
      if h ~= 0 and m.read_uint32(h + @LOWNER@) == w then
        e.list = { selected = m.read_int32(h + @LSEL@), top = m.read_int32(h + @LTOP@),
          total = m.read_int32(h + @LTOTAL@), base = m.read_int32(h + @LBASE@) }
      end
      if h ~= 0 and e.name and e.name:find("inventor", 1, true) then
        e.items = { stop = m.read_uint16(h + @IEND@), top = m.read_uint16(h + @ITOP@) }
      end
      out.windows[#out.windows + 1] = e
    end
    node = m.read_uint32(node + @NNEXT@)
  end
end)
if not ok then out.error = tostring(err) end
return out
"""


PROBE = """
local m = xi.memory
local out = { sig = { m.read_uint32(@SIG@), m.read_uint32(@SIG@ + 4) }, windows = {} }
local function text(p, n)
  if p == 0 then return nil end
  local s = m.read_string(p, n)
  if not s then return nil end
  return (s:gsub('%z.*', ''))
end
local function words(a, n)
  local t = {}
  for i = 0, n - 1 do t[#t + 1] = m.read_uint32(a + 4 * i) end
  return t
end
local ok, err = pcall(function()
  local node, n = m.read_uint32(@MGR@ + @HEAD@), 0
  while node ~= 0 and n < @LIMIT@ do
    n = n + 1
    if m.read_uint8(node + @NDEAD@) == 0 then
      local w = m.read_uint32(node + @NDATA@)
      local res = m.read_uint32(w + @WRES@)
      local name = res ~= 0 and text(res + @NAME@, 16) or nil
      if name and (@MATCH@) then
        local e = { name = name, addr = w, words = words(w, @DUMP@), kids = {} }
        local h = m.read_uint32(w + @WHAND@)
        if h ~= 0 then e.handler = words(h, @HWORDS@) end
        local c, k = m.read_uint32(w + @WKIDS@), 0
        while c ~= 0 and k < 64 do
          k = k + 1
          local it = m.read_uint32(c + @NDATA@)
          if m.read_uint8(c + @NDEAD@) == 0 and it ~= 0 then
            e.kids[#e.kids + 1] = { addr = it, words = words(it, @CWORDS@) }
          end
          c = m.read_uint32(c + @NNEXT@)
        end
        out.windows[#out.windows + 1] = e
      end
    end
    node = m.read_uint32(node + @NNEXT@)
  end
end)
if not ok then out.error = tostring(err) end
return out
"""


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no menu layout for reference {commit[:7]} game {game}; known: {known}")
    return pin


def build_code(pin):
    p = pin
    subs = {
        "@SIG@": p["signature"][0], "@MGR@": p["manager"], "@FOCUS@": p["focus"], "@HEAD@": p["list_head"],
        "@LIMIT@": p["walk_limit"], "@NNEXT@": p["node_next"], "@NDATA@": p["node_data"],
        "@NDEAD@": p["node_dead"], "@WRES@": p["w_resource"], "@WFLAGS@": p["w_flags"],
        "@WSTATE@": p["w_state"], "@WCLOSE@": p["w_closing"], "@WHOLD@": p["w_hold"],
        "@WFOK@": p["w_focus_ok"], "@WLAYER@": p["w_layer"], "@WCUR@": p["w_cursor"],
        "@WLEN@": p["w_length"], "@NAME@": p["name_offset"], "@WKIDS@": p["w_children"],
        "@IIDX@": p["item_index"], "@IHELP@": "%d, %d" % p["item_help"],
        "@ITITLE@": "%d, %d" % p["item_title"], "@WHAND@": p["w_handler"], "@LOWNER@": p["list_owner"],
        "@LSEL@": p["list_selected"], "@LTOP@": p["list_top"], "@LTOTAL@": p["list_total"],
        "@LBASE@": p["list_base"], "@IEND@": p["items_end"], "@ITOP@": p["items_top"],
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def build_probe(pin):
    """The read-only probe that dumps the editor windows' raw words, to locate focus and bar cells."""
    p, ed = pin, pin["editor"]
    match = " or ".join('name:find("%s", 5, true)' % w for w in ed["windows"])
    subs = {
        "@SIG@": p["signature"][0], "@MGR@": p["manager"], "@HEAD@": p["list_head"],
        "@LIMIT@": p["walk_limit"], "@NNEXT@": p["node_next"], "@NDATA@": p["node_data"],
        "@NDEAD@": p["node_dead"], "@WRES@": p["w_resource"], "@NAME@": p["name_offset"],
        "@WKIDS@": p["w_children"], "@MATCH@": match, "@DUMP@": ed["dump_words"],
        "@CWORDS@": ed["child_words"], "@WHAND@": p["w_handler"], "@HWORDS@": ed.get("handler_words", 16),
    }
    code = PROBE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def _field(words, offset, width):
    """An unsigned little-endian field of `width` bytes at byte `offset` of a word dump."""
    index = offset // 4
    if width not in (1, 2, 4) or offset % width or index >= len(words):
        raise ReadbackError(f"editor field {offset:#x}/{width} is outside the dump")
    return (int(words[index]) >> (8 * (offset % 4))) & ((1 << (8 * width)) - 1)


def editor_reading(reply, pin):
    """The Font Colors editor from one probe reply: {"focus": name, "rgb": [r, g, b]}.

    Raises ReadbackError when the pin has no recorded focus or bar cells, when no editor window is
    open, or when the signature differs. The values are the reference's own scale, unconverted.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected editor probe reply: {reply!r}"[:200])
    check_signature(pin, reply["sig"])
    if reply.get("error"):
        raise ReadbackError(f"editor probe failed: {reply['error']}")
    ed = pin.get("editor") or {}
    if not ed.get("focus") or not ed.get("bars"):
        raise ReadbackError("the reference editor focus and bar cells are not recorded for this build; run --probe")
    by_name = {short_name(w.get("name")): w for w in reply.get("windows") or []}
    wname = ed.get("window") or next((n for n in ed["windows"] if n in by_name), None)
    if wname not in by_name:
        raise ReadbackError("no reference Font Colors editor window is open")
    words = by_name[wname]["words"]
    focus_raw = _field(words, *ed["focus"])
    focus = ed["focus_names"].get(focus_raw)
    if focus is None:
        raise ReadbackError(f"unrecognised editor focus value {focus_raw}")
    bar_words = by_name[wname].get("handler") if ed.get("bar_divisor") else words
    if not bar_words:
        raise ReadbackError("the reference editor handler object is not readable")
    divisor = ed.get("bar_divisor") or 1
    return {"focus": focus, "rgb": [_field(bar_words, *cell) // divisor for cell in ed["bars"]]}


def read_editor(ctl_call, pin):
    """The editor reading through `ctl_call(code)`, which runs one lua template and returns its reply."""
    return editor_reading(ctl_call(build_probe(pin)), pin)


def check_signature(pin, sig):
    _, w0, w1 = pin["signature"]
    got = [int(x) & 0xFFFFFFFF for x in sig]
    if got != [w0, w1]:
        raise ReadbackError(
            f"code signature mismatch at {pin['signature'][0]:#x}: got {got[0]:#x} {got[1]:#x}; "
            "this is not the recorded build"
        )


def short_name(raw):
    """The resource name without its "menu" prefix, as control.lua reports it."""
    if not raw:
        return None
    name = raw.split("\0", 1)[0].strip()
    return name[4:].strip() if name.startswith("menu") else name


HIDDEN = 0xE
# Sort-order overlay windows the reference opens beside a list (ROM/119/51.DAT). An unfocused
# overlay is not a menu level; a focused one is the top level. abisortw sits unfocused beside the
# Job Abil. and Weapon Skl. lists (observed live 2026-12-28, kuluu-next-i2wnk).
OVERLAYS = frozenset({"abisortw", "blusortw", "emosortw", "itmsort2", "itmsortw", "mgcsortw"})


def is_candidate(w):
    """A window that can take focus and is not closing, whatever its shown state."""
    focusable = not (w.get("flags", 0) & 1) or w.get("focus_ok", 0)
    return bool(focusable and not w.get("closing") and not w.get("hold"))


def is_menu(w):
    """The focus picker's test: a window that can take focus, is shown and is not closing."""
    return is_candidate(w) and w.get("state") != HIDDEN


def is_overlay(w, focus=None):
    """A sort overlay that does not hold focus. A focused overlay is the top level."""
    return short_name(w.get("name")) in OVERLAYS and not (focus and w.get("addr") == focus)


def stack_windows(windows, focus=None):
    """The windows that form the menu stack, bottom to top.

    A parent menu goes hidden while its child is open, so a hidden candidate counts as a lower level
    only when a shown level sits above it. Hidden windows above every shown level are idle. Sort
    overlays are skipped.
    """
    keep, live_above = [], False
    for w in reversed(windows):
        if not is_candidate(w) or is_overlay(w, focus):
            continue
        if w.get("state") != HIDDEN:
            live_above = True
        elif not live_above:
            continue
        keep.append(w)
    keep.reverse()
    return keep


def list_row(w):
    """The absolute 0-based row of a dynamic list, or None when the handler is not one.

    A list handler keeps the window cursor at base + selected - top. Other handler classes can also
    point back at their window, so the row counts only when that relation holds.
    """
    lst = w.get("list")
    if not lst:
        return None
    sel, top, total, base = (lst.get(k) for k in ("selected", "top", "total", "base"))
    if None in (sel, top, total, base) or not 0 <= sel < max(total, 1) or top < 0:
        return None
    return sel if base + sel - top == w.get("cursor") else None


# Window cursor values (counted from 0) of a menu, listed in the order the rows are drawn. The
# cursor value follows the resource's item order, which can differ from the drawn order.
# charlnk observed live 2026-12-08 (kuluu-next-0v2r.5): the drawn rows Tell, Request, Cancel
# Request, Copy to Clipboard, Search, Target, Warn Player, Thumbs Up, Mute Player read 0, 3, 4, 8,
# 1, 2, 5, 7, 6.
DRAWN_ORDER = {"charlnk": (0, 3, 4, 8, 1, 2, 5, 7, 6)}


def items_row(w):
    """The absolute 0-based row of the item list, or None when its handler does not agree with the cursor."""
    items = w.get("items") or {}
    stop, top, cursor, length = items.get("stop"), items.get("top"), w.get("cursor"), w.get("length")
    if short_name(w.get("name")) != "inventor" or None in (stop, top, cursor, length):
        return None
    return top + cursor - 1 if stop == top + length and 1 <= cursor <= length else None


def level_of(w):
    """One normalised level: the row counts from 0 in drawn order, like the Kuluu menu_stack cursor."""
    cursor, length = w.get("cursor"), w.get("length")
    row = items_row(w)
    if row is None:
        row = list_row(w)
    if row is None and cursor is not None and length and 1 <= cursor <= length:
        row = cursor - 1
    order = DRAWN_ORDER.get(short_name(w.get("name")))
    if order and row in order and length == len(order):
        row = order.index(row)
    return {"title": short_name(w.get("name")), "row": row, "label": w.get("title") or None,
            "length": length if length and length > 0 else None}


def menu_levels(reply, pin):
    """Menu levels bottom to top from one template reply. Raises ReadbackError on a bad reply."""
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected menu reply: {reply!r}"[:200])
    check_signature(pin, reply["sig"])
    if reply.get("error"):
        raise ReadbackError(f"menu walk failed: {reply['error']}")
    windows = reply.get("windows") or []
    return [level_of(w) for w in stack_windows(windows, reply.get("focus"))]


def read_menu(ctl, pin):
    """The raw window list and the menu levels, for the command line."""
    reply = ctl.lua(build_code(pin))
    if isinstance(reply, str):
        reply = json.loads(reply)
    levels = menu_levels(reply, pin)
    return {"levels": levels, "focus": reply.get("focus"), "windows": reply.get("windows") or []}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, required=True, help="control port of a reference you own")
    ap.add_argument("--reference-root", default=None,
                    help="default: tree of the reference listening on --port, else reference/baseline.json")
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    ap.add_argument("--probe", action="store_true", help="dump the raw words of the Font Colors editor windows")
    args = ap.parse_args(argv)
    try:
        commit = read_stamp_commit(args.reference_root, args.port)
        pin = lookup_pin(commit, args.game_build)
        if args.probe:
            reply = Control(args.port).lua(build_probe(pin))
            result = json.loads(reply) if isinstance(reply, str) else reply
            check_signature(pin, result.get("sig", [0, 0]))
        else:
            result = read_menu(Control(args.port), pin)
    except (ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_menu: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
