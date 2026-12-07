#!/usr/bin/env python3
"""Record Kuluu frames through its own key-drive screenshot at a fixed rate, with t_mono stamps.

Fallback for when ScreenCaptureKit returns white frames for a Kuluu window (kuluu-next-qjb7).
Bevy reads the render target back on the GPU side, so the result does not depend on window
occlusion, focus, or display compositing. Needs the client launched with FFXI_KEY_DRIVE=<port>.
Writes <out>/fNNNNNN.png and <out>/timestamps.json in the shape capture_windows.py writes.
`t_mono` is the request time on the host uptime clock (time.monotonic on macOS), the same
clock capture_windows.py and the reference capture use. `t_file_mono` is when the file was first seen,
so the frame was rendered between the two stamps. Expect a lag of one to a few frames.
Use `--query-first` to check the key-drive port before the timed run.

`--burst` sends one {"capture_burst":{"dir","fps","count"}} request instead. The client reads
the window back every frame, encodes PNGs off the render thread, and writes timestamps.json
itself, with request, readback, and written stamps per frame on its own clock (no host polling).
It needs a visible window; the per-request route above stays the fallback for an occluded one.
"""
import argparse, json, os, socket, sys, time

from focus_cue import hold


def tick_times(t0, fps, seconds):
    """Request deadlines on a fixed grid from t0, so a slow frame does not shift later ones."""
    return [t0 + i / fps for i in range(int(seconds * fps))]


def summarize(frames):
    """Achieved fps and largest gap over frames with t_mono; frames without a file are counted as missing."""
    got = sorted((f for f in frames if f.get("t_file_mono") is not None), key=lambda f: f["t_mono"])
    span = got[-1]["t_mono"] - got[0]["t_mono"] if len(got) > 1 else 0
    gaps = [b["t_mono"] - a["t_mono"] for a, b in zip(got, got[1:])]
    lat = [f["t_file_mono"] - f["t_mono"] for f in got]
    return {"requested": len(frames), "written": len(got), "missing": len(frames) - len(got),
            "achieved_fps": (len(got) - 1) / span if span else 0,
            "max_gap_s": max(gaps, default=0),
            "latency_s": {"min": min(lat, default=0), "max": max(lat, default=0)}}


def run(host, port, out, fps, seconds, settle=3.0, clock=time.monotonic, sleep=time.sleep):
    os.makedirs(out, exist_ok=True)
    sock = socket.create_connection((host, port), timeout=5)
    frames = []
    t0 = clock() + 0.1
    for i, due in enumerate(tick_times(t0, fps, seconds)):
        wait = due - clock()
        if wait > 0:
            sleep(wait)
        name = f"f{i:06d}.png"
        t_req = clock()
        sock.sendall((json.dumps({"screenshot": os.path.abspath(os.path.join(out, name))}) + "\n").encode())
        frames.append({"file": name, "t_mono": t_req, "t_wall": time.time(), "t_file_mono": None, "scheduled": due})
        for f in frames:  # stamp files that appeared since the last tick
            if f["t_file_mono"] is None and os.path.exists(os.path.join(out, f["file"])):
                f["t_file_mono"] = clock()
    end = clock() + settle
    while clock() < end and any(f["t_file_mono"] is None for f in frames):
        for f in frames:
            if f["t_file_mono"] is None and os.path.exists(os.path.join(out, f["file"])):
                f["t_file_mono"] = clock()
        sleep(0.02)
    sock.close()
    return frames


def burst_request(out, fps, seconds):
    """The key-drive line for a burst of round(fps * seconds) frames; dir must be absolute."""
    return {"capture_burst": {"dir": os.path.abspath(out), "fps": fps, "count": max(1, round(fps * seconds))}}


def run_burst(host, port, out, fps, seconds, wait=15.0, clock=time.monotonic, sleep=time.sleep):
    """Send the burst request and wait for the client's timestamps.json; returns its parsed document."""
    os.makedirs(out, exist_ok=True)
    stamps = os.path.join(out, "timestamps.json")
    if os.path.exists(stamps):
        os.remove(stamps)
    with socket.create_connection((host, port), timeout=5) as sock:
        sock.sendall((json.dumps(burst_request(out, fps, seconds)) + "\n").encode())
        end = clock() + seconds + wait
        while clock() < end:
            if os.path.exists(stamps):
                try:
                    return json.load(open(stamps))
                except ValueError:
                    pass  # still being written
            sleep(0.1)
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", type=int, required=True, help="client FFXI_KEY_DRIVE port on loopback")
    ap.add_argument("--out", required=True)
    ap.add_argument("--fps", type=float, default=30)
    ap.add_argument("--seconds", type=float, default=10)
    ap.add_argument("--burst", action="store_true", help="use the client capture_burst request")
    a = ap.parse_args()
    if a.burst:
        # An occluded or unfocused window drops burst frames, so the host must stay hands-off.
        with hold(f"capture_keydrive --burst {os.environ.get('BEADS_ACTOR', '')}".strip()):
            doc = run_burst("127.0.0.1", a.port, a.out, a.fps, a.seconds)
        if doc is None:
            print("capture_keydrive: no timestamps.json from the client (old build, occluded window, or no frames)", file=sys.stderr)
            sys.exit(1)
        s = doc["summary"]
        print(f'complete={doc["complete"]} written={s["written"]}/{doc["requested_count"]} fps={s["achieved_fps"]:.1f} '
              f'max_gap={s["max_gap_s"]*1000:.0f}ms')
        sys.exit(0 if s["written"] else 1)
    frames = run("127.0.0.1", a.port, a.out, a.fps, a.seconds)
    doc = {"method": "key-drive screenshot", "target_fps": a.fps, "seconds": a.seconds,
           "host_clock": "t_mono is request time on host uptime seconds; t_file_mono is file first seen",
           "summary": summarize(frames), "frames": frames}
    json.dump(doc, open(os.path.join(a.out, "timestamps.json"), "w"), indent=1)
    s = doc["summary"]
    print(f'requested={s["requested"]} written={s["written"]} fps={s["achieved_fps"]:.1f} '
          f'max_gap={s["max_gap_s"]*1000:.0f}ms latency={s["latency_s"]["min"]*1000:.0f}-{s["latency_s"]["max"]*1000:.0f}ms')
    sys.exit(0 if s["written"] else 1)


if __name__ == "__main__":
    main()
