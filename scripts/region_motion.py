#!/usr/bin/env python3
"""Decide whether a fixed image region moves across ordered frames, and how fast.

Built to compare scrolling scenery (an airship cabin window) between two frame sequences.

  region_motion.py measure 'frames/f*.png' --rect 0.4,0.2,0.2,0.3 [--control-rect x,y,w,h]
                           [--times timestamps.json | --interval 0.2] [--out result.json]
  region_motion.py compare result_a.json result_b.json [--tolerance 0.9]

measure prints JSON on stdout and a summary on stderr. Frames are PNG paths, globs or a directory.
Order is the sorted file name. Times come from, in order: --interval (seconds per frame),
--times or a timestamps.json beside the frames (scripts/capture_windows.py: `frames[].t_mono`),
then file mtime. A rect is x,y,w,h in pixels, or fractions of the frame when every value is
at most 1 (so one region fits frames of different resolution).

Shift (dx, dy) is how far the content moved from the earlier frame to the later one, in pixels
of the region, found by phase correlation. A positive dx means rightward. The moving verdict
compares the median per-pair luma difference with the noise floor, which is the larger of
--min-diff and --noise-factor times the control region's median difference.

Needs numpy and Pillow. The system python3 lacks Pillow; on the Mac mini use
/opt/homebrew/Caskroom/miniconda/base/bin/python3.
"""
import argparse
import glob
import json
import math
import os
import sys

try:
    import numpy as np
    from PIL import Image
except ImportError:
    sys.exit("region_motion.py needs numpy and Pillow (python3 -c 'import numpy, PIL'). "
             "On the Mac mini use /opt/homebrew/Caskroom/miniconda/base/bin/python3.")


def expand_frames(specs):
    paths = []
    for spec in specs:
        if os.path.isdir(spec):
            paths += glob.glob(os.path.join(spec, "*.png"))
        elif any(c in spec for c in "*?["):
            paths += glob.glob(spec)
        else:
            paths.append(spec)
    return sorted(paths)


def parse_rect(text):
    try:
        vals = [float(v) for v in text.split(",")]
    except ValueError:
        vals = []
    if len(vals) != 4 or vals[2] <= 0 or vals[3] <= 0:
        raise ValueError(f"rect must be x,y,w,h with positive size: {text!r}")
    return vals


def rect_pixels(rect, width, height):
    """Resolve a rect to integer (x, y, w, h), clamped inside the frame."""
    x, y, w, h = rect
    if max(rect) <= 1.0:
        x, y, w, h = x * width, y * height, w * width, h * height
    x0, y0 = max(0, round(x)), max(0, round(y))
    x1, y1 = min(width, round(x + w)), min(height, round(y + h))
    if x1 - x0 < 4 or y1 - y0 < 4:
        raise ValueError(f"rect {rect} is too small or outside a {width}x{height} frame")
    return x0, y0, x1 - x0, y1 - y0


def load_luma(path):
    with Image.open(path) as img:
        return np.asarray(img.convert("L"), dtype=np.float64)


def crop(luma, box):
    x, y, w, h = box
    return luma[y:y + h, x:x + w]


def frame_times(paths, interval=None, times_path=None):
    """Return (times in seconds, source name)."""
    if interval:
        return [i * interval for i in range(len(paths))], "interval"
    candidates = [times_path] if times_path else []
    if paths:
        candidates.append(os.path.join(os.path.dirname(paths[0]), "timestamps.json"))
    for cand in candidates:
        try:
            with open(cand) as fh:
                doc = json.load(fh)
        except (OSError, ValueError):
            if cand == times_path:
                raise SystemExit(f"cannot read --times {cand}")
            continue
        frames = doc.get("frames", doc) if isinstance(doc, dict) else doc
        for key in ("t_mono", "client_elapsed_s", "t"):
            ts = [f.get(key) if isinstance(f, dict) else f for f in frames]
            if len(ts) == len(paths) and all(isinstance(t, (int, float)) for t in ts):
                return [float(t) - float(ts[0]) for t in ts], f"{os.path.basename(cand)}:{key}"
    return [os.stat(p).st_mtime - os.stat(paths[0]).st_mtime for p in paths], "mtime"


def phase_shift(a, b):
    """Integer (dx, dy) such that b(x) ~ a(x - d), plus the correlation peak strength 0..1."""
    a, b = a - a.mean(), b - b.mean()
    win = np.outer(np.hanning(a.shape[0]), np.hanning(a.shape[1]))
    fa, fb = np.fft.fft2(a * win), np.fft.fft2(b * win)
    cross = fb * np.conj(fa)
    cross /= np.maximum(np.abs(cross), 1e-9)
    corr = np.fft.ifft2(cross).real
    iy, ix = np.unravel_index(int(np.argmax(corr)), corr.shape)
    h, w = corr.shape
    dy = iy - h if iy > h // 2 else iy
    dx = ix - w if ix > w // 2 else ix
    return int(dx), int(dy), float(corr[iy, ix])


def pair_stats(a, b, min_peak):
    diff = float(np.abs(a - b).mean())
    if float(a.std()) < 1e-6 or float(b.std()) < 1e-6:
        return {"diff": diff, "dx": 0, "dy": 0, "peak": 0.0}
    dx, dy, peak = phase_shift(a, b)
    if peak < min_peak:
        dx = dy = 0
    return {"diff": diff, "dx": dx, "dy": dy, "peak": peak}


def measure(paths, rect, control=None, times=None, min_peak=0.1, min_diff=1.0, noise_factor=2.0):
    if len(paths) < 2:
        raise ValueError("need at least two frames")
    times = times or list(range(len(paths)))
    boxes = None
    prev = prev_ctl = None
    pairs = []
    for i, path in enumerate(paths):
        luma = load_luma(path)
        if boxes is None:
            height, width = luma.shape
            boxes = (rect_pixels(rect, width, height),
                     rect_pixels(control, width, height) if control else None)
        elif luma.shape != (height, width):
            raise ValueError(f"{path} is {luma.shape[1]}x{luma.shape[0]}, expected {width}x{height}")
        region = crop(luma, boxes[0])
        ctl = crop(luma, boxes[1]) if boxes[1] else None
        if prev is not None:
            dt = times[i] - times[i - 1]
            st = pair_stats(prev, region, min_peak)
            st.update(index=i, frame=os.path.basename(path), dt=dt)
            if ctl is not None:
                st["control_diff"] = float(np.abs(prev_ctl - ctl).mean())
            pairs.append(st)
        prev, prev_ctl = region, ctl
    w, h = boxes[0][2], boxes[0][3]
    diffs = [p["diff"] for p in pairs]
    ctl_diffs = [p["control_diff"] for p in pairs if "control_diff" in p]
    noise = max(min_diff, noise_factor * float(np.median(ctl_diffs)) if ctl_diffs else min_diff)
    median_diff = float(np.median(diffs))
    moving = median_diff > noise
    timed = [p for p in pairs if p["dt"] > 0]
    total_dt = sum(p["dt"] for p in timed)
    sx = sum(p["dx"] for p in timed) if moving else 0
    sy = sum(p["dy"] for p in timed) if moving else 0
    vx, vy = (sx / total_dt, sy / total_dt) if total_dt > 0 else (0.0, 0.0)
    fx, fy = vx / w, vy / h
    speed = math.hypot(fx, fy)
    if not moving or speed == 0:
        direction = "none"
    elif abs(vx) * h >= abs(vy) * w:
        direction = "right" if vx > 0 else "left"
    else:
        direction = "down" if vy > 0 else "up"
    return {
        "frames": len(paths), "rect_px": list(boxes[0]),
        "control_rect_px": list(boxes[1]) if boxes[1] else None,
        "pairs": pairs, "median_diff": median_diff, "noise_floor": noise, "moving": moving,
        "rate_px_s": {"dx": vx, "dy": vy},
        "rate_frac_s": {"dx": fx, "dy": fy, "speed": speed}, "direction": direction,
    }


def compare(a, b, tolerance=0.9):
    sa, sb = a["rate_frac_s"]["speed"], b["rate_frac_s"]["speed"]
    agree = a["moving"] == b["moving"]
    ratio = None
    if a["moving"] and b["moving"] and max(sa, sb) > 0:
        ratio = min(sa, sb) / max(sa, sb)
    same_dir = a["direction"] == b["direction"]
    if not a["moving"] and not b["moving"]:
        match = True
    else:
        match = bool(agree and ratio is not None and ratio >= tolerance and same_dir)
    return {"motion_presence_agrees": agree, "moving": [a["moving"], b["moving"]],
            "speed_frac_s": [sa, sb], "rate_ratio": ratio, "direction": [a["direction"], b["direction"]],
            "direction_agrees": same_dir, "tolerance": tolerance, "within_tolerance": match}


def summarize(res):
    lines = [f"frames {res['frames']}  region {res['rect_px']}  "
             f"median diff {res['median_diff']:.2f} vs noise {res['noise_floor']:.2f}  "
             f"moving: {'yes' if res['moving'] else 'no'}"]
    if res["moving"]:
        r = res["rate_px_s"]
        lines.append(f"shift rate {r['dx']:.1f},{r['dy']:.1f} px/s = "
                     f"{res['rate_frac_s']['speed']:.4f} region/s, direction {res['direction']}")
    return "\n".join(lines)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("measure", help="measure motion in one sequence")
    m.add_argument("frames", nargs="+", help="PNG paths, globs or directories")
    m.add_argument("--rect", required=True)
    m.add_argument("--control-rect")
    m.add_argument("--interval", type=float, help="seconds per frame")
    m.add_argument("--times", help="timestamps.json")
    m.add_argument("--min-peak", type=float, default=0.1, help="weakest accepted correlation peak")
    m.add_argument("--min-diff", type=float, default=1.0, help="luma noise floor, 0-255")
    m.add_argument("--noise-factor", type=float, default=2.0)
    m.add_argument("--out", help="also write the JSON here")
    c = sub.add_parser("compare", help="compare two measure results")
    c.add_argument("a")
    c.add_argument("b")
    c.add_argument("--tolerance", type=float, default=0.9)
    args = ap.parse_args(argv)
    try:
        if args.cmd == "measure":
            paths = expand_frames(args.frames)
            times, source = frame_times(paths, args.interval, args.times)
            res = measure(paths, parse_rect(args.rect),
                          parse_rect(args.control_rect) if args.control_rect else None,
                          times, args.min_peak, args.min_diff, args.noise_factor)
            res["time_source"] = source
            text = json.dumps(res, indent=1)
            if args.out:
                with open(args.out, "w") as fh:
                    fh.write(text)
            print(text)
            print(summarize(res) + f"  (times: {source})", file=sys.stderr)
        else:
            with open(args.a) as fa, open(args.b) as fb:
                res = compare(json.load(fa), json.load(fb), args.tolerance)
            print(json.dumps(res, indent=1))
            ratio = res["rate_ratio"]
            print(f"motion presence {'agrees' if res['motion_presence_agrees'] else 'DIFFERS'}; "
                  f"rate ratio {'n/a' if ratio is None else f'{ratio:.3f}'}; "
                  f"{'within' if res['within_tolerance'] else 'outside'} {args.tolerance} tolerance",
                  file=sys.stderr)
    except (ValueError, OSError) as err:
        sys.exit(f"region_motion.py: {err}")


if __name__ == "__main__":
    main()
