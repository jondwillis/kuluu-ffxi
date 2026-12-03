#!/usr/bin/env python3
"""Paired dense-frame motion comparison for effects (kuluu-next-jabk).

Takes two frame sequences, one per client, aligns them on effect start, and writes:
  sheet.png    one row per aligned step: reference | Kuluu | amplified absolute difference
  trace.png    brightest-blob path of both clients on one canvas (reference red, Kuluu cyan)
  summary.json alignment, per-step difference and brightness, blob paths, path statistics

A sequence is a directory of images, a glob such as 'ref/E_cure_f*.png', or a list of files.
Order is the sorted file name. A directory with timestamps.json (scripts/capture_windows.py)
gives frame times; otherwise use --ref-dt and --kuluu-dt (seconds per frame, default 1 = by index).
Different frame rates then pair by time offset from effect start.

Effect start is the first frame whose crop differs from frame 0 (the scene before the effect)
by more than --start-threshold (mean luma, 0-255) or by a small bright change. Override with --ref-start and --kuluu-start.
Crops are x0,y0,x1,y1 as pixels or 0-1 fractions. Each client may have its own crop, so a
smaller player in Kuluu is matched by a tighter crop. Tiles scale to one size.

Needs numpy and Pillow. The miniconda Python on the Mac mini has both:
  /opt/homebrew/Caskroom/miniconda/base/bin/python3 scripts/motion_pair.py \\
      --ref artifacts/survey-485f/w50/ref/E_cure --kuluu artifacts/survey-485f/w50/kuluu/E_cure \\
      --ref-crop 0.35,0.25,0.65,0.75 --kuluu-crop 0.4,0.3,0.6,0.7 --out DIR
"""
import argparse
import glob
import json
import math
import os
import sys

try:
    import numpy as np
    from PIL import Image, ImageDraw
except ImportError:  # pragma: no cover
    sys.exit("motion_pair.py needs numpy and Pillow. On the Mac mini use "
             "/opt/homebrew/Caskroom/miniconda/base/bin/python3.")

IMG_EXT = (".png", ".jpg", ".jpeg", ".bmp", ".webp")


def list_frames(spec, rng=None):
    if any(c in spec for c in "*?["):
        files = sorted(glob.glob(spec))
    elif os.path.isdir(spec):
        files = sorted(os.path.join(spec, f) for f in os.listdir(spec) if f.lower().endswith(IMG_EXT))
    else:
        files = [spec] if os.path.exists(spec) else []
    if rng:
        a, _, b = rng.partition(":")
        files = files[int(a) if a else 0:int(b) if b else None]
    if not files:
        sys.exit(f"no frames for {spec!r}")
    return files


def frame_times(spec, files, dt):
    """Seconds per frame: from timestamps.json beside the frames when present, else index * dt."""
    d = spec if os.path.isdir(spec) else os.path.dirname(files[0])
    f = os.path.join(d, "timestamps.json")
    if os.path.exists(f):
        with open(f) as fh:
            by = {x["file"]: x["t_mono"] for x in json.load(fh)["frames"]}
        names = [os.path.basename(p) for p in files]
        if all(n in by for n in names):
            t0 = by[names[0]]
            return [by[n] - t0 for n in names]
    return [i * dt for i in range(len(files))]


def parse_crop(text, w, h):
    if not text:
        return 0, 0, w, h
    v = [float(x) for x in text.split(",")]
    if len(v) != 4:
        sys.exit("crop needs x0,y0,x1,y1")
    if all(0 <= x <= 1 for x in v):
        v = [v[0] * w, v[1] * h, v[2] * w, v[3] * h]
    x0, y0, x1, y1 = (int(round(x)) for x in v)
    if x1 <= x0 or y1 <= y0:
        sys.exit("empty crop")
    return x0, y0, x1, y1


def load_tiles(files, crop, size):
    tiles = []
    box = None
    for f in files:
        im = Image.open(f).convert("RGB")
        if box is None:
            box = parse_crop(crop, *im.size)
        tiles.append(im.crop(box).resize(size, Image.BILINEAR))
    return tiles


def luma(im):
    return np.asarray(im.convert("L"), dtype=np.float32)


def find_start(lumas, threshold):
    """Index of the first frame that differs from frame 0 of the sequence.

    A frame counts when its mean luma change exceeds the threshold, or when more than 0.3 percent of
    its pixels change by over 40 levels (a small bright effect barely moves the mean).
    Frame 0 must show the scene before the effect, so start the capture early.
    """
    base = lumas[0]
    for i, l in enumerate(lumas[1:], 1):
        d = np.abs(l - base)
        if float(d.mean()) > threshold or float((d > 40).mean()) > 0.003:
            return i
    return None


def pair_indices(t_ref, t_kul, s_ref, s_kul, steps=None):
    """Pair each reference frame from s_ref with the Kuluu frame nearest in time from effect start."""
    out = []
    for i in range(s_ref, len(t_ref)):
        want = t_kul[s_kul] + (t_ref[i] - t_ref[s_ref])
        j = min(range(s_kul, len(t_kul)), key=lambda k: abs(t_kul[k] - want))
        if abs(t_kul[j] - want) > max(0.5 * _step(t_kul), 1e-9) + 1e-9 and want > t_kul[-1]:
            break
        out.append((i, j))
        if steps and len(out) >= steps:
            break
    return out


def _step(t):
    return (t[-1] - t[0]) / (len(t) - 1) if len(t) > 1 else 1.0


def brightest_blob(l, rel=0.85, min_peak=60.0):
    """Centroid, area, and peak of the connected region around the brightest pixels.

    Region is pixels above rel * peak. Of the 4-connected components the one with most summed luma wins.
    """
    peak = float(l.max())
    if peak < min_peak:
        return None
    mask = l >= rel * peak
    h, w = mask.shape
    seen = np.zeros_like(mask)
    best = None
    for y0, x0 in zip(*np.nonzero(mask)):
        if seen[y0, x0]:
            continue
        stack = [(y0, x0)]
        seen[y0, x0] = True
        pts = []
        while stack:
            y, x = stack.pop()
            pts.append((y, x))
            for ny, nx in ((y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)):
                if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    stack.append((ny, nx))
        ys = np.array([p[0] for p in pts])
        xs = np.array([p[1] for p in pts])
        wts = l[ys, xs]
        mass = float(wts.sum())
        if best is None or mass > best[0]:
            best = (mass, float((xs * wts).sum() / mass), float((ys * wts).sum() / mass), len(pts))
    return {"x": best[1], "y": best[2], "area": best[3], "peak": peak}


def path_stats(path):
    pts = [p for p in path if p]
    steps = [math.hypot(b["x"] - a["x"], b["y"] - a["y"]) for a, b in zip(pts, pts[1:])]
    return {"points": len(pts), "length": sum(steps), "mean_step": (sum(steps) / len(steps)) if steps else 0.0,
            "net": math.hypot(pts[-1]["x"] - pts[0]["x"], pts[-1]["y"] - pts[0]["y"]) if len(pts) > 1 else 0.0}


def label(draw, xy, text):
    draw.rectangle([xy[0], xy[1], xy[0] + 6 * len(text) + 4, xy[1] + 12], fill=(0, 0, 0))
    draw.text((xy[0] + 2, xy[1] + 1), text, fill=(255, 255, 255))


def build_sheet(rt, kt, pairs, times, diffs, gain, cols_per_row=1):
    w, h = rt[0].size
    sheet = Image.new("RGB", (3 * w + 8, len(pairs) * (h + 4)), (200, 0, 0))
    d = ImageDraw.Draw(sheet)
    for row, ((i, j), dt, df) in enumerate(zip(pairs, times, diffs)):
        y = row * (h + 4)
        a, b = rt[i], kt[j]
        dimg = Image.fromarray(np.clip(np.abs(np.asarray(a, dtype=np.int16) - np.asarray(b, dtype=np.int16)) * gain, 0, 255).astype(np.uint8))
        for col, im in enumerate((a, b, dimg)):
            sheet.paste(im, (col * (w + 4), y))
        label(d, (2, y + 2), f"ref {i} +{dt:.2f}s")
        label(d, (w + 6, y + 2), f"kul {j}")
        label(d, (2 * (w + 4) + 2, y + 2), f"diff {df:.1f} x{gain:g}")
    return sheet


def build_trace(rpath, kpath, size, base):
    im = base.copy().point(lambda v: int(v * 0.35))
    d = ImageDraw.Draw(im)
    for path, color in ((rpath, (255, 60, 60)), (kpath, (60, 230, 230))):
        pts = [(p["x"], p["y"]) for p in path if p]
        if len(pts) > 1:
            d.line(pts, fill=color, width=1)
        for n, (x, y) in enumerate(pts):
            d.ellipse([x - 2, y - 2, x + 2, y + 2], outline=color)
            if n == 0:
                label(d, (x + 4, y + 4), "start")
    return im


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref", required=True, help="reference frames: directory, glob, or file")
    ap.add_argument("--kuluu", required=True, help="Kuluu frames: directory, glob, or file")
    ap.add_argument("--out", required=True)
    ap.add_argument("--ref-range", help="frame index slice a:b applied to the sorted list")
    ap.add_argument("--kuluu-range")
    ap.add_argument("--crop", help="crop for both clients")
    ap.add_argument("--ref-crop")
    ap.add_argument("--kuluu-crop")
    ap.add_argument("--size", default="320x240", help="tile size WxH (default 320x240)")
    ap.add_argument("--ref-dt", type=float, default=1.0, help="seconds per reference frame when no timestamps.json")
    ap.add_argument("--kuluu-dt", type=float, default=1.0)
    ap.add_argument("--start-threshold", type=float, default=2.0, help="mean luma change that marks effect start")
    ap.add_argument("--ref-start", type=int, help="effect start index in the sliced reference list")
    ap.add_argument("--kuluu-start", type=int)
    ap.add_argument("--steps", type=int, help="limit aligned steps")
    ap.add_argument("--gain", type=float, default=3.0, help="difference amplification")
    ap.add_argument("--blob-rel", type=float, default=0.85, help="blob region = luma above this fraction of the peak")
    a = ap.parse_args(argv)
    tw, th = (int(x) for x in a.size.lower().split("x"))
    rf, kf = list_frames(a.ref, a.ref_range), list_frames(a.kuluu, a.kuluu_range)
    tr = frame_times(a.ref, list_frames(a.ref), a.ref_dt)
    tk = frame_times(a.kuluu, list_frames(a.kuluu), a.kuluu_dt)
    # The slice may drop leading frames; times stay relative to the slice start.
    tr = _slice_times(tr, a.ref_range, len(rf))
    tk = _slice_times(tk, a.kuluu_range, len(kf))
    rt = load_tiles(rf, a.ref_crop or a.crop, (tw, th))
    kt = load_tiles(kf, a.kuluu_crop or a.crop, (tw, th))
    rl, kl = [luma(t) for t in rt], [luma(t) for t in kt]
    sr = a.ref_start if a.ref_start is not None else find_start(rl, a.start_threshold)
    sk = a.kuluu_start if a.kuluu_start is not None else find_start(kl, a.start_threshold)
    if sr is None or sk is None:
        sys.exit(f"no effect start found (ref={sr}, kuluu={sk}); lower --start-threshold or pass --ref-start/--kuluu-start")
    pairs = pair_indices(tr, tk, sr, sk, a.steps)
    times = [tr[i] - tr[sr] for i, _ in pairs]
    diffs = [float(np.abs(rl[i] - kl[j]).mean()) for i, j in pairs]
    rpath = [brightest_blob(rl[i], a.blob_rel) for i, _ in pairs]
    kpath = [brightest_blob(kl[j], a.blob_rel) for _, j in pairs]
    os.makedirs(a.out, exist_ok=True)
    build_sheet(rt, kt, pairs, times, diffs, a.gain).save(os.path.join(a.out, "sheet.png"))
    build_trace(rpath, kpath, (tw, th), rt[pairs[-1][0]]).save(os.path.join(a.out, "trace.png"))
    gaps = [math.hypot(r["x"] - k["x"], r["y"] - k["y"]) for r, k in zip(rpath, kpath) if r and k]
    summary = {
        "ref": {"source": a.ref, "frames": len(rf), "start": sr, "files": [os.path.basename(f) for f in rf]},
        "kuluu": {"source": a.kuluu, "frames": len(kf), "start": sk, "files": [os.path.basename(f) for f in kf]},
        "tile": [tw, th], "pairs": [{"ref": i, "kuluu": j, "t": t, "mean_abs_diff": d, "ref_blob": r, "kuluu_blob": k}
                                    for (i, j), t, d, r, k in zip(pairs, times, diffs, rpath, kpath)],
        "ref_path": path_stats(rpath), "kuluu_path": path_stats(kpath),
        "blob_gap_px_mean": (sum(gaps) / len(gaps)) if gaps else None,
        "mean_abs_diff_mean": (sum(diffs) / len(diffs)) if diffs else None,
        "note": "tile pixels; blob coordinates are in the cropped, scaled tile of each client",
    }
    with open(os.path.join(a.out, "summary.json"), "w") as fh:
        json.dump(summary, fh, indent=1)
    print(f"aligned {len(pairs)} steps (ref start {sr}, kuluu start {sk}); mean diff {summary['mean_abs_diff_mean']:.1f}; "
          f"ref path {summary['ref_path']['length']:.0f}px, kuluu path {summary['kuluu_path']['length']:.0f}px")
    print(f"wrote {a.out}/sheet.png, trace.png, summary.json")


def _slice_times(t, rng, n):
    if not rng:
        return t
    a = int(rng.partition(":")[0] or 0)
    sl = t[a:a + n]
    return [x - sl[0] for x in sl]


if __name__ == "__main__":
    main()
