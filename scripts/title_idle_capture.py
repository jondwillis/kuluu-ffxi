#!/usr/bin/env python3
"""Idle a reference client and a Kuluu client at the title screen and record both (kuluu-next-vflv).

Launch the clients without a character so neither signs in past the title:
  python3 scripts/run-reference.py --accept-agreement            # stops at the lobby menu (loby2win)
  FFXI_KEY_DRIVE=<port> KULUU_UNFOCUSED_CONTINUOUS=1 \\
    python3 scripts/run-client.py --graphics-profile saved       # stops at the sign-in screen
The reference title (lobby menu) draws the expansion flythrough over the logo. Kuluu draws its
title flight behind the sign-in panel. With --character the reference and Kuluu both sign in
and the title is never reached; use no character here.

This tool verifies that each client is still at the title, runs scripts/capture_windows.py on both
windows with the shared t_mono clock, and records the reference expansion mask the title reads
(guest [0x10457B44]). Kuluu's pre-sign-in mask is the install excode_client, shown in its sign-in
footer install line; pass it with --kuluu-note when known.

  title_idle_capture.py --ref-port 54300 --ref-pid N --kuluu-port 55790 --kuluu-pid M \\
      --out artifacts/<dir> --seconds 180 --fps 4
"""
import argparse, json, socket, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REF_TITLE_MENUS = {"ptc8lice", "loby2win", "dbnamese"}
MASK_ADDRESS = 0x10457B44


def line_call(port, payload, reply_lines=1):
    with socket.create_connection(("127.0.0.1", port), timeout=10) as s:
        s.sendall((json.dumps(payload) + "\n").encode())
        buf = b""
        while buf.count(b"\n") < reply_lines:
            d = s.recv(65536)
            if not d:
                break
            buf += d
    return json.loads(buf.split(b"\n")[0])


def reference_state(port):
    """Menu name, login status and expansion mask of a reference client at its title."""
    code = f"return {{ mask = xi.memory.read_uint32(0x{MASK_ADDRESS:08X}) }}"
    state = line_call(port, {"id": 1, "cmd": "state", "args": {}})["result"]
    mask = line_call(port, {"id": 2, "cmd": "lua", "args": {"code": code}})["result"]
    return {"menu": state.get("menu"), "login_status": state.get("login_status"), "mask": mask["mask"]}


def kuluu_state(port):
    reply = line_call(port, {"query": "world_input"})
    return {"app_phase": reply["session"]["app_phase"], "zone_id": reply.get("zone_id")}


def at_title(ref, kuluu):
    problems = []
    if ref["login_status"] != 0 or ref["menu"] not in REF_TITLE_MENUS:
        problems.append(f"reference is past the title: {ref}")
    if kuluu["app_phase"] != "launcher":
        problems.append(f"Kuluu is past the launcher: {kuluu}")
    return problems


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref-port", type=int, required=True)
    ap.add_argument("--ref-pid", type=int, required=True)
    ap.add_argument("--kuluu-port", type=int, required=True, help="FFXI_KEY_DRIVE port of your Kuluu client")
    ap.add_argument("--kuluu-pid", type=int, required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--seconds", type=float, default=180)
    ap.add_argument("--fps", type=float, default=4)
    ap.add_argument("--kuluu-note", default="")
    a = ap.parse_args(argv)
    ref, kuluu = reference_state(a.ref_port), kuluu_state(a.kuluu_port)
    problems = at_title(ref, kuluu)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 2
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    cap = subprocess.run([sys.executable, str(ROOT / "scripts/capture_windows.py"), "--out", str(out), "--fps", str(a.fps),
                          "--seconds", str(a.seconds), f"ref=pid:{a.ref_pid}", f"kuluu=pid:{a.kuluu_pid}"])
    if cap.returncode == 6:
        print("capture_windows.py exited 6: ScreenCaptureKit suspended a window; queue and rerun, "
              "no title_idle.json written", file=sys.stderr)
        return 6
    if cap.returncode == 4:
        print("capture_windows.py exited 4: blank, off-screen or missing frames (see its WARNING lines); "
              "no title_idle.json written", file=sys.stderr)
        return 4
    cap.check_returncode()
    after = (reference_state(a.ref_port), kuluu_state(a.kuluu_port))
    meta = {"reference_before": ref, "reference_after": after[0], "kuluu_before": kuluu, "kuluu_after": after[1],
            "reference_mask_hex": hex(ref["mask"]), "kuluu_note": a.kuluu_note, "seconds": a.seconds, "fps": a.fps,
            "still_at_title": not at_title(*after)}
    (out / "title_idle.json").write_text(json.dumps(meta, indent=1) + "\n")
    print(json.dumps(meta))
    return 0 if meta["still_at_title"] else 3


if __name__ == "__main__":
    sys.exit(main())
