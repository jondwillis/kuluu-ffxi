#!/usr/bin/env python3
"""Play a Kuluu fishing fight to a natural result from agent events.

Reads `fishing_progress` (fish_hp, arrow side) and `self_server_status` from the Kuluu agent
socket and taps the matching arrow key through the key-drive port. At fish_hp 0 it taps Enter.
It stops when the status leaves the fight (57) for a result status or 0. It never launches a client.

  kuluu_fish_bot.py --agent /tmp/x.sock --key-drive 54317 [--left numpad4] [--right numpad6]
  kuluu_fish_bot.py --replay events.jsonl     # print the keys it would send

Keys: numpad4/numpad6 are the Compact 2 preset. Under the Standard preset pass --left left --right right
(checked live 2026-12-05: numpad keys did nothing under Standard). Cast with the agent command {"cmd":"fish"}.

Statuses: 56 cast, 57 fight. Any other value after a fight is the result.
"""
import argparse
import json
import os
import socket
import sys
import time

FIGHT = 57
CAST = 56


class Bot:
    def __init__(self, send, left="numpad4", right="numpad6", enter="enter", enter_gap=1.0, clock=time.monotonic):
        self.send, self.keys, self.enter, self.enter_gap, self.clock = send, {True: left, False: right}, enter, enter_gap, clock
        self.in_fight, self.last_arrow, self.last_enter, self.result = False, None, None, None
        self.sent = []

    def press(self, key):
        self.sent.append(key)
        self.send(key)

    def feed(self, ev):
        """Handle one event; return the result status once the fight ends, else None."""
        kind = ev.get("type")
        if kind == "self_server_status":
            st = ev.get("status")
            if st == FIGHT:
                self.in_fight = True
            elif self.in_fight and st != CAST:
                self.result = st
                return st
        elif kind == "fishing_progress" and self.in_fight:
            self._progress(ev)
        return None

    def _progress(self, ev):
        hp, arrow = ev.get("fish_hp"), ev.get("arrow")
        if hp == 0:
            now = self.clock()
            if self.last_enter is None or now - self.last_enter >= self.enter_gap:
                self.last_enter = now
                self.press(self.enter)
            return
        if not arrow:
            self.last_arrow = None
            return
        side = bool(arrow.get("left"))
        # One tap per arrow appearance; a changed side is a new arrow.
        if side != self.last_arrow:
            self.last_arrow = side
            self.press(self.keys[side])


def read_events(sock):
    buf = b""
    while True:
        data = sock.recv(65536)
        if not data:
            return
        buf += data
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            try:
                yield json.loads(line)
            except ValueError:
                pass


def key_sender(port, hold):
    def send(key):
        with socket.create_connection(("127.0.0.1", port), timeout=5) as s:
            s.sendall((json.dumps({"key": key, "hold": hold}) + "\n").encode())
            time.sleep(hold + 0.1)
    return send


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--agent", default=os.environ.get("FFXI_AGENT_LISTEN"))
    ap.add_argument("--key-drive", type=int, default=int(os.environ.get("FFXI_KEY_DRIVE") or 0))
    ap.add_argument("--left", default="numpad4")
    ap.add_argument("--right", default="numpad6")
    ap.add_argument("--hold", type=float, default=0.1)
    ap.add_argument("--timeout", type=float, default=120.0)
    ap.add_argument("--replay")
    a = ap.parse_args(argv)
    if a.replay:
        bot = Bot(lambda k: None, a.left, a.right)
        for line in open(a.replay):
            if line.strip() and bot.feed(json.loads(line)) is not None:
                break
        print(json.dumps({"result": bot.result, "keys": bot.sent}))
        return 0
    if not a.agent or not a.key_drive:
        ap.error("--agent and --key-drive are required")
    bot = Bot(key_sender(a.key_drive, a.hold), a.left, a.right)
    s = socket.socket(socket.AF_UNIX)
    s.connect(a.agent)
    s.settimeout(a.timeout)
    try:
        for ev in read_events(s):
            if bot.feed(ev) is not None:
                break
    except socket.timeout:
        print(json.dumps({"result": None, "error": "timeout", "keys": len(bot.sent)}))
        return 1
    print(json.dumps({"result": bot.result, "keys": len(bot.sent)}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
