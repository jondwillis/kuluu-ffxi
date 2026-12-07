#!/usr/bin/env python3
"""Pad function readback for kuluu-next-f6s0.68.4 (survey-131d-w253). Not a pair_drive script:
pair_drive has no gamepad verb, and the reference pad must stay on one control connection.

Usage: input-bindings-pad-survey-131d-w253.py REF_PORT KEY_PORT PROBE BUTTON...
  PROBE is one of: menu, autorun, view, heal, hide, logout, shot
Each BUTTON is pressed 0.4 s, then the probe reads both clients after SETTLE seconds and prints
one JSON line per button. The reference needs the patched virtual-gamepad build (see the
reference-client skill). Run from the repo root so scripts/pair_drive.py resolves.
The reference needs its window focused (hold the focus lease and raise it with pointer_window.py check) because the
launcher drops the background-events hint. REFMAP maps the driver names to the reference SDL names (survey-131d-w271).
The probes read; they do not decide. Compare the lines by hand and record the outcome.
"""
import json
import socket
import subprocess
import sys
import time

BUTTONS = ["south", "east", "west", "north", "left_trigger", "right_trigger", "left_trigger2",
           "right_trigger2", "select", "start", "mode", "left_thumb", "right_thumb"]
SETTLE = {"menu": 1.5, "autorun": 3.0, "view": 1.5, "heal": 2.0, "hide": 1.0, "logout": 3.0, "shot": 2.0}


REFMAP = {"south":"south","east":"east","west":"west","north":"north","left_trigger":"left_shoulder","right_trigger":"right_shoulder",
          "select":"back","start":"start","mode":"guide","left_thumb":"left_stick","right_thumb":"right_stick"}
AXISMAP = {"left_trigger2":"left_trigger","right_trigger2":"right_trigger"}


def ref_press(ref, b, down):
    if b in AXISMAP:
        ref.call("gamepad_axis", {"axis": AXISMAP[b], "value": 1.0 if down else 0.0})
    else:
        ref.call("gamepad_button", {"button": REFMAP[b], "down": down})


class Ref:
    def __init__(self, port):
        self.f = socket.create_connection(("127.0.0.1", port)).makefile("rw")
        self.n = 0

    def call(self, cmd, args=None):
        self.n += 1
        self.f.write(json.dumps({"id": self.n, "cmd": cmd, "args": args or {}}) + "\n")
        self.f.flush()
        while True:
            line = json.loads(self.f.readline())
            if line.get("id") == self.n:
                return line


class Kuluu:
    def __init__(self, port):
        self.s = socket.create_connection(("127.0.0.1", port))
        self.f = self.s.makefile("r")

    def send(self, obj):
        self.s.sendall((json.dumps(obj) + "\n").encode())

    def query(self, name):
        self.send({"query": name})
        while True:
            line = json.loads(self.f.readline())
            if line.get("query") == name or (name == "world_input" and "input_mode" in line):
                return line


def pair_state(port_arg, *paths):
    out = subprocess.run(["python3", "scripts/pair_drive.py", "--side", "ref", "--ref-port", str(port_arg), "state", *paths],
                         capture_output=True, text=True).stdout
    try:
        return json.loads(out).get("ref", {})
    except ValueError:
        return {"raw": out[:200]}


def read(probe, ref, kuluu, ref_port):
    r = pair_state(ref_port)
    k = kuluu.query("world_input")
    kpose = (k.get("published_self_pose") or {}).get("pos")
    if probe in ("menu", "hide", "view"):
        return {"ref": {"menu": r.get("menu")}, "kuluu": {"input_mode": k.get("input_mode"), "menu": k.get("menu"),
                                                          "camera": k.get("camera")}}
    if probe in ("autorun", "heal"):
        return {"ref": {"pos": (r.get("player") or {}).get("position"), "status": (r.get("player") or {}).get("status")},
                "kuluu": {"pos": kpose, "input_mode": k.get("input_mode")}}
    if probe == "logout":
        return {"ref": {"chat_tail": (pair_state(ref_port).get("chat") or [])[-2:]},
                "kuluu": {"chat_tail": (kuluu.query("chat_log") or {}).get("lines", [])[-2:]}}
    return {"ref": {}, "kuluu": {}}  # shot: read the file stamps from the shell, see the runsheet


def main(argv):
    ref_port, key_port, probe = int(argv[0]), int(argv[1]), argv[2]
    buttons = argv[3:] or BUTTONS
    ref, kuluu = Ref(ref_port), Kuluu(key_port)
    ref.call("gamepad_attach")
    kuluu.send({"gamepad": {"connection": "connect"}})
    time.sleep(1)
    try:
        for b in buttons:
            before = read(probe, ref, kuluu, ref_port)
            ref_press(ref, b, True)
            kuluu.send({"gamepad": {"button": b, "value": 1}})
            time.sleep(0.4)
            ref_press(ref, b, False)
            kuluu.send({"gamepad": {"button": b, "value": 0}})
            time.sleep(SETTLE[probe])
            after = read(probe, ref, kuluu, ref_port)
            print(json.dumps({"button": b, "probe": probe, "before": before, "after": after}), flush=True)
            for _ in range(2):  # menus: Escape twice, then rest
                for side in (0, 1):
                    if side == 0:
                        subprocess.run(["python3", "scripts/pair_drive.py", "--side", "ref", "--ref-port", str(ref_port), "key", "escape"],
                                       capture_output=True)
                    else:
                        kuluu.send({"key": "escape"})
                time.sleep(0.6)
    finally:
        ref.call("gamepad_detach")
        kuluu.send({"gamepad": {"connection": "disconnect"}})


if __name__ == "__main__":
    main(sys.argv[1:])
