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
For an occluded or locked window it renders to an image target for the whole burst (unchecked live);
the per-request route above stays the fallback.
"""
import argparse, json, os, socket, struct, sys, time, zlib

import client_pacing
import key_drive_reply
import reel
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


MAX_BURST = 3600  # the client refuses a capture_burst count above this


def burst_request(out, fps, seconds):
    """The key-drive line for a burst of round(fps * seconds) frames; dir must be absolute."""
    count = max(1, round(fps * seconds))
    if count > MAX_BURST:
        raise ValueError(f"{count} frames is over the client's capture_burst limit of {MAX_BURST}")
    return {"capture_burst": {"dir": os.path.abspath(out), "fps": fps, "count": count}}


def run_burst(host, port, out, fps, seconds, wait=15.0, clock=time.monotonic, sleep=time.sleep):
    """Send the burst request and wait for the client's timestamps.json; returns its parsed document.

    A client that writes frames slower than the requested rate runs the burst longer, so each
    new PNG moves the deadline to `wait` seconds from then.
    """
    os.makedirs(out, exist_ok=True)
    stamps = os.path.join(out, "timestamps.json")
    if os.path.exists(stamps):
        os.remove(stamps)
    with socket.create_connection((host, port), timeout=5) as sock:
        sock.sendall((json.dumps(burst_request(out, fps, seconds)) + "\n").encode())
        # The connection closes now, so other drivers can send keys while the client records.
        reason = key_drive_reply.finish(sock)
        if reason:
            raise RuntimeError(f"key-drive refused the burst: {reason}")
    end = clock() + seconds + wait
    frames = 0
    while clock() < end:
        if os.path.exists(stamps):
            try:
                return json.load(open(stamps))
            except ValueError:
                pass  # still being written
        with os.scandir(out) as entries:
            written = sum(e.name.endswith(".png") for e in entries)
        if written > frames:
            frames, end = written, max(end, clock() + wait)
        sleep(0.1)
    return None


def _png_scanlines(path):
    """(IHDR fields, inflated filtered scanlines) of a PNG, or None when the file is not a readable PNG."""
    try:
        with open(path, "rb") as fh:
            data = fh.read()
        if data[:8] != b"\x89PNG\r\n\x1a\n":
            return None
        pos, idat, header = 8, [], None
        while pos + 8 <= len(data):
            n, kind = struct.unpack(">I4s", data[pos:pos + 8])
            if kind == b"IHDR":
                header = struct.unpack(">IIBBBBB", data[pos + 8:pos + 8 + n])
            elif kind == b"IDAT":
                idat.append(data[pos + 8:pos + 8 + n])
            pos += 12 + n
        return header, zlib.decompress(b"".join(idat))
    except (OSError, zlib.error, struct.error):
        return None


def png_is_blank(path):
    """True when every pixel byte of a PNG is zero (one occluded-window burst output). Needs no numpy.

    An all-zero image has all-zero filtered scanlines whatever the filter type, so one inflate of the
    IDAT data decides it. A file that is not a readable PNG counts as blank.
    """
    decoded = _png_scanlines(path)
    return decoded is None or not any(decoded[1])


def png_is_flat(path):
    """True when every pixel of a PNG has the same value, such as the white frames of a covered window.

    A flat image has one possible encoding of each row per filter type, so rows are compared without
    unfiltering them. False for an unreadable file, and for interlaced or sub-byte pixels, which the
    client does not write.
    """
    decoded = _png_scanlines(path)
    if decoded is None or decoded[0] is None:
        return False
    (width, height, depth, colour, _, _, interlace), raw = decoded
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}.get(colour)
    if channels is None or depth < 8 or interlace or not width or not height:
        return False
    bpp = channels * depth // 8
    stride = 1 + width * bpp
    if len(raw) != stride * height:
        return False
    pixel = raw[1:1 + bpp]  # no filter changes the first pixel of the first row
    zeros = bytes(width * bpp)
    solid, first_only = pixel * width, pixel + zeros[bpp:]
    half = bytes(c - c // 2 for c in pixel)
    first_row = (solid, first_only, solid, pixel + half * (width - 1), first_only)
    next_rows = (solid, first_only, zeros, half + zeros[bpp:], zeros)
    for row in range(height):
        kind = raw[row * stride]
        expected = first_row if row == 0 else next_rows
        if kind > 4 or raw[row * stride + 1:(row + 1) * stride] != expected[kind]:
            return False
    return True


NEAR_BLACK_LEVEL = 10  # mean luminance out of 255; a screen fade to black reads under it, a dim zone does not


def png_level(path):
    """Mean luminance of a PNG, or None when the file or Pillow is not available."""
    try:
        from PIL import Image, ImageStat
        with Image.open(path) as im:
            return ImageStat.Stat(im.convert("L")).mean[0]
    except (ImportError, OSError, SyntaxError):
        return None


def near_black_note(doc, out, level=png_level):
    """Name the near-black frames of a burst, or "" when there are none. Reads every frame.

    The note never fails a burst: a screen that is black in game records the same pixels.
    Times are seconds from the first frame.
    """
    frames = doc.get("frames", [])
    levels = [level(os.path.join(out, f["file"])) for f in frames]
    unread = sum(v is None for v in levels)
    dark = [f for f, v in zip(frames, levels) if v is not None and v < NEAR_BLACK_LEVEL]
    notes = []
    if dark:
        key = "request_s" if frames[0].get("request_s") is not None else "t_mono"
        start = frames[0].get(key)
        when = [f"{f[key] - start:.3f}s" if start is not None and f.get(key) is not None else f["file"]
                for f in (dark[0], dark[-1])]
        notes.append(f"near-black frames {len(dark)} of {len(frames)}, first {when[0]}, last {when[1]}: "
                     "compare a screenshot of the same moment")
    if unread:
        notes.append(f"near-black check could not read {unread} of {len(frames)} frames")
    return "; ".join(notes)


MIN_FPS, MAX_GAP_S = 29.5, reel.MAX_GAP_S  # the largest gap reel.py still files as video
# The client captures on app updates, so some gaps on a clean 30 FPS burst pass 50 ms (about 7%, kuluu-next-0b0bo).
LONG_GAP_S, MAX_LONG_SHARE = 0.050, 0.10


def frames_identical(files, out, read=None):
    """True when the sampled frame files hold the same bytes. A static scene looks the same, so it only warns."""
    def default(path):
        with open(path, "rb") as fh:
            return fh.read()
    read = read or default
    try:
        digests = {hash(read(os.path.join(out, f))) for f in files}
    except OSError:
        return False
    return len(files) >= 3 and len(digests) == 1


def long_gap_limit(fps):
    """1.5 frame periods at the requested rate, never under LONG_GAP_S."""
    return max(LONG_GAP_S, 1.5 / fps)


def long_gaps(doc, limit_s=LONG_GAP_S):
    """(gaps over limit_s, all gaps) between the request stamps of a burst's frames; (0, 0) without stamps."""
    times = [f["request_s"] for f in doc.get("frames", []) if f.get("request_s") is not None]
    gaps = [b - a for a, b in zip(times, times[1:])]
    return sum(g > limit_s for g in gaps), len(gaps)


def verdict(doc, out, min_fps=MIN_FPS, max_gap_s=MAX_GAP_S, check_all=False, is_blank=png_is_blank,
            long_gap_s=LONG_GAP_S, max_long_share=MAX_LONG_SHARE, is_flat=png_is_flat):
    """Judge a burst document: written == requested, fps, largest gap, share of long gaps, and non-blank frames.

    By default frame 0, the middle frame and the last frame are checked for blank content; an occluded
    window blanks the whole burst, so a sample is enough. `check_all` reads every frame. Frames of one flat
    colour fail only when all the checked frames are flat, because a fade can hold a single flat frame. Returns
    (passed, reasons); max gap is only trusted when the sampled frames are not blank.
    """
    s, reasons = doc["summary"], []
    files = [f["file"] for f in doc.get("frames", [])]
    if s["written"] != doc["requested_count"]:
        reasons.append(f'written {s["written"]} of {doc["requested_count"]}')
    if s["achieved_fps"] < min_fps:
        reasons.append(f'fps {s["achieved_fps"]:.1f} < {min_fps}')
    if s["max_gap_s"] > max_gap_s:
        reasons.append(f'max gap {s["max_gap_s"] * 1000:.0f} ms > {max_gap_s * 1000:.0f} ms')
    long, total = long_gaps(doc, long_gap_s)
    if total and long / total > max_long_share:
        reasons.append(f'{long} of {total} gaps > {long_gap_s * 1000:.0f} ms '
                       f'({long / total:.1%} > {max_long_share:.0%})')
    if not files:
        reasons.append("no frames listed")
    else:
        picks = files if check_all else sorted({files[0], files[len(files) // 2], files[-1]})
        blank = [f for f in picks if is_blank(os.path.join(out, f))]
        if blank:
            reasons.append(f"blank frames ({len(blank)} of {len(picks)} checked, first {blank[0]}): window occluded, raise it and rerun")
        elif all(is_flat(os.path.join(out, f)) for f in picks):
            reasons.append(f"flat frames (all {len(picks)} checked are one colour): window occluded, raise it and rerun")
    return not reasons, reasons


def exit_code(ok, reasons, written):
    """0 for PASS, 3 when the frames show no picture, 2 for another failed limit, 1 when nothing was written."""
    if ok:
        return 0
    if not written:
        return 1
    return 3 if any(r.startswith(("blank frames", "flat frames")) for r in reasons) else 2


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", type=int, required=True, help="client FFXI_KEY_DRIVE port on loopback")
    ap.add_argument("--out", required=True)
    ap.add_argument("--fps", type=float, default=30)
    ap.add_argument("--seconds", type=float, default=10)
    ap.add_argument("--burst", action="store_true", help="use the client capture_burst request")
    ap.add_argument("--min-fps", type=float, default=MIN_FPS, help="burst verdict floor (default 29.5)")
    ap.add_argument("--max-gap-ms", type=float, default=MAX_GAP_S * 1000, help="burst verdict ceiling for the largest gap (default 100)")
    ap.add_argument("--long-gap-ms", type=float, help="a longer gap is long (default 1.5 frame periods, at least 50)")
    ap.add_argument("--max-long-share", type=float, default=MAX_LONG_SHARE,
                    help="burst verdict ceiling for the share of long gaps (default 0.10)")
    ap.add_argument("--check-all", action="store_true", help="burst verdict reads every frame for blank content")
    a = ap.parse_args()
    if a.burst:
        try:
            burst_request(a.out, a.fps, a.seconds)
        except ValueError as e:
            sys.exit(f"capture_keydrive: {e}")
        long_s = a.long_gap_ms / 1000 if a.long_gap_ms else long_gap_limit(a.fps)
        client_pacing.require([a.port], min(a.fps, a.min_fps), "capture_keydrive --burst")
        # A burst takes no input, and a covered window records through the client's offscreen route, so it
        # needs no cue. The lease keeps another run from raising a window during the burst.
        with hold(f"capture_keydrive --burst {os.environ.get('BEADS_ACTOR', '')}".strip(), cue=False):
            doc = run_burst("127.0.0.1", a.port, a.out, a.fps, a.seconds)
        if doc is None:
            print("capture_keydrive: no timestamps.json from the client within the wait. Causes: old build, occluded or hidden "
                  "window, no frames, or PNG encoding still running (check the file again in a minute).", file=sys.stderr)
            sys.exit(1)
        s = doc["summary"]
        long, total = long_gaps(doc, long_s)
        print(f'complete={doc["complete"]} written={s["written"]}/{doc["requested_count"]} fps={s["achieved_fps"]:.1f} '
              f'max_gap={s["max_gap_s"]*1000:.0f}ms gaps_over_{long_s * 1000:.0f}ms={long}/{total}')
        ok, reasons = verdict(doc, a.out, a.min_fps, a.max_gap_ms / 1000, a.check_all,
                              long_gap_s=long_s, max_long_share=a.max_long_share)
        names = [f["file"] for f in doc.get("frames", [])]
        if ok and len(names) >= 3 and frames_identical([names[0], names[len(names) // 2], names[-1]], a.out):
            print("WARNING first, middle and last frames are byte-identical: the window is not updating "
                  "(occluded, hidden or frozen) or the scene is static. Compare with another source.", file=sys.stderr)
        note = near_black_note(doc, a.out)
        print("verdict=" + ("PASS" if ok else "FAIL " + "; ".join(reasons)) + (f" [{note}]" if note else ""))
        sys.exit(exit_code(ok, reasons, s["written"]))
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
