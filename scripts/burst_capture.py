#!/usr/bin/env python3
"""Paired 30 fps burst capture timed to a synthetic GM injection (kuluu-next-ohhb).

  burst_capture.py --out DIR --seconds 6 --lead 1.0 \\
      --ref ref=pid:123 --ref-port 54300 --kuluu kul=pid:456 --agent-socket /path/agent.sock \\
      --line '!inject synthetic/packet.bin'

One capture_windows.py helper records both windows (the host helper lock allows only one). It is armed
first. After every window has a frame and `--lead` seconds have passed, the script sends the GM line to
the reference (control `chat_send`) and then to Kuluu (agent `chat` command). It stamps each send with
`time.monotonic()`, the clock of the frame `t_mono` values. `--resend-every S --resend-count N` repeats
the line on each side to keep injected state alive when the server overwrites it.
Output: the capture_windows.py files plus DIR/burst.json with the send stamps and, per window,
the frames from 0.5 s before to `--window` seconds after the first send. Offsets are frame t_mono minus that side's send stamp.
`--kuluu-keydrive PORT` also runs capture_keydrive.py on the Kuluu FFXI_KEY_DRIVE port from the same
moment and reports it as window `keydrive` (same t_mono clock, 10 to 16 fps). Every window gets a
`freshness` entry: frames are hashed, and `stale` is true when the frame rate looks normal and either
the frames after the send are byte-identical or fewer than 25% of the frame arrivals change content. ScreenCaptureKit can freeze a Kuluu window after an
in-session zone change, so a high fps alone does not prove fresh content.
The helper is stopped and no process stays behind, also on error.
"""
import argparse, hashlib, json, os, signal, socket, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import client_pacing  # noqa: E402
import world_state_guard  # noqa: E402
CAPTURE = os.path.join(HERE, "capture_windows.py")
KEYDRIVE = os.path.join(HERE, "capture_keydrive.py")
KEYDRIVE_LABEL = "keydrive"


def check_capture_exit(proc):
    """Exit with the cause when capture_windows.py ended with exit 4 (blank, off-screen or missing frames)."""
    if proc.returncode == 6:
        sys.exit("capture_windows.py exited 6: ScreenCaptureKit suspended the window (see its WARNING lines); "
                 "queue and rerun, do not score from slower frames.")
    if proc.returncode == 4:
        sys.exit("capture_windows.py exited 4: blank, off-screen or missing frames (see its WARNING lines); "
                 "the burst is not evidence. Show the windows or use capture_keydrive.py, then rerun.")


def capture_blank_flags(kul_label, keydrive_port):
    """capture_windows.py flags: a blank Kuluu window only warns when the key-drive leg also records Kuluu."""
    return ["--allow-blank-for", kul_label] if kul_label and keydrive_port else []


def first_frame_ready(out, labels):
    """True when every label directory already holds a frame image."""
    for label in labels:
        d = os.path.join(out, label)
        if not (os.path.isdir(d) and any(n.endswith(".jpg") for n in os.listdir(d))):
            return False
    return True


def send_schedule(first, every, count):
    """Offsets in seconds from the first send: the send itself, then `count` repeats every `every`."""
    return [first + i * every for i in range(count + 1)] if count > 0 and every > 0 else [first]


def frames_around(frames, stamp, before=0.5, after=3.0):
    """Frames within [stamp-before, stamp+after], each with `offset_s` from `stamp`."""
    return [dict(f, offset_s=f["t_mono"] - stamp) for f in sorted(frames, key=lambda f: f["t_mono"])
            if stamp - before <= f["t_mono"] <= stamp + after]


def analyze(frames, stamp, before=0.5, after=3.0):
    """Frame list and rate summary for one window around its send stamp."""
    near = frames_around(frames, stamp, before, after)
    post = [f for f in near if f["offset_s"] >= 0]
    span = post[-1]["offset_s"] - post[0]["offset_s"] if len(post) > 1 else 0
    return {"send_mono": stamp, "frames_before": len(near) - len(post), "frames_after": len(post),
            "after_fps": (len(post) - 1) / span if span > 0 else 0,
            "first_after_offset_s": post[0]["offset_s"] if post else None,
            "max_gap_after_s": max((y["t_mono"] - x["t_mono"] for x, y in zip(post, post[1:])), default=0),
            "frames": near}


def file_digest(path):
    """SHA-1 of a frame file, or None when it is missing."""
    try:
        with open(path, "rb") as f:
            return hashlib.sha1(f.read()).hexdigest()
    except OSError:
        return None


def freshness(frames, directory, min_frames=4, min_fps=5.0, digest=file_digest):
    """Content-change summary of the post-send frames in `frames` (each with `file` and `offset_s`).

    Counts a change whenever a frame hash differs from the previous one. `effective_fps` is
    changes per second over the post-send span, and `nominal_fps` is frame arrivals per second over
    the same span. `stale` is true when at least `min_frames` frames arrived at `min_fps` or more
    and either no frame differs (frozen surface) or `effective_fps` is below 25% of `nominal_fps`
    (near-frozen). A static scene gives the same result, so compare with another source first.
    """
    post = [f for f in frames if f.get("offset_s", 0) >= 0]
    hashes = [digest(os.path.join(directory, f["file"])) for f in post]
    known = [(f, h) for f, h in zip(post, hashes) if h]
    changes = sum(1 for (_, a), (_, b) in zip(known, known[1:]) if a != b)
    span = known[-1][0]["offset_s"] - known[0][0]["offset_s"] if len(known) > 1 else 0
    nominal = (len(known) - 1) / span if span > 0 else 0
    return {"hashed": len(known), "unique": len(set(h for _, h in known)), "changes": changes,
            "nominal_fps": nominal, "effective_fps": changes / span if span > 0 else 0,
            "stale": len(known) >= min_frames and nominal >= min_fps
                     and (changes == 0 or changes / span < 0.25 * nominal)}


def ref_send(port, line):
    """Run `line` through the reference control `chat_send`; returns the reply."""
    with socket.create_connection(("127.0.0.1", port), timeout=10) as s:
        s.sendall((json.dumps({"id": 1, "cmd": "chat_send", "args": {"line": line}}) + "\n").encode())
        return json.loads(s.makefile().readline())


def kuluu_send(path, line):
    """Send `line` through the Kuluu agent socket `chat` command (kind 0)."""
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(10)
        s.connect(path)
        s.sendall((json.dumps({"cmd": "chat", "kind": 0, "text": line}) + "\n").encode())


def split_target(spec):
    label, sep, rest = spec.partition("=")
    return (label, spec) if sep else (None, spec)


def run(args):
    if args.allow_shared_world_state:
        world_state_guard.allow_shared_world_state()
    try:
        if args.ref:
            world_state_guard.check(args.line, args.ref_port)
        if args.kuluu:
            world_state_guard.check(args.kuluu_line or args.line, args.kuluu_keydrive)
    except world_state_guard.WorldStateRefused as err:
        sys.exit(str(err))
    ref_label, _ = split_target(args.ref) if args.ref else (None, None)
    kul_label, _ = split_target(args.kuluu) if args.kuluu else (None, None)
    targets = [t for t in (args.ref, args.kuluu) if t]
    labels = [l for l in (ref_label, kul_label) if l]
    if len(labels) != len(targets):
        sys.exit("name each target label=spec, for example ref=pid:123")
    cmd = [sys.executable, CAPTURE, "--out", args.out, "--fps", str(args.fps), "--seconds", str(args.seconds),
           "--scale", str(args.scale), *capture_blank_flags(kul_label, args.kuluu_keydrive), *targets]
    os.makedirs(args.out, exist_ok=True)
    proc = subprocess.Popen(cmd)
    kd = None
    sends = []
    try:
        deadline = time.monotonic() + args.ready_timeout
        while not first_frame_ready(args.out, labels):
            if proc.poll() is not None or time.monotonic() > deadline:
                sys.exit("capture did not produce a first frame for every window")
            time.sleep(0.05)
        if args.kuluu_keydrive:
            kd_seconds = args.lead + args.window + 1.0
            kd = subprocess.Popen([sys.executable, KEYDRIVE, "--port", str(args.kuluu_keydrive),
                                   "--out", os.path.join(args.out, KEYDRIVE_LABEL), "--fps", str(args.keydrive_fps),
                                   "--seconds", str(kd_seconds)])
        time.sleep(args.lead)
        t0 = time.monotonic()
        for off in send_schedule(0.0, args.resend_every, args.resend_count):
            time.sleep(max(0.0, t0 + off - time.monotonic()))
            kul_line = args.kuluu_line or args.line
            for side, fn in (("ref", lambda: ref_send(args.ref_port, args.line)),
                             ("kuluu", lambda: kuluu_send(args.agent_socket, kul_line))):
                if not (args.ref if side == "ref" else args.kuluu):
                    continue
                stamp = time.monotonic()
                fn()
                sends.append({"side": side, "send_mono": stamp, "done_mono": time.monotonic(), "line": args.line if side == "ref" else kul_line})
        proc.wait(timeout=max(1.0, args.seconds + 20))
        if kd:
            kd.wait(timeout=60)
    finally:
        if kd and kd.poll() is None:
            kd.kill()
        if proc.poll() is None:
            proc.send_signal(signal.SIGINT)
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()
    check_capture_exit(proc)
    labels = {"ref": ref_label, "kuluu": kul_label}
    if args.kuluu_keydrive:
        labels["keydrive"] = KEYDRIVE_LABEL
    return sends, labels


def write_report(out, sends, labels, window):
    with open(os.path.join(out, "capture.json")) as f:
        cap = json.load(f)
    report = {"sends": sends, "window_s": window, "windows": {}}
    for side, label in labels.items():
        firsts = [s["send_mono"] for s in sends if s["side"] == ("kuluu" if side == "keydrive" else side)]
        if not (label and firsts):
            continue
        if side == "keydrive":
            path = os.path.join(out, label, "timestamps.json")
            if not os.path.exists(path):
                continue
            with open(path) as f:
                frames = [x for x in json.load(f)["frames"] if x.get("t_file_mono") is not None]
        elif label in cap["captures"]:
            frames = cap["captures"][label]["frames"]
        else:
            continue
        w = analyze(frames, firsts[0], 0.5, window)
        w["freshness"] = freshness(w["frames"], os.path.join(out, label))
        w["blank_check"] = cap["captures"].get(label, {}).get("blank_check")
        report["windows"][label] = w
    with open(os.path.join(out, "burst.json"), "w") as f:
        json.dump(report, f, indent=1)
    return report


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True)
    ap.add_argument(world_state_guard.OVERRIDE_FLAG, action="store_true", help="send world-state GM lines to a client on shared xi-trial")
    ap.add_argument("--ref", help="label=spec window target of the reference, e.g. ref=pid:123")
    ap.add_argument("--ref-port", type=int, help="reference control port you own")
    ap.add_argument("--kuluu", help="label=spec window target of Kuluu, e.g. kul=pid:456")
    ap.add_argument("--agent-socket", help="Kuluu FFXI_AGENT_LISTEN Unix socket path you own")
    ap.add_argument("--line", required=True, help="GM line, e.g. '!inject synthetic/x.bin'")
    ap.add_argument("--kuluu-line", help="line for Kuluu when it differs from --line (each side injects its own remote ids)")
    ap.add_argument("--seconds", type=float, default=6.0, help="capture length")
    ap.add_argument("--lead", type=float, default=1.0, help="seconds of capture before the send")
    ap.add_argument("--window", type=float, default=3.0, help="seconds after the send kept in burst.json")
    ap.add_argument("--fps", type=float, default=30)
    ap.add_argument("--scale", type=float, default=0.5)
    ap.add_argument("--ready-timeout", type=float, default=90)
    ap.add_argument("--resend-every", type=float, default=0.0, help="repeat the line every S seconds")
    ap.add_argument("--resend-count", type=int, default=0, help="number of repeats")
    ap.add_argument("--kuluu-keydrive", type=int, help="Kuluu FFXI_KEY_DRIVE port: also record a key-drive screenshot leg")
    ap.add_argument("--keydrive-fps", type=float, default=30, help="requested key-drive rate; the client sets the real one")
    a = ap.parse_args(argv)
    if a.ref and a.ref_port is None or a.kuluu and not a.agent_socket:
        ap.error("--ref needs --ref-port and --kuluu needs --agent-socket")
    if not (a.ref or a.kuluu):
        ap.error("give --ref, --kuluu, or both")
    client_pacing.require([a.ref_port if a.ref else None, a.agent_socket if a.kuluu else None], a.fps, "burst_capture")
    sends, labels = run(a)
    rep = write_report(a.out, sends, labels, a.window)
    for label, w in rep["windows"].items():
        fr = w["freshness"]
        bc = w.get("blank_check")
        if bc and bc["sampled"] and bc["blank"]:
            print(f'WARNING {label}: {bc["blank"]}/{bc["sampled"]} sampled frames are blank (locked display, occluded or hidden window, '
                  "or client not rendering); the frame list is not evidence. Raise the window and rerun.")
        if fr["stale"]:
            print(f"WARNING {label}: stale surface (frames identical or near-frozen after the send); fps is not evidence")
        print(f'{label}: {w["frames_before"]} frames before, {w["frames_after"]} after, '
              f'{w["after_fps"]:.1f} fps, max gap {w["max_gap_after_s"]*1000:.0f} ms, '
              f'{fr["effective_fps"]:.1f} changing fps, stale={fr["stale"]}')
    return 0


if __name__ == "__main__":
    sys.exit(main())
