#!/usr/bin/env python3
"""Paired cast capture: an aligned frame burst on both clients, fired with the cast (kuluu-next-f6s0.27.93).

  cast_capture.py --out build/<actor>/raiton --ref ref=pid:123 --ref-port 54538 \\
      --ref-line '/ma "Raiton: Ichi" <t>' --agent-socket /tmp/kuluu-a.sock --key-drive 54638 \\
      --spell-id 323 --target-id 17188865 --target-index 1793 [--ref-tap]

Each client records through its own channel, so neither starves the other:
- Reference: capture_windows.py (ScreenCaptureKit) on the reference window only, armed first.
- Kuluu: one key-drive `capture_burst` request on a short connection that closes at once. The client
  reads its own window back every frame and writes timestamps.json, so key-drive stays free for queries.
  Burst frames move to the host t_mono clock through `started_unix_s` and the host mono-minus-wall offset.
When both legs have a first frame and `--lead` seconds have passed, the script sends the reference line
(control `chat_send`) and the Kuluu agent action `cast_magic`. `target_index` is the entity act_index.
It stamps each send with time.monotonic(), the clock of every frame t_mono.

Cast-start stamps (optional, both kept beside the send stamps):
- `--watch REGEX` (default 'casting') polls both chat logs after the send and stamps the first matching
  line per side. Reference chat state can lag a send by seconds, so its chat stamp is an upper bound.
- `--ref-tap` installs the reference packet tap for 0x028 with payload, and stamps the first record whose
  action category is magic start (8). It removes the tap afterwards.

Output DIR/cast_capture.json: sends, cast-start stamps, per-side frames with offsets from the side's
send stamp, rate and freshness, and `pairs`: on a grid of `--step` seconds, the nearest frame per side.
`pairs_cast_start` uses the cast-start stamps instead when both sides have one.
The Kuluu window must stay visible during a burst, so the run holds the host focus lease.
Exit 0 when both sides have fresh frames at `--min-fps` or more after the send, 2 otherwise.
Not yet validated live: the next paired worker runs it and records the result on the Bead.
"""
import argparse, contextlib, json, os, re, signal, socket, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import burst_capture  # noqa: E402
import capture_keydrive  # noqa: E402
import key_drive_reply  # noqa: E402
import client_pacing  # noqa: E402
import pair_drive  # noqa: E402
import reference_packet_tap  # noqa: E402
import world_state_guard  # noqa: E402
from focus_cue import hold  # noqa: E402

CAPTURE = HERE / "capture_windows.py"
REF_LABEL, KULUU_LABEL = "ref", "kuluu"
ACTION_PACKET = 0x028
MAGIC_START = 8  # 0x028 cmd_no for "starts casting"
BEFORE_S = 0.5
MAX_BURST = 3600  # the client refuses a capture_burst count above this


# --- pure logic ------------------------------------------------------------------------------

def mono_minus_wall(rounds=5, mono=time.monotonic, wall=time.time):
    """Host time.monotonic() minus time.time(), from the tightest of several reads."""
    best = None
    for _ in range(rounds):
        a = mono()
        w = wall()
        b = mono()
        if best is None or b - a < best[1]:
            best = ((a + b) / 2 - w, b - a)
    return best[0]


def burst_frames_on_host(doc, offset):
    """Written frames of a client capture_burst document with host `t_mono` (request time).

    The client stamps `request_s` from its burst start, and `started_unix_s` is that start on the wall
    clock. `offset` is host mono minus wall. The image is the frame rendered at the request.
    """
    start = doc["started_unix_s"] + offset
    return [{"file": f["file"], "t_mono": start + f["request_s"], "index": f["index"], "frame": f.get("frame")}
            for f in doc.get("frames", []) if f.get("written_s") is not None]


def burst_start_delay(doc, offset, request_mono):
    """Seconds from the host burst request to the client burst start; a sanity check of the clock map."""
    return doc["started_unix_s"] + offset - request_mono


def burst_count(fps, lead, window, margin=1.0):
    """Frames to ask for so the burst covers the lead, the window and a margin."""
    return max(1, min(MAX_BURST, round(fps * (lead + window + margin))))


def cast_action(spell_id, target_id, target_index):
    """The Kuluu agent `action` line for a cast_magic at an entity."""
    return {"cmd": "action", "target_id": int(target_id), "target_index": int(target_index),
            "kind": {"kind": "cast_magic", "spell_id": int(spell_id), "pos_x": 0.0, "pos_y": 0.0, "pos_z": 0.0}}


def unpack_bits(data, offset, width):
    """`width` bits at bit `offset`, low bit first within each byte (0x028 packing)."""
    value = 0
    for i in range(width):
        pos = offset + i
        if pos >> 3 >= len(data):
            return None
        value |= (data[pos >> 3] >> (pos & 7) & 1) << i
    return value


def action_fields(hex_text):
    """Caster id and category of an 0x028 payload in hex, or None.

    Bit offsets count from the packet header. A payload without the header word is shifted by 4 bytes.
    """
    try:
        data = bytes.fromhex(hex_text)
    except (TypeError, ValueError):
        return None
    if len(data) >= 2 and (data[0] | data[1] << 8) & 0x1FF != ACTION_PACKET:
        data = bytes(4) + data
    caster, category = unpack_bits(data, 40, 32), unpack_bits(data, 82, 4)
    return None if caster is None or category is None else {"caster": caster, "category": category}


def first_cast_start(records, after_mono, caster=None):
    """The first tap record at or after `after_mono` with category magic start (and the caster if given)."""
    for r in sorted(records, key=lambda r: r["t_mono"]):
        if r["t_mono"] < after_mono or r.get("id") != ACTION_PACKET:
            continue
        f = action_fields(r.get("hex", ""))
        if f and f["category"] == MAGIC_START and (caster is None or f["caster"] == caster):
            return dict(r, **f)
    return None


def first_match(lines, pattern):
    """The first chat line whose text matches `pattern`, or None."""
    rx = re.compile(pattern)
    return next((l for l in lines if rx.search(l.get("text") or "")), None)


def nearest(frames, offset):
    """The frame whose `offset_s` is nearest to `offset`, or None."""
    return min(frames, key=lambda f: abs(f["offset_s"] - offset), default=None)


def pair_table(ref_frames, kul_frames, ref_anchor, kul_anchor, start, end, step, tol):
    """Nearest frame per side on a fixed grid of offsets from each side's anchor.

    `ok` is true when both nearest frames lie within `tol` seconds of the grid offset.
    """
    ref = [dict(f, offset_s=f["t_mono"] - ref_anchor) for f in ref_frames]
    kul = [dict(f, offset_s=f["t_mono"] - kul_anchor) for f in kul_frames]
    rows, n = [], int(round((end - start) / step))
    for i in range(n + 1):
        t = start + i * step
        r, k = nearest(ref, t), nearest(kul, t)
        row = {"offset_s": round(t, 4),
               "ref": r and {"file": r["file"], "delta_s": r["offset_s"] - t},
               "kuluu": k and {"file": k["file"], "delta_s": k["offset_s"] - t}}
        row["ok"] = bool(r and k and abs(row["ref"]["delta_s"]) <= tol and abs(row["kuluu"]["delta_s"]) <= tol)
        rows.append(row)
    return rows


def side_verdict(window, fresh, min_fps):
    """Reasons a side is not usable after the send; empty when it is."""
    reasons = []
    if window["frames_after"] < 2:
        reasons.append("fewer than 2 frames after the send")
    elif window["after_fps"] < min_fps:
        reasons.append(f'{window["after_fps"]:.1f} fps after the send < {min_fps:g}')
    if fresh["stale"]:
        reasons.append("stale frames (identical or near-frozen after the send)")
    return reasons


# --- live legs -------------------------------------------------------------------------------

def start_burst(key_port, out_dir, fps, count, timeout=5.0):
    """Send one capture_burst line on its own key-drive connection and close it. Returns the send stamp."""
    line = {"capture_burst": {"dir": str(Path(out_dir).absolute()), "fps": fps, "count": count}}
    with socket.create_connection(("127.0.0.1", key_port), timeout=timeout) as s:
        stamp = time.monotonic()
        s.sendall((json.dumps(line) + "\n").encode())
        reason = key_drive_reply.finish(s)
    if reason:
        raise RuntimeError(f"key-drive refused the burst: {reason}")
    return stamp


def wait_file(path, timeout, alive=lambda: True):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if os.path.exists(path):
            return True
        if not alive():
            return False
        time.sleep(0.05)
    return False


def wait_json(path, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if os.path.exists(path):
            try:
                with open(path) as f:
                    return json.load(f)
            except ValueError:
                pass  # still being written
        time.sleep(0.1)
    return None


def stop(proc, timeout=30):
    """SIGINT capture_windows.py so it stops its helper and still writes capture.json; kill it on timeout."""
    if proc and proc.poll() is None:
        proc.send_signal(signal.SIGINT)
        try:
            proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            proc.kill()


def check_capture_exit(proc):
    """Exit with the cause when capture_windows.py ended with exit 4 (blank, off-screen or missing frames)."""
    if proc.returncode == 6:
        sys.exit("capture_windows.py exited 6: ScreenCaptureKit suspended the window (see its WARNING lines); "
                 "queue and rerun, do not score from slower frames.")
    if proc.returncode == 4:
        sys.exit("capture_windows.py exited 4: blank, off-screen or missing reference frames (see its WARNING lines); "
                 "the capture is not evidence. Show the window or use capture_keydrive.py, then rerun.")


def tap_lua(port, code):
    """Run one tap Lua chunk on a connection that closes after the reply.

    Other calls in this run open their own control connections, so no connection is held open.
    """
    ctl = reference_packet_tap.Control(port)
    try:
        return ctl.lua(code)
    finally:
        ctl.sock.close()


def read_tap(port):
    """Drain the reference packet tap and stamp its records on the host t_mono clock."""
    ctl = reference_packet_tap.Control(port)
    try:
        off, err = reference_packet_tap.clock_offset(ctl)
        doc = ctl.lua(reference_packet_tap.READ.replace("@TAP@", reference_packet_tap.TAP).replace("@CLEAR@", "true"))
    finally:
        ctl.sock.close()
    doc = reference_packet_tap.to_monotonic(doc, off)
    doc["clock_offset"] = {"xi_minus_monotonic_s": off, "error_s": err}
    return doc


def watch_chat(ref, kul, marks, pattern, until, ref_interval, kul_interval):
    """Poll both chat logs until each side shows `pattern` or `until` passes; first-seen stamps per side."""
    seen = {"ref": None, "kuluu": None}
    due = {"ref": 0.0, "kuluu": 0.0}
    sides = {"ref": (ref, ref_interval), "kuluu": (kul, kul_interval)}
    while time.monotonic() < until and None in seen.values():
        for side, (client, interval) in sides.items():
            if seen[side] or time.monotonic() < due[side]:
                continue
            due[side] = time.monotonic() + interval
            try:
                lines, marks[side] = client.chat_after(marks[side])
            except pair_drive.DriveError as err:
                seen[side] = {"error": str(err)}
                continue
            hit = first_match(lines, pattern)
            if hit:
                seen[side] = dict(hit, t_mono=time.monotonic())
        time.sleep(0.02)
    return seen


def run(a):
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    ref = pair_drive.Reference(a.ref_port, timeout=10.0)
    kul = pair_drive.Kuluu(agent=a.agent_socket, key_port=a.key_drive, timeout=5.0)
    pair_drive.check_line(a.ref_line)
    pair_drive.guard_line(a.ref_line, a.ref_port)
    kul_fps = a.kuluu_fps or a.fps
    count = burst_count(kul_fps, a.lead, a.window)
    sck_seconds = a.ready_timeout + a.lead + a.window + 5.0
    tapped = False
    report = {"tool": "cast_capture.py", "bead": "kuluu-next-f6s0.27.93", "lead_s": a.lead, "window_s": a.window,
              "ref_line": a.ref_line, "kuluu_action": cast_action(a.spell_id, a.target_id, a.target_index),
              "fps": {"ref_requested": a.fps, "kuluu_requested": kul_fps, "kuluu_burst_count": count}}
    sck = subprocess.Popen([sys.executable, str(CAPTURE), "--out", str(out), "--fps", str(a.fps),
                            "--seconds", str(sck_seconds), "--scale", str(a.scale), a.ref])
    try:
        if not wait_file_ready(out, sck, a.ready_timeout):
            sys.exit("reference capture did not produce a first frame")
        if a.ref_tap:
            tap_lua(a.ref_port, reference_packet_tap.install_code([ACTION_PACKET], payload=True))
            tapped = True
        marks = {}
        if a.watch:
            marks = {"ref": ref.chat_mark(), "kuluu": kul.chat_mark()}
        offset = mono_minus_wall()
        kul_dir = out / KULUU_LABEL
        kul_dir.mkdir(exist_ok=True)
        for old in kul_dir.glob("f*.png"):
            old.unlink()
        (kul_dir / "timestamps.json").unlink(missing_ok=True)
        if a.kuluu_pid:
            raise_kuluu_window(a.kuluu_pid)
        burst_req = start_burst(a.key_drive, kul_dir, kul_fps, count)
        if not wait_file(kul_dir / "f000000.png", a.ready_timeout, alive=lambda: sck.poll() is None):
            sys.exit("Kuluu burst wrote no first frame: old build, occluded window, or a burst already running")
        time.sleep(max(0.0, burst_req + a.lead - time.monotonic()))
        order = [("ref", lambda: ref.call("chat_send", {"line": a.ref_line})),
                 ("kuluu", lambda: kul.agent_send(cast_action(a.spell_id, a.target_id, a.target_index)))]
        if a.order == "kuluu-first":
            order.reverse()
        sends = []
        for side, fn in order:
            stamp = time.monotonic()
            fn()
            sends.append({"side": side, "send_mono": stamp, "done_mono": time.monotonic()})
        until = sends[0]["send_mono"] + a.window
        chat = watch_chat(ref, kul, marks, a.watch, until, a.ref_poll, a.kuluu_poll) if a.watch else {}
        time.sleep(max(0.0, until + 0.3 - time.monotonic()))
        stop(sck)
        tap = read_tap(a.ref_port) if tapped else None
        burst = wait_json(kul_dir / "timestamps.json", a.lead + a.window + 15.0)
    finally:
        stop(sck)
        if tapped:
            try:
                tap_lua(a.ref_port, reference_packet_tap.REMOVE.replace("@TAP@", reference_packet_tap.TAP))
            except (OSError, RuntimeError):
                print("warning: reference packet tap not removed; run reference_packet_tap.py remove", file=sys.stderr)
    check_capture_exit(sck)
    report.update(sends=sends, burst_request_mono=burst_req, mono_minus_wall_s=offset, chat_watch=chat)
    return report, burst, tap


def raise_kuluu_window(pid):
    """Put the Kuluu window on top, for a client without the offscreen burst route."""
    pointer = Path(__file__).resolve().parent / "pointer_window.py"
    r = subprocess.run([sys.executable, str(pointer), "check", "--pid", str(pid)], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        sys.exit(f"could not raise the Kuluu window (pid {pid}): {(r.stdout + r.stderr).strip()[-200:]}")


def wait_file_ready(out, proc, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if burst_capture.first_frame_ready(str(out), [REF_LABEL]):
            return True
        if proc.poll() is not None:
            return False
        time.sleep(0.05)
    return False


def build_report(a, report, burst, tap):
    out = Path(a.out)
    stamps = {s["side"]: s["send_mono"] for s in report["sends"]}
    with open(out / "capture.json") as f:
        ref_frames = json.load(f)["captures"].get(REF_LABEL, {}).get("frames", [])
    kul_frames = burst_frames_on_host(burst, report["mono_minus_wall_s"]) if burst else []
    report["kuluu_burst"] = burst and {
        "complete": burst.get("complete"), "summary": burst.get("summary"),
        "start_delay_s": burst_start_delay(burst, report["mono_minus_wall_s"], report["burst_request_mono"])}
    min_fps = a.min_fps
    sides, ok = {}, True
    for side, label, frames in (("ref", REF_LABEL, ref_frames), ("kuluu", KULUU_LABEL, kul_frames)):
        w = burst_capture.analyze(frames, stamps[side], BEFORE_S, a.window)
        w["freshness"] = burst_capture.freshness(w["frames"], str(out / label))
        w["problems"] = side_verdict(w, w["freshness"], min_fps)
        ok = ok and not w["problems"]
        sides[label] = w
    if burst and kul_frames:
        good, reasons = capture_keydrive.verdict(burst, str(out / KULUU_LABEL), min_fps=min_fps, max_gap_s=3.0 / (a.kuluu_fps or a.fps),
                                                  long_gap_s=capture_keydrive.long_gap_limit(a.kuluu_fps or a.fps))
        report["kuluu_burst"]["verdict"] = {"passed": good, "reasons": reasons}
        if any("blank" in r for r in reasons):
            sides[KULUU_LABEL]["problems"].append("blank burst frames")
            ok = False
    elif not burst:
        sides[KULUU_LABEL]["problems"].append("no burst timestamps.json")
        ok = False
    report["sides"] = sides
    tol = a.tol if a.tol is not None else 0.75 / min(a.fps, a.kuluu_fps or a.fps)
    report["pairs"] = pair_table(ref_frames, kul_frames, stamps["ref"], stamps["kuluu"], -BEFORE_S, a.window, a.step, tol)
    starts = {}
    chat = report.get("chat_watch") or {}
    for side in ("ref", "kuluu"):
        hit = chat.get(side)
        if hit and "t_mono" in hit:
            starts[side] = {"source": "chat", "t_mono": hit["t_mono"], "text": hit.get("text")}
    if tap is not None:
        report["ref_tap_records"] = len(tap.get("records", []))
        rec = first_cast_start(tap.get("records", []), stamps["ref"] - 0.1, a.ref_caster)
        if rec:
            starts["ref"] = {"source": "packet_tap 0x028 magic start", "t_mono": rec["t_mono"], "caster": rec["caster"]}
    report["cast_start"] = starts
    if "ref" in starts and "kuluu" in starts:
        report["pairs_cast_start"] = pair_table(ref_frames, kul_frames, starts["ref"]["t_mono"], starts["kuluu"]["t_mono"],
                                                -BEFORE_S, a.window, a.step, tol)
    report["pair_tolerance_s"] = tol
    report["usable"] = ok
    with open(out / "cast_capture.json", "w") as f:
        json.dump(report, f, indent=1)
    return report


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True, help="scratch directory, e.g. build/<actor>/<spell>")
    ap.add_argument("--ref", required=True, help="reference window target for capture_windows.py, e.g. ref=pid:123")
    ap.add_argument("--ref-port", type=int, required=True, help="reference control port you own")
    ap.add_argument("--ref-line", required=True, help="reference cast line, e.g. '/ma \"Raiton: Ichi\" <t>'")
    ap.add_argument("--agent-socket", required=True, help="Kuluu FFXI_AGENT_LISTEN socket you own")
    ap.add_argument("--key-drive", type=int, required=True, help="Kuluu FFXI_KEY_DRIVE port you own")
    ap.add_argument("--spell-id", type=int, required=True)
    ap.add_argument("--target-id", type=int, required=True, help="Kuluu target entity id")
    ap.add_argument("--target-index", type=int, required=True, help="Kuluu target act_index (not id & 0xfff)")
    ap.add_argument("--lead", type=float, default=1.0, help="seconds of frames before the cast")
    ap.add_argument("--window", type=float, default=4.0, help="seconds after the cast to keep")
    ap.add_argument("--fps", type=float, default=20.0, help="reference capture rate (and Kuluu unless --kuluu-fps)")
    ap.add_argument("--kuluu-fps", type=float, help="Kuluu burst rate")
    ap.add_argument("--min-fps", type=float, default=10.0, help="usable floor after the send on each side")
    ap.add_argument("--scale", type=float, default=0.5, help="reference capture scale")
    ap.add_argument("--step", type=float, default=0.1, help="pair grid step in seconds")
    ap.add_argument("--tol", type=float, help="pair tolerance in seconds (default 0.75 frame)")
    ap.add_argument("--order", choices=("ref-first", "kuluu-first"), default="ref-first")
    ap.add_argument("--watch", default="casting", help="cast-start chat regex; '' turns the watch off")
    ap.add_argument("--ref-poll", type=float, default=0.25, help="reference chat poll interval")
    ap.add_argument("--kuluu-poll", type=float, default=0.1, help="Kuluu chat poll interval")
    ap.add_argument("--ref-tap", action="store_true", help="stamp the reference 0x028 magic-start packet")
    ap.add_argument("--ref-caster", type=int, help="reference caster id to match in the tap (default any)")
    ap.add_argument("--ready-timeout", type=float, default=30.0)
    ap.add_argument("--kuluu-pid", type=int, help="Kuluu pid: raise its window before the burst; only a client built before c9975ab79 needs it")
    ap.add_argument(world_state_guard.OVERRIDE_FLAG, action="store_true", help="send world-state GM lines to a client on shared xi-trial")
    ap.add_argument("--no-focus", action="store_true", help="do not hold the focus lease")
    a = ap.parse_args(argv)
    if a.allow_shared_world_state:
        world_state_guard.allow_shared_world_state()
    client_pacing.require([a.ref_port], a.fps, "cast_capture")
    client_pacing.require([a.key_drive, a.agent_socket], a.kuluu_fps or a.fps, "cast_capture")
    # The run takes window focus only to raise the Kuluu window. A burst alone needs no hands-off cue.
    lease = contextlib.nullcontext() if a.no_focus else hold(
        f"cast_capture {os.environ.get('BEADS_ACTOR', '')}".strip(), cue=a.kuluu_pid is not None,
        needs="to bring a game window to the front")
    with lease:
        report, burst, tap = run(a)
    rep = build_report(a, report, burst, tap)
    for label, w in rep["sides"].items():
        print(f'{label}: {w["frames_after"]} frames after the send, {w["after_fps"]:.1f} fps, '
              f'max gap {w["max_gap_after_s"] * 1000:.0f} ms, changing {w["freshness"]["effective_fps"]:.1f} fps, '
              f'problems: {"; ".join(w["problems"]) or "none"}')
    skew = abs(rep["sends"][1]["send_mono"] - rep["sends"][0]["send_mono"])
    print(f'send skew {skew * 1000:.0f} ms; cast start {json.dumps(rep["cast_start"])}')
    print(f'pairs ok {sum(r["ok"] for r in rep["pairs"])}/{len(rep["pairs"])}; usable={rep["usable"]} -> {Path(a.out) / "cast_capture.json"}')
    return 0 if rep["usable"] else 2


if __name__ == "__main__":
    sys.exit(main())
