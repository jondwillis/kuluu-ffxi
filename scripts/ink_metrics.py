#!/usr/bin/env python3
"""Measure the ink of text in a frame crop, and compare it with a reference crop.

  ink_metrics.py FRAME --crop x0,y0,x1,y1 [--ref REF_FRAME [--ref-crop x0,y0,x1,y1]]
  ink_metrics.py [FRAME] --list CROPS.json [--ref REF_FRAME]

Crops are in frame pixels; x1 and y1 are exclusive. The tool does not resize a frame.
Use frames of the same scale, such as two 1280x720 frames.

Threshold and background rule, for each crop:
  luma        0.299 R + 0.587 G + 0.114 B
  background  the median luma of the crop
  peak        the 98.5th percentile luma of the crop
  coverage    (luma - background) / (peak - background), limited to 0..1
  ink         coverage above 0.5
A crop with peak - background below 30 holds no ink. The tool reads light text on a
dark background only. Keep the crop near the text: ink must cover more than 1.5% of it.

Metrics:
  width  columns from the first to the last ink column of the crop
  cap    rows from the first ink row to the last row with 25% of the ink of the
         peak row, so descenders do not count; the median of the text rows
  pitch  median distance between the baselines of adjacent text rows in the crop.
         The baseline is the last row of the cap measure. One text row gives none.
         Blank pixel rows must part the text rows.
  stem   mean summed coverage of horizontal runs (coverage above 0.2) of at most
         4 pixels with a peak above 0.5

A ratio is the FRAME value divided by the reference value.

CROPS.json is a list, or {"crops": [...]}. Each entry has "name" and "crop", and can
have "ref_crop", "frame" and "ref". An entry path replaces the command line path.
A ref_crop defaults to the crop. Relative paths start at the current directory.
"""

import argparse
import json
import statistics
import sys

from PIL import Image

PEAK_PERCENTILE = 0.985
INK_COVERAGE = 0.5
RUN_COVERAGE = 0.2
STEM_MAX_PX = 4
BASELINE_FRACTION = 0.25
MIN_CONTRAST = 30.0
METRICS = ("width", "cap", "pitch", "stem")
RULE = (f"background = crop median luma; peak = {PEAK_PERCENTILE * 100:g}th percentile; "
        f"ink = coverage above {INK_COVERAGE:g} between them; "
        f"no ink below {MIN_CONTRAST:g} luma contrast")


class InkError(Exception):
    pass


def luma(pixel):
    return 0.299 * pixel[0] + 0.587 * pixel[1] + 0.114 * pixel[2]


def coverage_map(image, crop):
    x0, y0, x1, y1 = crop
    if not (0 <= x0 < x1 <= image.width and 0 <= y0 < y1 <= image.height):
        raise InkError(f"crop {x0},{y0},{x1},{y1} is empty or outside the {image.width}x{image.height} frame")
    pixels = image.load()
    lum = [[luma(pixels[x, y]) for x in range(x0, x1)] for y in range(y0, y1)]
    flat = sorted(value for row in lum for value in row)
    background = statistics.median(flat)
    peak = flat[min(len(flat) - 1, int(len(flat) * PEAK_PERCENTILE))]
    if peak - background < MIN_CONTRAST:
        raise InkError(f"crop {x0},{y0},{x1},{y1} holds no ink (contrast {peak - background:.0f}); "
                       "move it, or tighten it around the text")
    return [[max(0.0, min(1.0, (value - background) / (peak - background))) for value in row] for row in lum]


def text_rows(counts):
    """[first, end) pixel row spans of the text rows, from the ink count of each pixel row."""
    spans = []
    for y, count in enumerate(counts):
        if not count:
            continue
        if spans and spans[-1][1] == y:
            spans[-1][1] = y + 1
        else:
            spans.append([y, y + 1])
    # A dot or accent parted from its letters by a blank row is not a text row of its own.
    tallest = max(end - first for first, end in spans)
    merged = []
    pending = None
    for first, end in spans:
        if pending is not None:
            if first - pending[1] <= 2:
                first = pending[0]
            else:
                merged.append(pending)
            pending = None
        if 3 * (end - first) < tallest:
            pending = [first, end]
        else:
            merged.append([first, end])
    if pending is not None:
        if merged and pending[0] - merged[-1][1] <= 2:
            merged[-1][1] = pending[1]
        else:
            merged.append(pending)
    return merged


def stem_runs(coverage):
    stems = []
    for row in coverage:
        run = []
        for value in row + [0.0]:
            if value > RUN_COVERAGE:
                run.append(value)
                continue
            if run and len(run) <= STEM_MAX_PX and max(run) > INK_COVERAGE:
                stems.append(sum(run))
            run = []
    return stems


def measure(image, crop):
    coverage = coverage_map(image, crop)
    ink = [[value > INK_COVERAGE for value in row] for row in coverage]
    columns = [x for x in range(len(ink[0])) if any(row[x] for row in ink)]
    counts = [sum(row) for row in ink]
    if not columns:
        raise InkError("crop {},{},{},{} holds no ink".format(*crop))
    caps, baselines = [], []
    for first, end in text_rows(counts):
        peak = max(counts[first:end])
        baseline = max(y for y in range(first, end) if counts[y] >= BASELINE_FRACTION * peak)
        caps.append(baseline - first + 1)
        baselines.append(baseline)
    stems = stem_runs(coverage)
    steps = [lower - upper for upper, lower in zip(baselines, baselines[1:])]
    height = len(ink)
    return {
        "width": columns[-1] - columns[0] + 1,
        "cap": statistics.median(caps),
        "pitch": statistics.median(steps) if steps else None,
        "stem": statistics.mean(stems) if stems else None,
        "rows": len(caps),
        "x": crop[0] + columns[0],
        "y": crop[1] + next(y for y, count in enumerate(counts) if count),
        "touches_edge": bool(columns[0] == 0 or columns[-1] == len(ink[0]) - 1 or counts[0] or counts[height - 1]),
    }


def ratios(measured, reference):
    return {key: measured[key] / reference[key]
            if measured[key] is not None and reference[key] is not None else None
            for key in METRICS}


def parse_crop(text):
    try:
        parts = [int(part) for part in text.split(",")] if isinstance(text, str) else list(text)
    except (TypeError, ValueError):
        parts = []
    if len(parts) != 4 or not all(type(part) is int for part in parts):
        raise InkError(f"a crop is four integers x0,y0,x1,y1, not {text!r}")
    return tuple(parts)


def load_frame(path, cache):
    if path not in cache:
        try:
            with Image.open(path) as image:
                cache[path] = image.convert("RGB")
        except OSError as error:
            raise InkError(f"cannot read frame {path}: {error}") from error
    return cache[path]


def load_list(path):
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, ValueError) as error:
        raise InkError(f"cannot read crop list {path}: {error}") from error
    entries = data.get("crops") if isinstance(data, dict) else data
    if not isinstance(entries, list) or not entries or not all(isinstance(entry, dict) for entry in entries):
        raise InkError(f"{path} holds no list of crops")
    return entries


def run_entry(entry, frame, ref, cache):
    name = entry.get("name", "crop")
    try:
        path = entry.get("frame", frame)
        ref_path = entry.get("ref", ref)
        if path is None or entry.get("crop") is None:
            raise InkError("needs a frame and a crop")
        if ref_path is None and entry.get("ref_crop") is not None:
            raise InkError("has a reference crop but no reference frame")
        crop = parse_crop(entry["crop"])
        image = load_frame(path, cache)
        result = {"name": name, "frame": path, "frame_size": list(image.size), "crop": list(crop),
                  "metrics": measure(image, crop)}
        if ref_path is not None:
            ref_crop = parse_crop(entry.get("ref_crop") or crop)
            ref_image = load_frame(ref_path, cache)
            reference = measure(ref_image, ref_crop)
            result["ref"] = {"frame": ref_path, "frame_size": list(ref_image.size), "crop": list(ref_crop),
                             "metrics": reference}
            result["ratio"] = ratios(result["metrics"], reference)
    except InkError as error:
        raise InkError(f"{name}: {error}") from error
    return result


def rounded(values):
    return {key: round(value, 2) if isinstance(value, float) else value for key, value in values.items()}


def format_value(value):
    if value is None:
        return "n/a"
    return f"{value:.2f}" if isinstance(value, float) else str(value)


def format_text(results):
    lines = [f"rule: {RULE}"]
    for result in results:
        sides = [("frame", result)]
        if "ref" in result:
            sides.append(("ref", result["ref"]))
        lines.append(result["name"])
        for label, side in sides:
            metrics = side["metrics"]
            values = " ".join(f"{key} {format_value(metrics[key])}" for key in METRICS)
            edge = " INK TOUCHES CROP EDGE" if metrics["touches_edge"] else ""
            size = "x".join(map(str, side["frame_size"]))
            crop = ",".join(map(str, side["crop"]))
            lines.append(f"  {label:5} {values} rows {metrics['rows']}{edge}  [{side['frame']} {size} {crop}]")
        if "ratio" in result:
            lines.append("  ratio " + " ".join(
                f"{key} {'n/a' if result['ratio'][key] is None else format(result['ratio'][key], '.2f')}"
                for key in METRICS))
            if result["frame_size"] != result["ref"]["frame_size"]:
                lines.append("  WARNING the frame sizes differ; the ratios compare raw pixels")
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("frame", nargs="?", help="frame to measure, such as a Kuluu frame")
    parser.add_argument("--crop", help="x0,y0,x1,y1 in frame pixels")
    parser.add_argument("--ref", help="reference frame for the ratios")
    parser.add_argument("--ref-crop", help="crop of the reference frame; default: --crop")
    parser.add_argument("--list", help="JSON file with named crops")
    parser.add_argument("--json", action="store_true", help="print JSON")
    args = parser.parse_args(argv)
    if (args.crop is None) == (args.list is None):
        parser.error("give one of --crop and --list")
    if args.list is not None and args.ref_crop is not None:
        parser.error("with --list, put ref_crop in the entries")
    try:
        if args.list is not None:
            entries = load_list(args.list)
        else:
            entries = [{"crop": args.crop, "ref_crop": args.ref_crop}]
        cache = {}
        results = [run_entry(entry, args.frame, args.ref, cache) for entry in entries]
    except InkError as error:
        print(f"ink_metrics: {error}", file=sys.stderr)
        return 1
    if args.json:
        for result in results:
            result["metrics"] = rounded(result["metrics"])
            if "ref" in result:
                result["ref"]["metrics"] = rounded(result["ref"]["metrics"])
                result["ratio"] = rounded(result["ratio"])
        print(json.dumps({"rule": RULE, "crops": results}, indent=1))
    else:
        print(format_text(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
