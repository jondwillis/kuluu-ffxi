#!/usr/bin/env python3
"""Measure UI panel boxes, text rows and cursors in paired client frames.

The spec marks a rough region of interest (ROI) per part, per window and per client,
in units of a 1280x720 frame. Inside each ROI the tool finds the exact edges from
contrast, so a marked box only has to separate one part from its neighbours.

  ui_box_measure.py SPEC.json --frames DIR [--ref-root DIR] [--window NAME ...]
                    [--out OUT.json] [--overlay DIR]

SPEC.json is {"windows": {name: {"frame": stem, "parts": {part: {"kind": k,
"ref": [x0,y0,x1,y1], "kuluu": [...], "same_text": bool}}}}}. A frame is read
from DIR/<stem>_ref.png and DIR/<stem>_kuluu.png. A window may name its stored
reference frame in "ref_file", a path under --ref-root, used when DIR has no
<stem>_ref.png. A window reports "missing_frames" for a side with no frame and
"unread" for a part with no box on a side. Kinds:

  panel   box of the blue-dominant panel body and its bright border lines
  rows    bright text bands: row pitch, cap height, text extent
  title   one text band on a panel border: cap height and position
  cursor  box of the bright or warm cursor pixels
  marked  the ROI is the box itself, for parts that detection cannot separate.
          Its Kuluu box must be read from the frame under test, so the committed
          spec carries none.

Each value carries the Kuluu to reference ratio. Sizes are pixels at 1280x720.
"""

import argparse
import json
import statistics
import sys
from pathlib import Path

from PIL import Image, ImageDraw

FRAME = (1280, 720)
TOLERANCE = (0.9, 1.1)


def luma(p):
    return 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]


def is_panel(p):
    r, g, b = p
    return (b >= 40 and b - max(r, g) >= 12) or (luma(p) >= 150 and b >= r)


def is_ink(p, threshold=165):
    r, _, b = p
    return luma(p) >= threshold or (r >= 180 and r - b >= 70)


def is_cursor(p):
    r, _, b = p
    return luma(p) >= 140 or (r >= 110 and r - b >= 20)


def longest_run(flags, gap=4):
    """(start, end_exclusive) of the longest true run, bridging short gaps."""
    best = None
    start = last = None
    for i, flag in enumerate(flags):
        if not flag:
            continue
        if start is None or i - last > gap + 1:
            start = i
        last = i
        if best is None or last + 1 - start > best[1] - best[0]:
            best = (start, last + 1)
    return best


def panel_box(image, roi, fill=0.5, row_gap=24):
    x0, y0, x1, y1 = roi
    px = image.load()
    cols = longest_run(
        [sum(is_panel(px[x, y]) for y in range(y0, y1)) >= fill * (y1 - y0) * 0.6 for x in range(x0, x1)])
    if not cols:
        return None
    left, right = x0 + cols[0], x0 + cols[1]
    rows = longest_run(
        [sum(is_panel(px[x, y]) for x in range(left, right)) >= fill * (right - left) for y in range(y0, y1)], row_gap)
    if not rows:
        return None
    return [left, y0 + rows[0], right, y0 + rows[1]]


def text_bands(image, roi, threshold=165, min_height=4):
    """Text bands top to bottom as dicts of top, bottom, cap, left and right."""
    x0, y0, x1, y1 = roi
    px = image.load()
    inked = [[x for x in range(x0, x1) if is_ink(px[x, y], threshold)] for y in range(y0, y1)]
    bands = []
    start = None
    for i in range(len(inked) + 1):
        on = i < len(inked) and len(inked[i]) >= 2
        if on and start is None:
            start = i
        elif not on and start is not None:
            if i - start >= min_height:
                part = inked[start:i]
                peak = max(len(row) for row in part)
                core = [k for k, row in enumerate(part) if len(row) >= 0.25 * peak]
                head = next(k for k, row in enumerate(part) if len(row) >= 2)
                bands.append({
                    'top': y0 + start + head,
                    'bottom': y0 + start + core[-1] + 1,
                    'cap': core[-1] - head + 1,
                    'left': min(row[0] for row in part if row),
                    'right': max(row[-1] for row in part if row) + 1,
                })
            start = None
    return bands


def cursor_box(image, roi):
    x0, y0, x1, y1 = roi
    px = image.load()
    hits = [(x, y) for y in range(y0, y1) for x in range(x0, x1) if is_cursor(px[x, y])]
    if not hits:
        return None
    xs, ys = [h[0] for h in hits], [h[1] for h in hits]
    return [min(xs), min(ys), max(xs) + 1, max(ys) + 1]


def measure_part(image, kind, roi, same_text):
    if kind in ('panel', 'marked'):
        box = panel_box(image, roi) if kind == 'panel' else list(roi)
        if not box:
            return None
        return {'box': box, 'x': box[0], 'y': box[1], 'width': box[2] - box[0], 'height': box[3] - box[1],
                'x_frac': round(box[0] / FRAME[0], 4), 'y_frac': round(box[1] / FRAME[1], 4),
                'width_frac': round((box[2] - box[0]) / FRAME[0], 4),
                'height_frac': round((box[3] - box[1]) / FRAME[1], 4)}
    if kind == 'cursor':
        box = cursor_box(image, roi)
        if not box:
            return None
        return {'box': box, 'x': box[0], 'y_center': (box[1] + box[3]) / 2,
                'width': box[2] - box[0], 'height': box[3] - box[1]}
    bands = text_bands(image, roi)
    if not bands:
        return None
    first = bands[0]
    values = {'cap_height': statistics.median(b['cap'] for b in bands),
              'text_left': min(b['left'] for b in bands), 'first_top': first['top'],
              'y_center': (first['top'] + first['bottom']) / 2, 'count': len(bands),
              'box': [min(b['left'] for b in bands), first['top'],
                      max(b['right'] for b in bands), bands[-1]['bottom']]}
    if len(bands) > 1:
        steps = [b['top'] - a['top'] for a, b in zip(bands, bands[1:])]
        values['row_pitch'] = statistics.median(steps)
    if same_text:
        values['text_width'] = max(b['right'] - b['left'] for b in bands)
    return values


def derived(parts):
    """Offsets between parts of one window: padding, title and cursor placement."""
    out = {}
    panel = parts.get('panel')
    rows = parts.get('rows')
    title = parts.get('title')
    cursor = parts.get('cursor')
    if panel and rows:
        out['padding_left'] = rows['text_left'] - panel['x']
        out['padding_top'] = rows['first_top'] - panel['y']
    if panel and title:
        out['title_offset_y'] = title['y_center'] - panel['y']
    if rows and cursor:
        out['cursor_gap_x'] = rows['text_left'] - cursor['x']
    return out


def ratios(ref, kul):
    out = {}
    for key, a in ref.items():
        b = kul.get(key)
        if key in ('box', 'count') or key.endswith('_frac') or not isinstance(a, (int, float)) or b is None:
            continue
        ratio = round(b / a, 3) if abs(a) >= 4 else None
        out[key] = {'ref': a, 'kuluu': b, 'ratio': ratio, 'delta_px': round(b - a, 1),
                    'outside': ratio is not None and not TOLERANCE[0] <= ratio <= TOLERANCE[1]}
    return out


def load(path):
    image = Image.open(path).convert('RGB')
    if image.size != FRAME:
        image = image.resize(FRAME, Image.LANCZOS)
    return image


def frame_path(window, side, frames, ref_root):
    path = Path(frames) / f"{window['frame']}_{side}.png"
    if path.exists():
        return path
    if side == 'ref' and 'ref_file' in window:
        stored = Path(ref_root) / window['ref_file']
        if stored.exists():
            return stored
    return None


def measure(spec, frames, overlay=None, ref_root='.', only=None):
    unknown = sorted(set(only or ()) - set(spec['windows']))
    if unknown:
        raise ValueError(f"unknown window: {', '.join(unknown)}")
    result = {}
    for name, window in spec['windows'].items():
        if only and name not in only:
            continue
        sides = {}
        absent = []
        for side in ('ref', 'kuluu'):
            path = frame_path(window, side, frames, ref_root)
            if not path:
                absent.append(side)
                sides[side] = {}
                continue
            image = load(path)
            parts = {}
            for part, cfg in window['parts'].items():
                if side in cfg:
                    found = measure_part(image, cfg['kind'], cfg[side], cfg.get('same_text', False))
                    if found:
                        parts[part] = found
            sides[side] = parts
            if overlay:
                canvas = image.copy()
                draw = ImageDraw.Draw(canvas)
                for found in parts.values():
                    draw.rectangle([found['box'][0], found['box'][1], found['box'][2] - 1, found['box'][3] - 1],
                                   outline=(255, 0, 255))
                Path(overlay).mkdir(parents=True, exist_ok=True)
                canvas.save(Path(overlay) / f'{name}_{side}.png')
        row = {part: ratios(sides['ref'].get(part, {}), sides['kuluu'].get(part, {}))
               for part in window['parts']}
        row['offsets'] = ratios(derived(sides['ref']), derived(sides['kuluu']))
        missing = [f'{side}:{part}' for side in sides if side not in absent
                   for part, cfg in window['parts'].items() if side in cfg and part not in sides[side]]
        if missing:
            row['not_detected'] = missing
        unread = [f'{side}:{part}' for side in sides for part, cfg in window['parts'].items() if side not in cfg]
        if unread:
            row['unread'] = unread
        if absent:
            row['missing_frames'] = absent
        row['measured'] = sides
        result[name] = row
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('spec')
    parser.add_argument('--frames', required=True)
    parser.add_argument('--ref-root', default='.', help='checkout that holds each window\'s ref_file')
    parser.add_argument('--window', action='append', help='measure only this window; repeatable')
    parser.add_argument('--out')
    parser.add_argument('--overlay')
    args = parser.parse_args()
    try:
        result = measure(json.loads(Path(args.spec).read_text()), args.frames, args.overlay,
                         args.ref_root, args.window)
    except ValueError as err:
        parser.error(str(err))
    text = json.dumps(result, indent=1)
    if args.out:
        Path(args.out).write_text(text + '\n')
    else:
        print(text)
    return 0


if __name__ == '__main__':
    sys.exit(main())
