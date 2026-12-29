#!/usr/bin/env python3
"""Trade items to an NPC in the pinned reference client through its control port.

Route (kuluu-next-17g0): target the NPC by control index, open the Commands menu with
numpad-, pick Trade, fill the trade grid slot by slot, move right to OK and press Enter.

Usage:
  reference_trade.py --port 54850 --index 53 --slot 14
  reference_trade.py --port 54850 --index 33 --slot 12 --slot 14:3
  reference_trade.py --port 54850 --index 53 --gil 100

A slot is the 0-based row in the Trade item list, counting greyed (equipped) rows.
`SLOT:QTY` answers the quantity prompt of a stack; leave QTY off for a single item.
The control `target` call often fails after an event ends. A `!pos` rezone makes it take again,
so pass --pos "X Y Z ZONE" on a GM-enabled test character.
The Commands cursor is remembered by the client, so the script tries rows from the
remembered one until the menu named `handover` opens. Keep other PCs off the NPC spot:
a PC nearer than the NPC takes the target.
"""
import argparse
import json
import os
import socket
import sys
import time


class Control:
    def __init__(self, port):
        self.port = port
        self.verbose = False

    def call(self, cmd, args=None):
        with socket.create_connection(("127.0.0.1", self.port), timeout=30) as s:
            s.sendall((json.dumps({"id": 1, "cmd": cmd, "args": args or {}}) + "\n").encode())
            buf = b""
            while b"\n" not in buf:
                chunk = s.recv(1 << 22)
                if not chunk:
                    break
                buf += chunk
        reply = json.loads(buf.split(b"\n")[0])
        if not reply.get("ok"):
            raise SystemExit(f"control {cmd} failed: {reply}")
        return reply["result"]

    def key(self, name, wait=0.7):
        self.call("keys", {"keys": [name], "hold_ms": 200, "gap_ms": 300})
        time.sleep(wait)
        if self.verbose:
            print(f"key {name} -> menu {self.menu()!r}", flush=True)

    def menu(self):
        return self.call("state")["menu"]

    def key_to_new_menu(self, name, timeout=4.0):
        """Press a key and wait until another menu is on top, since a loaded host opens windows late."""
        before = self.menu()
        self.key(name, 0.3)
        deadline = time.monotonic() + timeout
        while self.menu() == before and time.monotonic() < deadline:
            time.sleep(0.2)
        time.sleep(0.3)
        return self.menu()

    def chat_mark(self):
        return self.call("chat_log", {"since": 10**9, "limit": 1})["last"]

    def chat_since(self, mark):
        return self.call("chat_log", {"since": mark, "limit": 80})["lines"]


def parse_slot(text):
    item, _, qty = text.partition(":")
    return int(item), int(qty) if qty else None


def open_trade(c, rows=11):
    """Open the Trade window; return False when the client reports no trade target."""
    mark = c.chat_mark()
    c.key_to_new_menu("numpad-")
    for _ in range(rows):
        menu = c.key_to_new_menu("enter")
        if menu == "handover":
            return True
        if any("No trade targets" in line["text"] for line in c.chat_since(mark)):
            c.key("escape", 0.8)
            return False
        if menu != "menuwind":
            c.key("escape", 0.8)
        c.key("down", 0.5)
    raise SystemExit("Trade window did not open: no Commands row reached menu handover")


def pick_item(c, grid, slot, qty, list_pos):
    if grid:
        c.key("right", 0.6)
    c.key_to_new_menu("enter")
    step = "down" if slot >= list_pos else "up"
    for _ in range(abs(slot - list_pos)):
        c.key(step, 0.4)
    c.key_to_new_menu("enter")
    if qty is not None:
        for _ in range(qty - 1):
            c.key("up", 0.4)
        c.key_to_new_menu("enter")
    return slot


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=os.environ.get("XI_CONTROL_PORT"), required=not os.environ.get("XI_CONTROL_PORT"),
                   help="reference control port [XI_CONTROL_PORT]; there is no default, since run-reference.py may pick another")
    ap.add_argument("--index", type=int, required=True, help="NPC control index (actor id & 0xFFF)")
    ap.add_argument("--slot", action="append", default=[], help="Trade list row, or ROW:QTY (repeatable, up to 8)")
    ap.add_argument("--gil", type=int, default=0, help="gil to offer (opens the gil prompt, then types digits)")
    ap.add_argument("--advance", type=int, default=3, help="Enter presses to answer event dialogue after OK")
    ap.add_argument("--verbose", action="store_true", help="print the menu name after each key")
    ap.add_argument("--pos", help='GM position to rezone to first, e.g. "18.5 1.883 -29.3 280"; this resets the camera so target takes')
    ap.add_argument("--no-ok", action="store_true", help="fill the grid and stop before OK")
    args = ap.parse_args()
    slots = [parse_slot(s) for s in args.slot]
    if not slots and not args.gil:
        raise SystemExit("give at least one --slot or --gil")
    c = Control(args.port)
    c.verbose = args.verbose
    mark = c.chat_mark()
    if args.pos:
        c.call("chat_send", {"line": "!pos " + args.pos})
        time.sleep(16.0)
    for _ in range(4):
        if not c.menu():
            break
        c.key("escape", 0.5)
    c.call("target", {"index": args.index})
    time.sleep(1.0)
    for attempt in range(4):
        if attempt:
            c.call("target", {"index": args.index})
            time.sleep(1.0)
        if open_trade(c):
            break
    else:
        raise SystemExit("target never took; the NPC may be hidden, out of range or under another PC")
    list_pos = 0
    for grid, (slot, qty) in enumerate(slots):
        list_pos = pick_item(c, grid, slot, qty, list_pos)
    if args.gil:
        raise SystemExit("gil prompt is not scripted yet (kuluu-next-17g0)")
    if args.no_ok:
        return
    for _ in range(4 - (len(slots) - 1)):
        c.key("right", 0.5)
    if c.key_to_new_menu("enter") == "handover":
        raise SystemExit("OK did not send the trade: the Trade window is still open")
    time.sleep(3.0)
    for _ in range(args.advance):
        if not c.menu().startswith("rem"):
            break
        c.key("enter", 2.5)
    for line in c.chat_since(mark):
        if line["mode"] != 151:
            print(line["seq"], line["mode"], line["text"])
    print("menu", repr(c.menu()))


if __name__ == "__main__":
    sys.exit(main())
