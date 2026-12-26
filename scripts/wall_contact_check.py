#!/usr/bin/env python3
"""Repeatable Kuluu wall-contact check (kuluu-next-0cy.9).

Stages the local character against a wall, holds forward, reads the per-frame
`kuluu_render::self_facing` trace (published pose, requested step, rendered yaw,
published heading), and asserts the pass rules below. It needs no reference client.
The thresholds come from the pinned reference traces (4cb22de, game 30261102_0):

  head-on   the position alternates every 30 Hz frame between two points one run step (0.17 yalm)
            apart, and the heading holds exactly on contact frames.
  oblique   it slides, turns toward the wall tangent by 0.60 rad in total (largest frame
            change 0.22 rad), then holds in the corner. It steps backward along its path twice
            in the corner. Concave-corner jitter is baseline.

Pass rules, applied to the frames from the first to the last with the forward key held:
  1. Wall reached: 30 or more frames from the first contact frame to the key release. A frame is
     contact when its displacement leaves the requested direction by more than 20 degrees or falls
     below 40% of a run step.
  2. Position: no two frames average a step over 0.30 yalm (reference worst 0.219, one run step 0.17).
     A frame longer than 0.1 s, and the frame after it, are skipped: a start hitch and its catch-up step
     are the renderer, not the wall.
     Head-on, the last 60 held frames lie within 0.26 yalm (one run step plus margin).
     Oblique, at most 4 frames step backward along the net slide direction by over 0.05 yalm.
  3. Rendered facing: no frame turns more than 0.6 rad (34 degrees; reference worst 0.22), no two consecutive
     turns of opposite sign both exceed 0.15 rad, and the whole run spans at most 90 degrees.
     Head-on, the contact frames span at most 0.02 rad.
  4. Published heading (1/256 turn): head-on, the contact frames differ by at most 1 unit.
     Oblique, no frame changes it by more than 12 units and the run spans at most 64 units.

The release after the hold is reported and not asserted: the end-of-slide ease and the
head-on release phase belong to kuluu-next-0cy.11. So does the blocked-end snap: Kuluu turns
0.55 rad in one frame in the Port San corner pocket where the reference turns 0.22 rad. The
oblique frame limit of 0.6 rad admits it, so watch `max_yaw_step` for a rise.

  wall_contact_check.py list
  wall_contact_check.py analyze TRACE.log --kind headon|oblique
  wall_contact_check.py run CASE... --slot N --credentials FILE --character NAME \\
      --executable PATH [--server-ports P,P,P,P] [--out DIR]

`run` needs a local server slot (`synthetic_provider.py local any lock acquire --why db`), its
credentials (`local N creds SOURCE OUT`), and a build. It stages the character through
`local N sql` while offline, launches `run-client.py --timing`, holds numpad8, and ends the client.
"""
import argparse
import json
import math
import re
import socket
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import key_drive_reply  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent

RUN_STEP = 0.17
STEP_MAX = 0.30
HEADON_BOX = 0.26
CONTACT_MIN_FRAMES = 30
HITCH = 0.1
CONTACT_ANGLE = math.radians(20)
CONTACT_SLOW = 0.4
RAMP_FRAMES = 4
YAW_STEP_MAX = 0.6
YAW_ZIGZAG = 0.15
YAW_SPAN_MAX = math.pi / 2
HEADON_YAW_SPAN = 0.02
HEADING_UNITS = 256
HEADON_HEADING_SPAN = 1
OBLIQUE_HEADING_STEP = 12
OBLIQUE_HEADING_SPAN = 64
OBLIQUE_BACKSTEPS_MAX = 4
BACKSTEP = 0.05

# Staging rows: zone, x, y, z, rot (1/256 turn). The Port San d'Oria pair is the wall the
# reference traces were recorded against (x about 19.5 at y -142, a flat face).
CASES = {
    "sandoria-headon": dict(kind="headon", zone=232, pos=(17.12, -8.0, -142.0), rot=0, hold=5.0,
                            note="Port San d'Oria flat wall, forward at rot 0"),
    "sandoria-oblique": dict(kind="oblique", zone=232, pos=(17.12, -8.0, -142.0), rot=215, hold=6.0,
                             note="Port San d'Oria, forward at rot 215: slide, then the corner pocket"),
    "bastok-headon": dict(kind="headon", zone=234, pos=(-120.89, 0.0, -65.58), rot=0, hold=5.0,
                          note="Bastok Mines stone wall, 61 yalm wide and 18 high: forward at rot 0"),
    "bastok-oblique": dict(kind="oblique", zone=234, pos=(-120.89, 0.0, -65.58), rot=226, hold=6.0,
                           note="Bastok Mines, same wall at 42 degrees off the normal: slide along it"),
}

ANSI = re.compile(r"\x1b\[[0-9;]*m")
FIELDS = re.compile(r"(\w+)=(\S+)")


class Frame:
    def __init__(self, t, x, z, yaw, heading, tx, tz):
        self.t, self.x, self.z, self.yaw, self.heading, self.tx, self.tz = t, x, z, yaw, heading, tx, tz


def parse_trace(text):
    """Frames from `rendered self facing` lines; other lines are ignored."""
    frames = []
    for line in text.splitlines():
        if "rendered self facing" not in line:
            continue
        f = dict(FIELDS.findall(ANSI.sub("", line.split("rendered self facing", 1)[1])))
        try:
            frames.append(Frame(float(f["elapsed"]), float(f["x"]), float(f["z"]), float(f["yaw"]),
                                int(f["heading"]), float(f["travel_x"]), float(f["travel_z"])))
        except (KeyError, ValueError):
            continue
    return frames


def wrap(a):
    return (a + math.pi) % (2 * math.pi) - math.pi


def held_run(frames):
    """Indices of the first and last frame with a requested step, or None."""
    idx = [i for i, f in enumerate(frames) if math.hypot(f.tx, f.tz) > 1e-4]
    return (idx[0], idx[-1]) if idx else None


def evaluate(frames, kind):
    """Return (metrics, failures) for one held-forward run against a wall."""
    run = held_run(frames)
    if run is None:
        return {}, ["no frame has a requested step: the forward key never reached the client"]
    w = frames[run[0]:run[1] + 1]
    fails = []
    steps = []
    contact = []
    for j in range(1, len(w)):
        a, b = w[j - 1], w[j]
        dx, dz = b.x - a.x, b.z - a.z
        dt30 = (b.t - a.t) * 30.0
        mag = math.hypot(dx, dz)
        steps.append((mag, dt30))
        if j < RAMP_FRAMES:
            continue
        req = math.atan2(b.tz, b.tx)
        off = abs(wrap(math.atan2(dz, dx) - req)) if mag > 1e-4 else math.pi
        if mag < CONTACT_SLOW * RUN_STEP * max(1.0, dt30) or off > CONTACT_ANGLE:
            contact.append(j)
    first = contact[0] if contact else len(w)
    cframes = w[max(first - 1, 0):]
    span_frames = len(w) - first
    m = {"held_frames": len(w), "contact_frames": span_frames}
    if span_frames < CONTACT_MIN_FRAMES:
        fails.append(f"wall not reached: {span_frames} contact frames, need {CONTACT_MIN_FRAMES}")
    late = [d > HITCH * 30.0 or (i > 0 and steps[i - 1][1] > HITCH * 30.0) for i, (_, d) in enumerate(steps)]
    pairs = [(steps[i][0] + steps[i + 1][0]) / max(2.0, steps[i][1] + steps[i + 1][1])
             for i in range(len(steps) - 1) if not (late[i] or late[i + 1])]
    worst = max(pairs, default=0.0)
    m["max_step"] = round(worst, 4)
    if worst > STEP_MAX:
        fails.append(f"two-frame position step {worst:.3f} yalm exceeds {STEP_MAX}")
    dyaws = [wrap(w[j].yaw - w[j - 1].yaw) for j in range(1, len(w))]
    m["max_yaw_step"] = round(max((abs(d) for d in dyaws), default=0.0), 4)
    if m["max_yaw_step"] > YAW_STEP_MAX:
        fails.append(f"rendered facing turned {m['max_yaw_step']:.3f} rad in one frame, limit {YAW_STEP_MAX}")
    zig = sum(1 for a, b in zip(dyaws, dyaws[1:]) if a * b < 0 and abs(a) > YAW_ZIGZAG and abs(b) > YAW_ZIGZAG)
    m["yaw_zigzags"] = zig
    if zig:
        fails.append(f"rendered facing flipped back and forth {zig} times")
    unwrapped = [w[0].yaw]
    for d in dyaws:
        unwrapped.append(unwrapped[-1] + d)
    span = max(unwrapped) - min(unwrapped)
    m["yaw_span"] = round(span, 4)
    if span > YAW_SPAN_MAX:
        fails.append(f"rendered facing spans {math.degrees(span):.0f} degrees, limit 90")
    hs = [wrap_units(w[j].heading - w[j - 1].heading) for j in range(1, len(w))]
    if kind == "headon":
        cy = [f.yaw for f in cframes]
        cspan = max(cy) - min(cy) if cy else 0.0
        m["contact_yaw_span"] = round(cspan, 4)
        if cspan > HEADON_YAW_SPAN:
            fails.append(f"head-on contact facing changed {cspan:.3f} rad, limit {HEADON_YAW_SPAN}")
        ch = [f.heading for f in cframes]
        hspan = max(abs(wrap_units(a - b)) for a in ch for b in ch) if ch else 0
        m["contact_heading_span"] = hspan
        if hspan > HEADON_HEADING_SPAN:
            fails.append(f"head-on published heading changed {hspan} units, limit {HEADON_HEADING_SPAN}")
        tail = w[-60:]
        box = max((math.hypot(a.x - b.x, a.z - b.z) for a in tail for b in tail), default=0.0)
        m["contact_box"] = round(box, 4)
        if box > HEADON_BOX:
            fails.append(f"head-on contact positions spread {box:.3f} yalm, limit {HEADON_BOX}")
    else:
        worst_h = max((abs(d) for d in hs), default=0)
        m["max_heading_step"] = worst_h
        if worst_h > OBLIQUE_HEADING_STEP:
            fails.append(f"published heading changed {worst_h} units in one frame, limit {OBLIQUE_HEADING_STEP}")
        hh = [w[0].heading]
        for d in hs:
            hh.append(hh[-1] + d)
        hspan = max(hh) - min(hh)
        m["heading_span"] = hspan
        if hspan > OBLIQUE_HEADING_SPAN:
            fails.append(f"published heading spans {hspan} units, limit {OBLIQUE_HEADING_SPAN}")
        net = (w[-1].x - cframes[0].x, w[-1].z - cframes[0].z)
        norm = math.hypot(*net)
        back = 0
        if norm > 0.5:
            for j in range(1, len(w)):
                along = ((w[j].x - w[j - 1].x) * net[0] + (w[j].z - w[j - 1].z) * net[1]) / norm
                if along < -BACKSTEP:
                    back += 1
        m["backward_steps"] = back
        if back > OBLIQUE_BACKSTEPS_MAX:
            fails.append(f"oblique slide stepped backward along its path {back} times, limit {OBLIQUE_BACKSTEPS_MAX}")
    after = frames[run[1] + 1:]
    if after:
        tail = after[-1]
        m["release_yaw_turn"] = round(wrap(tail.yaw - w[-1].yaw), 4)
    return m, fails


def wrap_units(d):
    return (d + HEADING_UNITS // 2) % HEADING_UNITS - HEADING_UNITS // 2


def report(name, kind, metrics, fails):
    print(json.dumps({"case": name, "kind": kind, "pass": not fails, "metrics": metrics, "failures": fails}))
    return not fails


def sql(slot, statement):
    out = subprocess.run([sys.executable, str(ROOT / "scripts/synthetic_provider.py"), "local", str(slot), "sql", statement],
                         capture_output=True, text=True, check=True)
    return out.stdout


def wait_offline(slot, character, timeout=180):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        n = sql(slot, f"SELECT COUNT(*) FROM accounts_sessions s JOIN chars c ON c.charid = s.charid "
                      f"WHERE c.charname = '{character}'")
        if n.split()[-1] == "0":
            return
        time.sleep(3)
    raise SystemExit(f"{character} still has a session after {timeout} s")


def stage(slot, character, case):
    x, y, z = case["pos"]
    wait_offline(slot, character)
    sql(slot, f"UPDATE chars SET pos_zone={case['zone']}, pos_prevzone={case['zone']}, pos_x={x}, pos_y={y}, "
              f"pos_z={z}, pos_rot={case['rot']}, moghouse=0 WHERE charname='{character}'")


class Drive:
    def __init__(self, port):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=5)
        self.sock.settimeout(10)
        self.buf = b""

    def send(self, value, reply=False):
        self.sock.sendall((json.dumps(value) + "\n").encode())
        if not reply:
            return None
        while b"\n" not in self.buf:
            piece = self.sock.recv(65536)
            if not piece:
                raise RuntimeError("key-drive closed")
            self.buf += piece
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)

    def close(self):
        self.sock.close()


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def run_case(name, case, args, out):
    import os
    stage(args.slot, args.character, case)
    port = free_port()
    log = out / f"{name}.log"
    env = dict(os.environ, FFXI_KEY_DRIVE=f"127.0.0.1:{port}", FFXI_WINDOW_SIZE="1280x720", KULUU_WINDOW_HIDDEN="1",
               RUST_LOG="warn,kuluu_render::self_facing=trace")
    argv = [sys.executable, str(ROOT / "scripts/run-client.py"), "--executable", args.executable, "--credentials",
            args.credentials, "--character", args.character, "--menu-profile", "baseline", "--timing"]
    if args.server_ports:
        argv += ["--server-ports", args.server_ports]
    with log.open("wb") as fh:
        client = subprocess.Popen(argv, cwd=ROOT, env=env, stdout=fh, stderr=subprocess.STDOUT)
    try:
        deadline = time.monotonic() + 300
        while True:
            if client.poll() is not None:
                raise RuntimeError(f"client exited {client.returncode} before zone-in; see {log}")
            if time.monotonic() > deadline:
                raise RuntimeError("zone-in timeout")
            try:
                d = Drive(port)
                world = d.send({"query": "world_input"}, True)
                d.close()
                if world.get("session", {}).get("status") == "in_zone":
                    break
            except (OSError, ValueError, RuntimeError):
                pass
            time.sleep(1)
        time.sleep(6)
        d = Drive(port)
        d.send({"key": "numpad8", "down": True})
        time.sleep(case["hold"])
        d.send({"key": "numpad8", "down": False})
        time.sleep(2.0)
        d.send({"reset": True})
        d.close()
    finally:
        subprocess.run([sys.executable, str(ROOT / "scripts/stop_client.py"), "--key-drive", str(port)], check=False)
        try:
            client.wait(timeout=60)
        except subprocess.TimeoutExpired:
            client.terminate()
    return parse_trace(log.read_text(errors="replace"))


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = p.add_subparsers(dest="verb", required=True)
    sub.add_parser("list")
    a = sub.add_parser("analyze")
    a.add_argument("trace")
    a.add_argument("--kind", choices=("headon", "oblique"), required=True)
    r = sub.add_parser("run")
    r.add_argument("cases", nargs="*")
    r.add_argument("--slot", type=int, required=True)
    r.add_argument("--credentials", required=True)
    r.add_argument("--character", required=True)
    r.add_argument("--executable", required=True)
    r.add_argument("--server-ports")
    r.add_argument("--out", default=str(ROOT / "build" / "wall-contact"))
    args = p.parse_args()
    if args.verb == "list":
        for n, c in CASES.items():
            print(f"{n:18} {c['kind']:8} zone {c['zone']} pos {c['pos']} rot {c['rot']} hold {c['hold']} s  {c['note']}")
        return 0
    if args.verb == "analyze":
        metrics, fails = evaluate(parse_trace(Path(args.trace).read_text(errors="replace")), args.kind)
        return 0 if report(args.trace, args.kind, metrics, fails) else 1
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    names = args.cases or list(CASES)
    ok = True
    for name in names:
        if name not in CASES:
            raise SystemExit(f"unknown case {name}; run `list`")
        frames = run_case(name, CASES[name], args, out)
        metrics, fails = evaluate(frames, CASES[name]["kind"])
        ok = report(name, CASES[name]["kind"], metrics, fails) and ok
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
