#!/usr/bin/env python3
"""Record macOS windows at a target fps with per-frame host timestamps.

Uses ScreenCaptureKit through a small Swift helper, one helper process for all windows.
It does not change focus and works for occluded windows. Writes
<out>/<label>/fNNNNNN.jpg, <out>/<label>/timestamps.json and <out>/capture.json.
No pyobjc or Quartz is needed: the Swift helper also lists windows (compiled once with swiftc,
cached in ~/.cache/kuluu-capture). Targets may be labelled, for example: ref=pid:123 kuluu=pid:456.
Both clients record in one helper process. List windows with --list. A target is a window id, pid:N, or an owner name.
--audio also records the host output mix to <out>/audio/audio.wav, with buffer times on the same
host-uptime clock as the frame stamps; scripts/record_audio.py summarizes it. With --audio and no
target, only audio is recorded.
Exits 4 when a window is off screen, has no frames, or gives blank frames. --allow-blank only warns;
--allow-blank-for LABEL only warns for that target.
Exits 6 when ScreenCaptureKit delivered only suspended sample buffers for a window: no slower path is
tried, so wait for the window server and rerun. The message names the Dock and WindowManager windows.
"""
import argparse, contextlib, fcntl, hashlib, json, os, re, signal, subprocess, sys, time

LOCK_PATH = os.path.expanduser("~/.cache/kuluu-capture/helper.lock")
EXIT_SUSPENDED = 6


@contextlib.contextmanager
def helper_lock(timeout, path=LOCK_PATH, poll=0.2):
    """Hold an exclusive host-wide lock while a ScreenCaptureKit helper runs.

    Two helper processes at once stall each other (kuluu-next-qjb7), so a second caller waits here.
    The kernel drops the lock when the holder exits, so a crashed holder never leaves a stale lock.
    Exits with a message naming the holder when the wait passes `timeout` seconds.
    """
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd = os.open(path, os.O_RDWR | os.O_CREAT, 0o600)
    deadline = time.monotonic() + timeout
    try:
        while True:
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if time.monotonic() >= deadline:
                    holder = os.pread(fd, 64, 0).decode(errors="replace").strip()
                    sys.exit(f"another capture_windows helper holds {path} (pid {holder or 'unknown'}); "
                             f"waited {timeout:.0f}s. Wait for it or use --lock-timeout.")
                time.sleep(poll)
        os.ftruncate(fd, 0)
        os.pwrite(fd, str(os.getpid()).encode(), 0)
        yield
    finally:
        os.close(fd)


def parse_session_state(root_text, wrangler_text=""):
    """Reasons a capture can be blank, from `ioreg -n Root -d1` and `ioreg -n IODisplayWrangler -r` text."""
    reasons = []
    if '"IOConsoleLocked" = Yes' in root_text:
        reasons.append("screen is locked")
    m = re.search(r'"CurrentPowerState"\s*=\s*(\d+)', wrangler_text)
    if m and int(m.group(1)) < 4:
        reasons.append("display is asleep or dimmed")
    return reasons


def session_state():
    """Blank-capture reasons for this host now, or [] when none are found or ioreg is unavailable."""
    try:
        run = lambda *c: subprocess.run(["ioreg", *c], capture_output=True, text=True, timeout=10).stdout
        return parse_session_state(run("-n", "Root", "-d1"), run("-n", "IODisplayWrangler", "-r"))
    except (OSError, subprocess.SubprocessError):
        return []


def suspended_only(frame_count, status_counts):
    """True when SCK sent SCFrameStatus suspended (3) and no complete frame."""
    return not frame_count and bool((status_counts or {}).get("suspended"))


def window_manager_state():
    """One line on Stage Manager and the on-screen Dock and WindowManager windows. Reads only.

    Every window shown as a thumbnail (Mission Control, Stage Manager, Show Desktop) came with the
    suspended status once (kuluu-next-fzl9c); no reproduction has tied either one to it.
    """
    parts = []
    try:
        r = subprocess.run(["defaults", "read", "com.apple.WindowManager", "GloballyEnabled"],
                           capture_output=True, text=True, timeout=10)
        parts.append(f"Stage Manager {'on' if r.stdout.strip() == '1' else 'off'}")
        r = subprocess.run([helper_binary(), "--wm"], capture_output=True, text=True, timeout=30)
        rows = json.loads(r.stdout)
        parts.append("Dock/WindowManager on screen: "
                     + (", ".join(f"{w['owner']} layer {w['layer']} {w['w']}x{w['h']}" for w in rows) or "none"))
    except (OSError, subprocess.SubprocessError, ValueError, KeyError):
        parts.append("window manager state unreadable")
    return "; ".join(parts)


def list_windows():
    """Window list from Quartz when pyobjc exists, else from the ScreenCaptureKit helper (--list)."""
    try:
        import Quartz
    except ImportError:
        return list_windows_sck()
    opts = Quartz.kCGWindowListOptionAll | Quartz.kCGWindowListExcludeDesktopElements
    out = []
    for w in Quartz.CGWindowListCopyWindowInfo(opts, Quartz.kCGNullWindowID) or []:
        if w.get("kCGWindowLayer") != 0:
            continue
        b = w["kCGWindowBounds"]
        out.append({"id": int(w["kCGWindowNumber"]), "pid": int(w["kCGWindowOwnerPID"]),
                    "owner": w.get("kCGWindowOwnerName", ""), "title": w.get("kCGWindowName", "") or "",
                    "onscreen": bool(w.get("kCGWindowIsOnscreen", False)),
                    "w": int(b["Width"]), "h": int(b["Height"])})
    return out


def list_windows_sck():
    r = subprocess.run([helper_binary(), "--list"], capture_output=True, text=True, timeout=30)
    if r.returncode != 0:
        sys.exit("window list failed: " + (r.stdout + r.stderr).strip()
                 + "\nGrant Screen Recording to the terminal app in System Settings > Privacy & Security.")
    return json.loads(r.stdout)


def resolve(spec):
    """Spec: window id, pid:N, or owner name (case-insensitive substring)."""
    wins = [w for w in list_windows() if w["w"] > 100 and w["h"] > 100]
    if spec.isdigit():
        hit = [w for w in wins if w["id"] == int(spec)]
    elif spec.startswith("pid:"):
        hit = [w for w in wins if w["pid"] == int(spec[4:]) and w["onscreen"]]
    else:
        hit = [w for w in wins if spec.lower() in w["owner"].lower() and w["onscreen"]]
    if not hit:
        sys.exit(f"no window matches {spec!r}")
    if len(hit) > 1:
        print(f"warning: {spec!r} matches {len(hit)} windows {[(w['id'], w['pid']) for w in hit]}; "
              "using the largest. Pass the window id or pid:N to target one client.", file=sys.stderr)
    return max(hit, key=lambda w: w["w"] * w["h"])


def blank_report(files, samples=8):
    """Sample JPEGs and count blank ones: near-uniform (luma range under 4) or near-white (mean over 250).

    Returns None when Pillow is missing. A window that SCK captured while it was not rendering
    (locked display, window asleep, wrong window) gives such frames; see docs in the verify skill.
    """
    try:
        from PIL import Image, ImageStat
    except ImportError:
        return None
    if not files:
        return {"sampled": 0, "blank": 0}
    step = max(1, len(files) // samples)
    picked = files[::step]
    blank = 0
    for f in picked:
        im = Image.open(f).convert("L")
        lo, hi = im.getextrema()
        if hi - lo < 4 or ImageStat.Stat(im).mean[0] > 250:
            blank += 1
    return {"sampled": len(picked), "blank": blank}


def unchanged_report(files, min_frames=4):
    """Hash every frame and report whether all of them are byte-identical.

    A window that is hidden, minimised or behind the lock screen delivers one stale image again and again.
    A static scene gives the same result, so a hit is a warning to compare with another source, not proof.
    Returns {"hashed", "unique", "unchanged"}; `unchanged` needs at least `min_frames` readable frames.
    """
    digests = []
    for f in files:
        try:
            with open(f, "rb") as fh:
                digests.append(hashlib.sha1(fh.read()).hexdigest())
        except OSError:
            continue
    unique = len(set(digests))
    return {"hashed": len(digests), "unique": unique, "unchanged": len(digests) >= min_frames and unique == 1}


def capture_problems(label, win, frame_count, blank, unchanged, status_counts=None):
    """Split cause-bearing lines for one capture into (failures, warnings).

    Failures (exit 4 unless --allow-blank): off-screen window, no frames, blank frames; suspended-only
    windows exit 6. Identical frames and suspended spans between frames only warn, since a static scene is legitimate.
    `win` is the resolved window record, `blank` a `blank_report` result or None, `unchanged` an `unchanged_report`.
    """
    out = []
    if not win.get("onscreen", True):
        out.append(f"{label}: window {win['id']} is not on screen (hidden, minimised or on another Space); "
                   "frames are gray, black or stale. Show the window and rerun.")
    suspended = (status_counts or {}).get("suspended", 0)
    if suspended_only(frame_count, status_counts):
        out.append(f"{label}: ScreenCaptureKit delivered only SCFrameStatus suspended (3): {suspended} samples, "
                   "0 complete frames. The window server is not rendering the window for capture")
    elif frame_count == 0:
        out.append(f"{label}: no frames were captured; the window may be hidden or closed, or the helper failed")
    if blank and blank["sampled"] and blank["blank"]:
        out.append(f'{label}: {blank["blank"]}/{blank["sampled"]} sampled frames are blank; '
                   "causes: locked or asleep display, occluded or hidden window, client not rendering, wrong window id. "
                   "Fallback: scripts/capture_keydrive.py (verify skill)")
    soft = []
    if suspended and frame_count:
        soft.append(f"{label}: {suspended} samples had SCFrameStatus suspended (3); the frame stamps have gaps")
    if unchanged and unchanged["unchanged"]:
        soft.append(f'{label}: all {unchanged["hashed"]} frames are byte-identical; the window is not updating '
                    "(hidden, occluded, frozen) or the scene is static. Compare with another source before trusting it.")
    return out, soft


def capture_warnings(label, win, frame_count, blank, unchanged, status_counts=None):
    """All cause-bearing lines for one capture (failures then warnings). Empty when nothing looks wrong."""
    fail, soft = capture_problems(label, win, frame_count, blank, unchanged, status_counts)
    return fail + soft


def helper_binary():
    """Compile the Swift helper into the build cache when missing or stale."""
    src = os.path.join(os.path.dirname(os.path.abspath(__file__)), "capture_windows_sck.swift")
    cache = os.path.expanduser("~/.cache/kuluu-capture")
    os.makedirs(cache, exist_ok=True)
    exe = os.path.join(cache, "capture_windows_sck")
    if not os.path.exists(exe) or os.path.getmtime(exe) < os.path.getmtime(src):
        subprocess.run(["swiftc", "-O", src, "-o", exe], check=True)
    return exe


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("targets", nargs="*", help="window id, pid:N, or owner name; optionally label=spec")
    ap.add_argument("--list", action="store_true", help="list windows and exit")
    ap.add_argument("--out", help="output directory (required unless --list)")
    ap.add_argument("--fps", type=float, default=30)
    ap.add_argument("--seconds", type=float, default=10)
    ap.add_argument("--quality", type=float, default=0.6, help="JPEG quality 0-1")
    ap.add_argument("--scale", type=float, default=1.0)
    ap.add_argument("--allow-blank", action="store_true",
                    help="warn only: do not exit 4 for an off-screen window, no timestamps or frames, or blank frames")
    ap.add_argument("--allow-blank-for", action="append", default=[], metavar="LABEL",
                    help="warn only for this target label; other labels still exit 4 (repeatable)")
    ap.add_argument("--fail-on-blank", action="store_true", help="no-op; exit 4 on these conditions is the default")
    ap.add_argument("--lock-timeout", type=float, default=60, help="seconds to wait for another helper to finish")
    ap.add_argument("--audio", action="store_true",
                    help="also record system audio output to <out>/audio/audio.wav with timestamps")
    a = ap.parse_args()
    if a.list:
        for w in list_windows():
            if w["onscreen"] and w["w"] > 100:
                print(w["id"], w["pid"], w["owner"], repr(w["title"]), f'{w["w"]}x{w["h"]}')
        return
    if not a.out or (not a.targets and not a.audio):
        ap.error("--out and at least one target (or --audio) are required")
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    wins = []
    for i, t in enumerate(a.targets):
        label, _, spec = t.partition("=") if "=" in t else (None, None, t)
        win = resolve(spec)
        wins.append((label or f"w{win['id']}", win))
    os.makedirs(a.out, exist_ok=True)
    for reason in session_state():
        print(f"warning: {reason}; ScreenCaptureKit gives blank frames then. Use scripts/capture_keydrive.py.", file=sys.stderr)
    t_wall0 = time.time()
    exe = helper_binary()
    # SCK delivers about 3% under the requested rate, so ask for 25% more.
    cmd = [exe, str(a.fps * 1.25), str(a.seconds), str(a.scale), str(a.quality)]
    cmd += [f'{win["id"]}={os.path.join(a.out, label)}' for label, win in wins]
    if a.audio:
        os.makedirs(os.path.join(a.out, "audio"), exist_ok=True)
        cmd += [f'audio={os.path.join(a.out, "audio")}']
    with helper_lock(a.lock_timeout):
        proc, t_launch = subprocess.Popen(cmd, stdin=subprocess.DEVNULL), time.monotonic()
        try:
            proc.wait(timeout=a.seconds + 15)
        except (KeyboardInterrupt, subprocess.TimeoutExpired):
            proc.send_signal(signal.SIGINT)
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
    if proc.returncode == 3:
        sys.exit("ScreenCaptureKit was denied (TCC -3801). Grant Screen Recording and System Audio Recording to the "
                 "app that runs this script (Terminal, iTerm, or the agent host) in System Settings > Privacy & "
                 "Security, then restart that app. "
                 "Fallback: key-drive {\"screenshot\":\"frame.png\"} gives about 5 fps.")
    if proc.returncode == 4 and a.audio and not a.targets:
        sys.exit("audio capture delivered no buffers; check the host audio output device and TCC permission")
    result, missing = {}, []
    for label, win in wins:
        f = os.path.join(a.out, label, "timestamps.json")
        if not os.path.exists(f):
            print(f"{label}: no timestamps (helper failed)")
            missing.append(label)
            continue
        t = json.load(open(f))
        fr = sorted(t["frames"], key=lambda x: x["t_mono"])
        span = fr[-1]["t_mono"] - fr[0]["t_mono"] if len(fr) > 1 else 0
        result[label] = {"window_id": win["id"], "pid": win["pid"], "owner": win["owner"], "title": win["title"],
                         "window_size": [win["w"], win["h"]], "frame_size": t["frame_size"], "frame_count": len(fr),
                         "achieved_fps": (len(fr) - 1) / span if span else 0,
                         "max_gap_s": max((y["t_mono"] - x["t_mono"] for x, y in zip(fr, fr[1:])), default=0),
                         "blank_check": blank_report([os.path.join(a.out, label, x["file"]) for x in fr]),
                         "unchanged_check": unchanged_report([os.path.join(a.out, label, x["file"]) for x in fr]),
                         "status_counts": t.get("status_counts", {}), "frames": fr}
    doc = {"host_clock": "t_mono is host uptime seconds (same clock as time.monotonic on macOS); t_wall is receive time", "start_wall": t_wall0,
           "target_fps": a.fps, "requested_fps": a.fps * 1.25, "seconds": a.seconds, "jpeg_quality": a.quality, "scale": a.scale,
           "method": "ScreenCaptureKit, one helper process", "captures": result}
    failures, warnings = [], []
    if a.audio:
        try:
            import record_audio
            doc["audio"] = record_audio.summarize(os.path.join(a.out, "audio"))
            print(f'audio: {doc["audio"]["seconds"]} s, {doc["audio"]["sample_rate"]} Hz x{doc["audio"]["channels"]}, '
                  f'max gap {doc["audio"]["max_gap_s"] * 1000:.0f} ms, peak {doc["audio"]["peak_dbfs"]} dBFS, '
                  f'rms {doc["audio"]["rms_dbfs"]} dBFS, {len(doc["audio"]["events"])} events above '
                  f'{doc["audio"]["threshold_dbfs"]} dBFS')
        except (OSError, ValueError, KeyError) as err:
            doc["audio"] = {"error": str(err)}
            failures.append(f"audio: helper wrote no usable recording ({err})")
    suspended = [l for l, r in result.items() if suspended_only(r["frame_count"], r["status_counts"])]
    if suspended:
        doc["window_manager"] = window_manager_state()
    json.dump(doc, open(os.path.join(a.out, "capture.json"), "w"), indent=1)
    for label in missing:
        (warnings if label in a.allow_blank_for else failures).append(f"{label}: helper wrote no timestamps; no frames exist")
    for l, r in result.items():
        print(f'{l}: window {r["window_id"]} {r["owner"]} frames={r["frame_count"]} '
              f'fps={r["achieved_fps"]:.1f} max_gap={r["max_gap_s"]*1000:.0f}ms')
        win = next(w for lab, w in wins if lab == l)
        fail, soft = capture_problems(l, dict(win, id=r["window_id"]), r["frame_count"], r["blank_check"], r["unchanged_check"], r["status_counts"])
        if l in a.allow_blank_for:
            fail, soft = [], fail + soft
        failures += fail
        warnings += soft
    for line in failures + warnings:
        print("WARNING " + line, file=sys.stderr)
    if suspended:
        print("window manager: " + doc["window_manager"], file=sys.stderr)
    blocked = [l for l in suspended if l not in a.allow_blank_for]
    if blocked and not a.allow_blank:
        print(f"capture suspended (exit {EXIT_SUSPENDED}): {', '.join(blocked)}: ScreenCaptureKit suspended. "
              "Queue: check that windows are not shown as thumbnails (Mission Control, Stage Manager, Show Desktop), "
              "then rerun. Do not score a timing row from a slower capture path.", file=sys.stderr)
        sys.exit(EXIT_SUSPENDED)
    if failures and not a.allow_blank:
        print("capture failed (exit 4): " + "; ".join(failures) + " Pass --allow-blank to accept.", file=sys.stderr)
        sys.exit(4)


if __name__ == "__main__":
    main()
