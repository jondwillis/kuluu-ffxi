#!/usr/bin/env python3
"""Kuluu-only readings for the stage 45 and 46 runsheets, over one key-drive connection.

  kuluu_probe_implement-d433-w286.py cam PORT
      print the camera block and the published player pose
  kuluu_probe_implement-d433-w286.py axis PORT AXIS VALUE SECONDS
      hold a synthetic pad axis (left_x, left_y, right_x, right_y) and print the planar speed
"""
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
import pair_drive  # noqa: E402

SETTLE = 0.5


def world_inputs(port, messages):
    replies = pair_drive.Kuluu(key_port=port).drive(messages, read=1.0)
    return [r for r in replies if r.get("query") == "world_input"]


def cam(port):
    state = world_inputs(port, [{"query": "world_input"}])[-1]
    print(json.dumps({"camera": state.get("camera"), "self": state.get("published_self_pose")}))


def axis(port, name, value, seconds):
    query = {"query": "world_input"}
    first, last = world_inputs(port, [
        {"gamepad": {"connection": "connect"}},
        {"gamepad": {"axis": name, "value": value}},
        SETTLE, query, seconds, query,
        {"gamepad": {"axis": name, "value": 0}},
        {"gamepad": {"connection": "disconnect"}},
    ])
    a, b = first["published_self_pose"]["pos"], last["published_self_pose"]["pos"]
    moved = math.hypot(b["x"] - a["x"], b["y"] - a["y"])
    print(json.dumps({"axis": name, "value": value, "moved": round(moved, 3), "yalm_per_s": round(moved / seconds, 2)}))


def main(argv):
    if len(argv) == 3 and argv[1] == "cam":
        cam(int(argv[2]))
    elif len(argv) == 6 and argv[1] == "axis":
        axis(int(argv[2]), argv[3], float(argv[4]), float(argv[5]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
