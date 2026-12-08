#!/usr/bin/env python3
"""Offline occluded fraction of the sun flare box from a captured frame.

The flare box (W/16 by H/16 around the projected sun) is never drawn to the frame, and neither
client reports how much of it scenery hides. This tool measures the hidden share from pixels.
The box position and size come from the readbacks that sun_glare_box.py already stores
(sun_box.json: reference --sun-box, Kuluu sun_screen box_px). A box pixel counts as hidden when it
is darker than the open sky by more than a luma margin. The sun disc and glow are brighter than
the sky, so they never count as hidden.

Limits: a bright occluder (white cloud bank, snow) reads as sky. Use a pose whose occluder is dark
scenery, and give the open-sky colour from a clear patch with --sky-patch or --sky-rgb. Without one
the tool takes the brighter half of the ring just outside the box, which fails when the ring is
mostly occluded.

Usage:
  python3 scripts/sun_box_occlusion.py frame FRAME.png --sun-box L T R B --target-size W H [--sky-patch X Y W H | --sky-rgb R G B]
  python3 scripts/sun_box_occlusion.py capture DIR [--sky-patch X Y W H]   # NAME_ref.png / NAME_kuluu.png with DIR/sun_box.json

Exit codes: 0 measured, 2 usage or input error, 3 no box readback on the sun for a frame.
"""
import argparse
import json
import statistics
import sys
from pathlib import Path

DEFAULT_MARGIN = 40.0  # luma levels below the sky that mark a pixel hidden
SIDES = ("ref", "kuluu")


class OcclusionError(Exception):
    pass


def luma(rgb):
    return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]


def scale_box(box, target_size, frame_size):
    """Box edges from readback pixels to frame pixels."""
    sx, sy = frame_size[0] / target_size[0], frame_size[1] / target_size[1]
    left, top, right, bottom = box
    return [left * sx, top * sy, right * sx, bottom * sy]


def pixel_rect(box, frame_size):
    """Integer pixel span of the box inside the frame; None when it does not overlap."""
    left, top = max(0, int(round(box[0]))), max(0, int(round(box[1])))
    right, bottom = min(frame_size[0], int(round(box[2]))), min(frame_size[1], int(round(box[3])))
    return (left, top, right, bottom) if right > left and bottom > top else None


def sky_from_ring(get, box, frame_size):
    """Open-sky luma: median of the brighter half of the ring around the box (box width/height wide)."""
    w, h = box[2] - box[0], box[3] - box[1]
    outer = pixel_rect([box[0] - w / 2, box[1] - h / 2, box[2] + w / 2, box[3] + h / 2], frame_size)
    inner = pixel_rect(box, frame_size)
    if not outer:
        raise OcclusionError("box ring is off the frame")
    values = sorted(luma(get(x, y)) for y in range(outer[1], outer[3]) for x in range(outer[0], outer[2])
                    if not (inner and inner[0] <= x < inner[2] and inner[1] <= y < inner[3]))
    if not values:
        raise OcclusionError("no ring pixels around the box")
    return statistics.median(values[len(values) // 2:])


def hidden_fraction(get, box, frame_size, sky_luma, margin=DEFAULT_MARGIN):
    """Share of the full box area hidden. Off-frame box area counts as hidden, like the clipped query."""
    rect = pixel_rect(box, frame_size)
    area = max(1.0, (box[2] - box[0]) * (box[3] - box[1]))
    if not rect:
        return {"hidden": 1.0, "on_frame": 0.0, "pixels": 0}
    total = (rect[2] - rect[0]) * (rect[3] - rect[1])
    dark = sum(1 for y in range(rect[1], rect[3]) for x in range(rect[0], rect[2])
               if luma(get(x, y)) < sky_luma - margin)
    on_frame = min(1.0, total / area)
    return {"hidden": round(1.0 - on_frame * (1.0 - dark / total), 4), "on_frame": round(on_frame, 4),
            "pixels": total}


def measure(get, frame_size, readback_box, target_size, sky_luma=None, margin=DEFAULT_MARGIN):
    box = scale_box(readback_box, target_size, frame_size)
    if sky_luma is None:
        sky_luma = sky_from_ring(get, box, frame_size)
    out = hidden_fraction(get, box, frame_size, sky_luma, margin)
    out.update(sky_luma=round(sky_luma, 1), box_frame_px=[round(v, 1) for v in box], margin=margin)
    return out


def load_frame(path):
    try:
        from PIL import Image
    except ImportError as exc:
        raise OcclusionError("Pillow is required to read frames") from exc
    img = Image.open(path).convert("RGB")
    return img.getpixel, list(img.size)


def sky_luma_arg(args, get):
    if args.sky_rgb:
        return luma(args.sky_rgb)
    if args.sky_patch:
        x, y, w, h = args.sky_patch
        return statistics.median(luma(get(i, j)) for j in range(y, y + h) for i in range(x, x + w))
    return None


def box_sample(data, side):
    """First reading on the sun for a side: (box edges, target size)."""
    for s in (data.get(side) or {}).get("samples") or []:
        box, sun = s.get("box"), s.get("sun") or {}
        if box and box.get("matches_sun") and sun.get("target_size_px"):
            return [box[k] for k in ("left", "top", "right", "bottom")], sun["target_size_px"]
    return None


def run_capture(args):
    d = Path(args.dir)
    p = d / "sun_box.json"
    if not p.exists():
        raise OcclusionError(f"{p} is missing; run sun_glare_box.py read first")
    data = json.loads(p.read_text())
    results, missing = {}, False
    for side in SIDES:
        sample = box_sample(data, side)
        for frame in sorted(d.glob(f"*_{side}.png")):
            if not sample:
                missing = True
                results[frame.name] = None
                continue
            get, size = load_frame(frame)
            results[frame.name] = measure(get, size, sample[0], sample[1], sky_luma_arg(args, get), args.margin)
    return results, missing


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("frame", "capture"):
        p = sub.add_parser(name)
        p.add_argument("frame" if name == "frame" else "dir")
        p.add_argument("--sky-patch", nargs=4, type=int, metavar=("X", "Y", "W", "H"))
        p.add_argument("--sky-rgb", nargs=3, type=float, metavar=("R", "G", "B"))
        p.add_argument("--margin", type=float, default=DEFAULT_MARGIN)
        if name == "frame":
            p.add_argument("--sun-box", nargs=4, type=float, required=True, metavar=("L", "T", "R", "B"))
            p.add_argument("--target-size", nargs=2, type=float, required=True, metavar=("W", "H"))
    args = ap.parse_args(argv)
    try:
        if args.cmd == "frame":
            get, size = load_frame(args.frame)
            results, missing = {args.frame: measure(get, size, args.sun_box, args.target_size,
                                                    sky_luma_arg(args, get), args.margin)}, False
        else:
            results, missing = run_capture(args)
    except (OcclusionError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(json.dumps(results, indent=1))
    return 3 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
