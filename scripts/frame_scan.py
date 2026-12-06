#!/usr/bin/env python3
"""Per-frame checks and dense contact sheets for captured frame directories.

Subcommands (frames are f*.png or f*.jpg, sorted by name; `timestamps.json` is used when present):

  scan   DIR [DIR...]   flag white-silhouette frames, duplicate frames and blank frames
  sheet  DIR            dense contact sheet of every Nth frame, cropped and labelled with frame index

White silhouette: a flat near-white region with a solid core. A pixel is white when its
minimum channel is at least --white (default 225). The mask is cut into --block pixel blocks;
a block is solid when at least --solid of its pixels are white. A frame is flagged when the
largest 4-connected group of solid blocks has at least --min-blocks blocks. Glyphs, damage
numbers and thin outlines never fill a block, so they do not flag. Pixels that are also white
in the per-directory median frame are ignored, so a bright sky, snow or UI panel does not flag.
Use a --crop (x0,y0,x1,y1 as pixels or 0-1 fractions) around the avatar or the target.

Freshness: a frame whose bytes hash like the previous frame is a duplicate. `effective_fps` is
distinct frames per second of timestamps (`t_mono`, else `client_elapsed_s`, else the index
at --nominal-fps). `stale` is true when more than --stale-frac of frames repeat.
A blank frame has a mean luma under 1 or a standard deviation under 1 (all-zero burst PNGs from
an occluded window, flat fills).

Needs numpy and Pillow. On the Mac mini:
  /opt/homebrew/Caskroom/miniconda/base/bin/python3 scripts/frame_scan.py scan DIR --crop 0.2,0.15,0.75,0.8
"""
import argparse
import glob
import hashlib
import json
import os
import pathlib
import sys

try:
    import numpy as np
    from PIL import Image, ImageDraw
except ImportError:  # pragma: no cover
    np = None

EXT = (".png", ".jpg", ".jpeg")


def frame_files(d):
    return sorted(f for f in glob.glob(os.path.join(d, "f*")) if f.lower().endswith(EXT) and "_c." not in f)


def parse_crop(spec, size):
    """x0,y0,x1,y1 as pixels, or 0-1 fractions of `size` (w, h). None gives the whole frame."""
    if not spec:
        return (0, 0, size[0], size[1])
    v = [float(x) for x in spec.split(",")]
    if len(v) != 4:
        raise ValueError("crop needs x0,y0,x1,y1")
    if all(0 <= x <= 1 for x in v):
        v = [v[0] * size[0], v[1] * size[1], v[2] * size[0], v[3] * size[1]]
    return tuple(int(round(x)) for x in v)


def white_mask(rgb, white=225):
    return rgb.min(axis=2) >= white


def solid_blocks(mask, block=8, solid=0.6):
    h, w = mask.shape
    hb, wb = h // block, w // block
    if hb == 0 or wb == 0:
        return np.zeros((0, 0), dtype=bool)
    m = mask[:hb * block, :wb * block].reshape(hb, block, wb, block).mean(axis=(1, 3))
    return m >= solid


def largest_group(grid):
    """Size of the largest 4-connected True group."""
    seen = np.zeros_like(grid, dtype=bool)
    best = 0
    hh, ww = grid.shape
    for y in range(hh):
        for x in range(ww):
            if grid[y, x] and not seen[y, x]:
                stack, n = [(y, x)], 0
                seen[y, x] = True
                while stack:
                    cy, cx = stack.pop()
                    n += 1
                    for ny, nx in ((cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)):
                        if 0 <= ny < hh and 0 <= nx < ww and grid[ny, nx] and not seen[ny, nx]:
                            seen[ny, nx] = True
                            stack.append((ny, nx))
                best = max(best, n)
    return best


def load_rgb(path, crop=None):
    im = Image.open(path).convert("RGB")
    box = parse_crop(crop, im.size)
    return np.asarray(im.crop(box), dtype=np.uint8)


def silhouette_score(rgb, background=None, white=225, block=8, solid=0.6):
    """Largest solid white group in blocks, ignoring pixels white in `background` (a bool mask)."""
    mask = white_mask(rgb, white)
    if background is not None and background.shape == mask.shape:
        mask = mask & ~background
    return largest_group(solid_blocks(mask, block, solid))


def is_blank(rgb):
    return float(rgb.mean()) < 1.0 or float(rgb.std()) < 1.0


def frame_times(directory, count, nominal_fps):
    """Frame times in seconds from timestamps.json, else the index at nominal_fps."""
    path = os.path.join(directory, "timestamps.json")
    try:
        with open(path) as fh:
            doc = json.load(fh)
        frames = doc.get("frames", doc) if isinstance(doc, dict) else doc
        for key in ("t_mono", "client_elapsed_s", "t"):
            ts = [f.get(key) for f in frames if isinstance(f, dict)]
            if len(ts) == count and all(isinstance(t, (int, float)) for t in ts):
                return ts, key
    except (OSError, ValueError, AttributeError):
        pass
    return [i / nominal_fps for i in range(count)], "index"


def runs(flags, times):
    out, start = [], None
    for i, f in enumerate(list(flags) + [False]):
        if f and start is None:
            start = i
        elif not f and start is not None:
            end = i - 1
            out.append({"first": start, "last": end, "frames": end - start + 1,
                        "duration_s": round(times[end] - times[start], 4)})
            start = None
    return out


def scan_dir(directory, crop=None, white=225, block=8, solid=0.6, min_blocks=12,
             nominal_fps=30.0, stale_frac=0.25, use_background=True):
    files = frame_files(directory)
    if not files:
        return {"dir": directory, "frames": 0, "error": "no frames"}
    arrays = [load_rgb(f, crop) for f in files]
    bg = None
    if use_background and len(arrays) >= 5 and len({a.shape for a in arrays}) == 1:
        bg = white_mask(np.median(np.stack(arrays), axis=0).astype(np.uint8), white)
    digests = [hashlib.sha1(pathlib.Path(f).read_bytes()).hexdigest() for f in files]
    dup = [False] + [a == b for a, b in zip(digests[1:], digests)]
    times, tsrc = frame_times(directory, len(files), nominal_fps)
    scores = [silhouette_score(a, bg, white, block, solid) for a in arrays]
    flagged = [s >= min_blocks for s in scores]
    blank = [is_blank(a) for a in arrays]
    span = times[-1] - times[0] if len(times) > 1 else 0
    distinct = len(files) - sum(dup)
    return {
        "dir": directory, "frames": len(files), "time_source": tsrc, "crop": crop,
        "white_frames": [i for i, f in enumerate(flagged) if f],
        "white_runs": runs(flagged, times),
        "max_white_blocks": max(scores),
        "scores": scores,
        "duplicate_frames": sum(dup),
        "blank_frames": sum(blank),
        "effective_fps": round((distinct - 1) / span, 2) if span > 0 else 0,
        "stale": sum(dup) > stale_frac * len(files),
    }


def sheet(directory, out, every=2, crop=None, cols=10, tile=(150, 94), limit=60, start=0):
    files = frame_files(directory)[start::every][:limit]
    if not files:
        raise SystemExit(f"no frames in {directory}")
    rows = (len(files) + cols - 1) // cols
    img = Image.new("RGB", (cols * (tile[0] + 2), rows * (tile[1] + 2)))
    for k, f in enumerate(files):
        im = Image.open(f).convert("RGB")
        im = im.crop(parse_crop(crop, im.size)).resize(tile)
        ImageDraw.Draw(im).text((2, 2), os.path.splitext(os.path.basename(f))[0].lstrip("f").lstrip("0") or "0",
                                fill=(255, 255, 0))
        img.paste(im, ((k % cols) * (tile[0] + 2), (k // cols) * (tile[1] + 2)))
    img.save(out)
    return {"sheet": out, "tiles": len(files), "first": os.path.basename(files[0])}


def subject_height(rgb, bg_rgb, threshold=40):
    """Vertical extent of pixels that differ from the background still, as a fraction of height."""
    diff = np.abs(rgb.astype(int) - bg_rgb.astype(int)).max(axis=2) > threshold
    rows = np.where(diff.sum(axis=1) >= max(2, rgb.shape[1] // 200))[0]
    return 0.0 if len(rows) == 0 else (rows[-1] - rows[0] + 1) / rgb.shape[0]


def main(argv=None):
    if np is None:
        sys.exit("frame_scan.py needs numpy and Pillow. On the Mac mini use "
                 "/opt/homebrew/Caskroom/miniconda/base/bin/python3.")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("scan")
    s.add_argument("dirs", nargs="+")
    s.add_argument("--crop")
    s.add_argument("--white", type=int, default=225)
    s.add_argument("--block", type=int, default=8)
    s.add_argument("--solid", type=float, default=0.6)
    s.add_argument("--min-blocks", type=int, default=12)
    s.add_argument("--nominal-fps", type=float, default=30.0)
    s.add_argument("--no-background", action="store_true", help="do not subtract the median frame")
    s.add_argument("--json", action="store_true")
    h = sub.add_parser("sheet")
    h.add_argument("dir")
    h.add_argument("--out", required=True)
    h.add_argument("--every", type=int, default=2)
    h.add_argument("--crop")
    h.add_argument("--cols", type=int, default=10)
    h.add_argument("--limit", type=int, default=60)
    h.add_argument("--start", type=int, default=0)
    a = ap.parse_args(argv)
    if a.cmd == "sheet":
        print(json.dumps(sheet(a.dir, a.out, a.every, a.crop, a.cols, limit=a.limit, start=a.start)))
        return 0
    results = [scan_dir(d, a.crop, a.white, a.block, a.solid, a.min_blocks, a.nominal_fps,
                        use_background=not a.no_background) for d in a.dirs]
    for r in results:
        if a.json:
            print(json.dumps(r))
        elif "error" in r:
            print(f"{r['dir']}: {r['error']}")
        else:
            print(f"{r['dir']}: frames={r['frames']} white={len(r['white_frames'])} runs={r['white_runs']} "
                  f"dup={r['duplicate_frames']} blank={r['blank_frames']} eff_fps={r['effective_fps']} "
                  f"stale={r['stale']} max_blocks={r['max_white_blocks']}")
    return 1 if any(r.get("stale") or r.get("blank_frames") for r in results) else 0


if __name__ == "__main__":
    sys.exit(main())
