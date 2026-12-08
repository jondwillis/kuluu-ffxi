#!/usr/bin/env python3
"""Read and report the sun glare box extent per window size for the reference and Kuluu.

The box is the sun visibility box of the lens-flare pass. Its depth-tested fraction scales the
flare and the full-screen glare. It is never drawn to the frame, so no pixel measure finds it.
Each client reports it from state instead:
  reference  reference_readback.py --sun-box: the occlusion query's vertex buffer (unchecked live)
  Kuluu      key-drive query sun_screen, field box_px: the pass's sizing rule

A frame set is one capture directory per window size, for example the output of
`pair_drive.py capture --out DIR`. `read` adds DIR/sun_box.json to it. `report` prints the box
width x height per side for each frame set and the ratio of each set to the first one.

Usage:
  python3 scripts/sun_glare_box.py read --out DIR [--ref-port P] [--key-drive K] [--samples 5] [--interval 0.5]
  python3 scripts/sun_glare_box.py report DIR_1280x720 DIR_1024x768 [--tolerance 0.05] [--json]

Exit codes: 0 every side of every set has a stable extent, 2 usage or read error,
3 a readback is missing, has no sample on the sun, or is not stable within the tolerance.
"""
import argparse
import json
import statistics
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

READING = "sun_box.json"
GAME_BUILD = "30261102_0"
SIDES = ("ref", "kuluu")
# Repeat readings must agree within this fraction of their median (bead acceptance: 5 percent).
DEFAULT_TOLERANCE = 0.05


class BoxError(Exception):
    pass


def kuluu_box_of(reply, centre_tol_px=4.0):
    """One Kuluu reading {"sun", "box"} from a key-drive sun_screen reply, in the reference schema."""
    if not isinstance(reply, dict) or reply.get("status", "ok") != "ok":
        raise BoxError(f"Kuluu sun_screen status {reply.get('status') if isinstance(reply, dict) else reply!r}")
    size = reply.get("target_size_px")
    px = reply.get("screen_px")
    sun = {"x": px[0] if px else None, "y": px[1] if px else None, "in_front": bool(reply.get("in_front")),
           "on_screen": bool(reply.get("on_screen")), "target_size_px": size}
    rect = reply.get("box_px")
    if not rect:
        if px and "box_px" not in reply:
            raise BoxError("Kuluu sun_screen reply has no box_px; the client predates the box field")
        return {"sun": sun, "box": None}
    left, top, right, bottom = (float(v) for v in rect)
    centre = [(left + right) / 2, (top + bottom) / 2]
    error = [round(centre[0] - px[0], 2), round(centre[1] - px[1], 2)] if px else None
    box = {"left": left, "top": top, "right": right, "bottom": bottom,
           "width": right - left, "height": bottom - top, "centre": centre,
           "consistent": right > left and bottom > top, "clamped": False, "centre_error_px": error}
    box["matches_sun"] = bool(error and box["consistent"]
                              and abs(error[0]) <= centre_tol_px and abs(error[1]) <= centre_tol_px)
    return {"sun": sun, "box": box}


def extent(readings, tolerance=DEFAULT_TOLERANCE):
    """The box extent from repeat readings: medians of the boxes that match the sun.

    `spread` is the larger of (max - min) / median over width and height. `stable` needs at
    least two matching readings and a spread within `tolerance`.
    """
    boxes = [r["box"] for r in readings if r.get("box") and r["box"].get("matches_sun")]
    out = {"readings": len(readings), "on_sun": len(boxes)}
    if not boxes:
        return dict(out, width=None, height=None, spread=None, stable=False)
    widths, heights = [b["width"] for b in boxes], [b["height"] for b in boxes]
    width, height = statistics.median(widths), statistics.median(heights)
    spread = max((max(widths) - min(widths)) / width, (max(heights) - min(heights)) / height)
    return dict(out, width=width, height=height, width_range=[min(widths), max(widths)],
                height_range=[min(heights), max(heights)], spread=round(spread, 4),
                stable=len(boxes) >= 2 and spread <= tolerance)


def png_size(path):
    """(width, height) from a PNG header."""
    with open(path, "rb") as f:
        head = f.read(24)
    if len(head) < 24 or head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
        raise BoxError(f"{path} is not a PNG")
    return struct.unpack(">II", head[16:24])


def frame_sizes(directory):
    """{side: [width, height]} of the frames NAME_ref.png and NAME_kuluu.png; None when sizes disagree."""
    out = {}
    for side in SIDES:
        paths = sorted(Path(directory).glob(f"*_{side}.png"))
        sizes = {png_size(p) for p in paths}
        out[side] = {"frames": len(paths), "size": list(next(iter(sizes))) if len(sizes) == 1 else None}
    return out


def window_of(readings):
    sizes = {tuple(r["sun"]["target_size_px"]) for r in readings if r.get("sun", {}).get("target_size_px")}
    return [int(v) for v in next(iter(sizes))] if len(sizes) == 1 else None


def frame_set(directory, tolerance=DEFAULT_TOLERANCE):
    """One frame set: frame sizes, and per side the readback window size and the box extent."""
    directory = Path(directory)
    if not directory.is_dir():
        raise BoxError(f"{directory} is not a directory")
    frames = frame_sizes(directory)
    data = json.loads((directory / READING).read_text()) if (directory / READING).exists() else {}
    sides = {}
    for side in SIDES:
        readings = (data.get(side) or {}).get("samples") or []
        entry = {"frames": frames[side]["frames"], "frame_size": frames[side]["size"]}
        if readings:
            entry["window"] = window_of(readings)
            entry.update(extent(readings, tolerance))
        else:
            entry.update(window=None, width=None, height=None, stable=False, missing=True)
        sides[side] = entry
    return {"dir": str(directory), "label": data.get("label") or directory.name, "sides": sides}


def ratios(sets):
    """Each set's box size over the first set's, per side, beside the W/16 by H/16 rule's ratio.

    The rule's ratio uses the readback window size, or the frame size when there is no readback.
    """
    base = sets[0]
    out = []
    for s in sets[1:]:
        row = {"label": s["label"], "over": base["label"], "sides": {}}
        for side in SIDES:
            a, b = base["sides"][side], s["sides"][side]
            got = None
            if a.get("width") and b.get("width"):
                got = [round(b["width"] / a["width"], 4), round(b["height"] / a["height"], 4)]
            wa, wb = a.get("window") or a.get("frame_size"), b.get("window") or b.get("frame_size")
            rule = [round(wb[0] / wa[0], 4), round(wb[1] / wa[1], 4)] if wa and wb else None
            row["sides"][side] = {"ratio": got, "both_axes_rule": rule}
        out.append(row)
    return out


def report(dirs, tolerance=DEFAULT_TOLERANCE):
    sets = [frame_set(d, tolerance) for d in dirs]
    ok = all(s["sides"][side]["stable"] for s in sets for side in SIDES)
    return {"sets": sets, "ratios": ratios(sets) if len(sets) > 1 else [], "tolerance": tolerance, "ok": ok}


def _size(v):
    return f"{v[0]}x{v[1]}" if v else "?"


def format_report(rep):
    lines = []
    for s in rep["sets"]:
        lines.append(f"frame set {s['label']} ({s['dir']})")
        for side in SIDES:
            e = s["sides"][side]
            head = f"  {side:<6} frames {e['frames']} at {_size(e['frame_size'])}, window {_size(e.get('window'))}:"
            if e.get("missing"):
                lines.append(f"{head} no box readback ({READING} absent or empty)")
            elif e["width"] is None:
                lines.append(f"{head} no box on the sun in {e['readings']} readings")
            else:
                verdict = "stable" if e["stable"] else "NOT stable"
                lines.append(f"{head} box {e['width']:g} x {e['height']:g} px "
                             f"({e['on_sun']}/{e['readings']} readings on the sun, spread {100 * e['spread']:.1f}%, {verdict})")
    for r in rep["ratios"]:
        lines.append(f"ratio {r['label']} / {r['over']} (width, height):")
        for side in SIDES:
            v = r["sides"][side]
            got = f"{v['ratio'][0]:.3f} {v['ratio'][1]:.3f}" if v["ratio"] else "unavailable"
            rule = f"{v['both_axes_rule'][0]:.3f} {v['both_axes_rule'][1]:.3f}" if v["both_axes_rule"] else "?"
            lines.append(f"  {side:<6} {got}   (W/16 by H/16 rule: {rule})")
    lines.append(f"result: {'every side stable' if rep['ok'] else 'incomplete'} (tolerance {100 * rep['tolerance']:.0f}%)")
    return "\n".join(lines)


def read(out_dir, ref_port=None, key_drive=None, samples=5, interval=0.5, centre_tol=4.0, label=None,
         game_build=GAME_BUILD, reference_root=None):
    """Take repeat readings on the attached sides and write OUT/sun_box.json. Never launches a client."""
    import time
    data = {"label": label or Path(out_dir).name}
    if ref_port:
        import reference_readback as rb
        commit = rb.read_stamp_commit(Path(reference_root) if reference_root else rb.REPO / "reference/xi-on-anything")
        pin = rb.lookup_pin(commit, game_build)
        data["ref"] = {"identity": {"reference": commit, "game": game_build},
                       "samples": rb.read_sun_box(rb.Control(ref_port), pin, samples, interval, centre_tol)}
    if key_drive:
        import pair_drive
        client = pair_drive.Kuluu(key_port=key_drive)
        readings = []
        for i in range(max(1, samples)):
            if i:
                time.sleep(interval)
            reading = kuluu_box_of(client.query("sun_screen"), centre_tol)
            reading["t"] = round(time.time(), 3)
            readings.append(reading)
        data["kuluu"] = {"samples": readings}
    if len(data) == 1:
        raise BoxError("attach at least one side: --ref-port or --key-drive")
    Path(out_dir).mkdir(parents=True, exist_ok=True)
    path = Path(out_dir) / READING
    path.write_text(json.dumps(data, indent=1) + "\n")
    return path


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="verb", required=True)
    r = sub.add_parser("read", help="write OUT/sun_box.json from the attached clients")
    r.add_argument("--out", required=True)
    r.add_argument("--ref-port", type=int)
    r.add_argument("--key-drive", type=int)
    r.add_argument("--samples", type=int, default=5)
    r.add_argument("--interval", type=float, default=0.5)
    r.add_argument("--centre-tol", type=float, default=4.0, help="box centre tolerance to the sun, px")
    r.add_argument("--label")
    r.add_argument("--reference-root", help="reference build root holding the runtime stamp (default reference/xi-on-anything)")
    r.add_argument("--game-build", default=GAME_BUILD, help="game build name of the reference launch")
    p = sub.add_parser("report", help="print the box per frame set and the ratios to the first set")
    p.add_argument("dirs", nargs="+")
    p.add_argument("--tolerance", type=float, default=DEFAULT_TOLERANCE)
    p.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    try:
        if args.verb == "read":
            print(read(args.out, args.ref_port, args.key_drive, args.samples, args.interval, args.centre_tol,
                       args.label, args.game_build, args.reference_root))
            return 0
        rep = report(args.dirs, args.tolerance)
    except Exception as err:  # noqa: BLE001 - every read or parse failure is a usage-level error here
        print(f"sun_glare_box: {err}", file=sys.stderr)
        return 2
    print(json.dumps(rep, indent=1) if args.json else format_report(rep))
    return 0 if rep["ok"] else 3


if __name__ == "__main__":
    sys.exit(main())
