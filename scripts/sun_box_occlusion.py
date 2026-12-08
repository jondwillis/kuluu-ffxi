#!/usr/bin/env python3
"""Offline occluded fraction of the sun flare box from a captured frame.

The flare box (W/16 by H/16 around the projected sun) is never drawn to the frame, and neither
client reports how much of it scenery hides. This tool measures the hidden share from pixels.
The box position and size come from the readbacks that sun_glare_box.py already stores
(sun_box.json: reference --sun-box, Kuluu sun_screen box_px). A box pixel counts as hidden when it
is nearer to an occluder colour (ridge, sea) than to the sky colour. The colours are the mean of
patches sampled from the same frame, so each side and each time of day gets its own palette. The
sun disc and glow are nearer the sky colour than the ridge colour, so they do not count as hidden.
Without occluder patches the tool falls back to a luma margin below the sky luma, which fails when
the two sides have different sky brightness.

Patches are normalized rectangles X Y W H (fractions of the frame, 0 to 1), so one setting fits the
1280x720 reference frame and the 2560x1440 Kuluu frame. --patch-frame W H reads the numbers as pixels
of a W by H frame instead (for example 1280 720).

Limits: a bright occluder (white cloud bank, snow) reads as sky. Give --sky-patch a clear patch of
sky. Without any sky colour the tool takes the brighter half of the ring just outside the box, which
fails when the ring is mostly occluded.

Usage:
  python3 scripts/sun_box_occlusion.py frame FRAME.png --sun-box L T R B --target-size W H [--sky-patch X Y W H] [--ridge-patch X Y W H] [--sea-patch X Y W H] [--patch-frame W H]
  python3 scripts/sun_box_occlusion.py capture DIR [patches as above] # NAME_ref.png / NAME_kuluu.png with DIR/sun_box.json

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


def mean_rgb(get, patch, frame_size, patch_frame=None):
    """Mean colour of a patch given as X Y W H, normalized or in pixels of patch_frame."""
    fw, fh = patch_frame or (1.0, 1.0)
    sx, sy = frame_size[0] / fw, frame_size[1] / fh
    x0, y0 = max(0, int(patch[0] * sx)), max(0, int(patch[1] * sy))
    x1 = min(frame_size[0], max(x0 + 1, int((patch[0] + patch[2]) * sx)))
    y1 = min(frame_size[1], max(y0 + 1, int((patch[1] + patch[3]) * sy)))
    if x1 <= x0 or y1 <= y0:
        raise OcclusionError(f"patch {list(patch)} is off the frame")
    step = max(1, min(x1 - x0, y1 - y0) // 16)
    px = [get(x, y) for y in range(y0, y1, step) for x in range(x0, x1, step)]
    return [sum(c[k] for c in px) / len(px) for k in range(3)]


def dist2(a, b):
    return sum((x - y) ** 2 for x, y in zip(a, b))


def hidden_fraction_classes(get, box, frame_size, sky, occluders):
    """Like hidden_fraction, but a pixel is hidden when an occluder colour is nearer than the sky colour."""
    rect = pixel_rect(box, frame_size)
    area = max(1.0, (box[2] - box[0]) * (box[3] - box[1]))
    if not rect:
        return {"hidden": 1.0, "on_frame": 0.0, "pixels": 0}
    total = (rect[2] - rect[0]) * (rect[3] - rect[1])
    dark = 0
    for y in range(rect[1], rect[3]):
        for x in range(rect[0], rect[2]):
            c = get(x, y)
            if min(dist2(c, o) for o in occluders) < dist2(c, sky):
                dark += 1
    on_frame = min(1.0, total / area)
    return {"hidden": round(1.0 - on_frame * (1.0 - dark / total), 4), "on_frame": round(on_frame, 4),
            "pixels": total}


def measure_classes(get, frame_size, readback_box, target_size, patches, patch_frame=None):
    """Hidden share with per-frame colour classes. patches maps sky/ridge/sea to X Y W H (sky required)."""
    if not patches.get("sky"):
        raise OcclusionError("colour classes need a sky patch")
    colours = {k: mean_rgb(get, v, frame_size, patch_frame) for k, v in patches.items() if v}
    occluders = [v for k, v in colours.items() if k != "sky"]
    if not occluders:
        raise OcclusionError("colour classes need a ridge or sea patch")
    box = scale_box(readback_box, target_size, frame_size)
    out = hidden_fraction_classes(get, box, frame_size, colours["sky"], occluders)
    out.update(colours={k: [round(c, 1) for c in v] for k, v in colours.items()},
               box_frame_px=[round(v, 1) for v in box])
    return out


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
    px = img.load()
    return (lambda x, y: px[x, y]), list(img.size)


def sky_luma_arg(args, get, size):
    if args.sky_rgb:
        return luma(args.sky_rgb)
    if args.sky_patch:
        return luma(mean_rgb(get, args.sky_patch, size, args.patch_frame))
    return None


def measure_frame(args, get, size, box, target_size):
    patches = {"sky": args.sky_patch, "ridge": args.ridge_patch, "sea": args.sea_patch}
    if args.ridge_patch or args.sea_patch:
        return measure_classes(get, size, box, target_size, patches, args.patch_frame)
    return measure(get, size, box, target_size, sky_luma_arg(args, get, size), args.margin)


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
            results[frame.name] = measure_frame(args, get, size, sample[0], sample[1])
    return results, missing


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("frame", "capture"):
        p = sub.add_parser(name)
        p.add_argument("frame" if name == "frame" else "dir")
        for kind in ("sky", "ridge", "sea"):
            p.add_argument(f"--{kind}-patch", nargs=4, type=float, metavar=("X", "Y", "W", "H"),
                           help="normalized rectangle (0 to 1) unless --patch-frame is given")
        p.add_argument("--patch-frame", nargs=2, type=float, metavar=("W", "H"),
                       help="read patches as pixels of a W by H frame")
        p.add_argument("--sky-rgb", nargs=3, type=float, metavar=("R", "G", "B"))
        p.add_argument("--margin", type=float, default=DEFAULT_MARGIN)
        if name == "frame":
            p.add_argument("--sun-box", nargs=4, type=float, required=True, metavar=("L", "T", "R", "B"))
            p.add_argument("--target-size", nargs=2, type=float, required=True, metavar=("W", "H"))
    args = ap.parse_args(argv)
    try:
        if args.cmd == "frame":
            get, size = load_frame(args.frame)
            results, missing = {args.frame: measure_frame(args, get, size, args.sun_box, args.target_size)}, False
        else:
            results, missing = run_capture(args)
    except (OcclusionError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(json.dumps(results, indent=1))
    return 3 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
