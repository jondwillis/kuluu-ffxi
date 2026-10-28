#!/usr/bin/env python3
"""Compare measured HUD panel geometry against the executable-reference baseline.

The score and the readability gates are reported separately. A geometry score
never hides an overlap or a low-contrast text box (kuluu-next-q7y.1).

Input: a geometry JSON (see docs/hud-reference-baseline.json) with scenario
pairs of reference and candidate captures. Each capture lists its logical
viewport, panel boxes, and optional text boxes in logical pixels.
Boxes are [x0, y0, x1, y1], inclusive border pixels.

Usage:
  scripts/hud_fidelity.py docs/hud-reference-baseline.json [--scenario NAME]
      [--scale height|fixed] [--image CAPTURE=PATH ...]
"""
import argparse
import json
import sys
from pathlib import Path

REFERENCE_HEIGHT = 720.0
SCORE_TARGET = 0.90
CONTRAST_MIN = 4.5
# Two panels may share a border column or row without overlapping.
OVERLAP_TOLERANCE_PX = 0.5


def anchor_of(box, viewport):
    """Nearest viewport corner. Reference panels are anchored to their closest edges."""
    w, h = viewport
    cx = (box[0] + box[2]) / 2
    cy = (box[1] + box[3]) / 2
    return ('right' if cx > w / 2 else 'left', 'bottom' if cy > h / 2 else 'top')


def project(box, src_viewport, dst_viewport, scale):
    """Moves a reference box into the candidate viewport, keeping its anchors.

    A box that crosses the viewport center on an axis is anchored to both
    edges and stretches, as the reference chat and help bar do. Other boxes
    keep their nearest-corner anchor.
    """
    ax, ay = anchor_of(box, src_viewport)
    sw, sh = src_viewport
    dw, dh = dst_viewport
    x0, y0, x1, y1 = box
    if x0 < sw / 2 < x1:
        x0, x1 = x0 * scale, dw - (sw - x1) * scale
    elif ax == 'right':
        x0, x1 = dw - (sw - x0) * scale, dw - (sw - x1) * scale
    else:
        x0, x1 = x0 * scale, x1 * scale
    if y0 < sh / 2 < y1:
        y0, y1 = y0 * scale, dh - (sh - y1) * scale
    elif ay == 'bottom':
        y0, y1 = dh - (sh - y0) * scale, dh - (sh - y1) * scale
    else:
        y0, y1 = y0 * scale, y1 * scale
    return [x0, y0, x1, y1]


def iou(a, b):
    ix = max(0.0, min(a[2], b[2]) - max(a[0], b[0]))
    iy = max(0.0, min(a[3], b[3]) - max(a[1], b[1]))
    inter = ix * iy
    area = lambda r: max(0.0, r[2] - r[0]) * max(0.0, r[3] - r[1])
    union = area(a) + area(b) - inter
    return inter / union if union > 0 else 0.0


def overlap(a, b):
    ix = min(a[2], b[2]) - max(a[0], b[0])
    iy = min(a[3], b[3]) - max(a[1], b[1])
    return ix > OVERLAP_TOLERANCE_PX and iy > OVERLAP_TOLERANCE_PX


def relative_luminance(rgb):
    def channel(c):
        c = c / 255.0
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (channel(c) for c in rgb[:3])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def text_contrast(image, box, pixel_scale):
    """WCAG ratio between the 95th and 5th luminance percentiles inside a text box.

    Outlined or shadowed glyphs pass by their outline, as on the reference.
    """
    x0, y0, x1, y1 = (int(round(v * pixel_scale)) for v in box)
    crop = image.crop((x0, y0, x1 + 1, y1 + 1)).convert('RGB')
    raw = crop.tobytes()
    values = sorted(relative_luminance(raw[i:i + 3]) for i in range(0, len(raw), 3))
    if not values:
        return None
    lo = values[int(0.05 * (len(values) - 1))]
    hi = values[int(0.95 * (len(values) - 1))]
    return (hi + 0.05) / (lo + 0.05)


def gates(capture, image=None):
    failures = []
    panels = capture.get('panels', {})
    names = sorted(panels)
    for i, a in enumerate(names):
        for b in names[i + 1:]:
            if overlap(panels[a], panels[b]):
                failures.append(f'panel overlap: {a} x {b}')
    texts = capture.get('texts', {})
    for name, text in texts.items():
        owner = text.get('panel')
        for other, box in panels.items():
            if other != owner and overlap(text['box'], box):
                failures.append(f'text {name} intrudes into panel {other}')
        for zone in text.get('must_not_cover', []):
            if overlap(text['box'], capture['zones'][zone]):
                failures.append(f'text {name} covers {zone}')
        if image is not None:
            ratio = text_contrast(image, text['box'], capture.get('pixel_scale', 1.0))
            if ratio is not None and ratio < CONTRAST_MIN:
                failures.append(f'text {name} contrast {ratio:.2f} < {CONTRAST_MIN}')
    return failures


def score(reference, capture, scale_mode):
    scale = 1.0 if scale_mode == 'fixed' else capture['viewport'][1] / REFERENCE_HEIGHT
    rows = []
    for name, ref_box in reference['panels'].items():
        box = capture['panels'].get(name)
        if box is None:
            rows.append((name, 0.0, 'missing'))
            continue
        want = project(ref_box, reference['viewport'], capture['viewport'], scale)
        rows.append((name, iou(box, want), [round(v, 1) for v in want]))
    total = sum(r[1] for r in rows) / len(rows) if rows else 0.0
    return total, rows


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('geometry', type=Path)
    parser.add_argument('--scenario', action='append', help='Scenario names (default: all).')
    # The reference keeps fixed pixel geometry when its UI resolution matches
    # the window (docs/hud-reference-baseline.md), which native ui_scale 1.0 mirrors.
    parser.add_argument('--scale', choices=['fixed', 'height'], default='fixed')
    parser.add_argument('--image', action='append', default=[], help='CAPTURE=PATH for contrast gates.')
    args = parser.parse_args()

    data = json.loads(args.geometry.read_text())
    captures = data['captures']
    images = {}
    for spec in args.image:
        from PIL import Image
        name, path = spec.split('=', 1)
        images[name] = Image.open(path)

    failed = False
    for pair in data['pairs']:
        if args.scenario and pair['scenario'] not in args.scenario:
            continue
        reference, candidate = captures[pair['reference']], captures[pair['candidate']]
        print(f"== {pair['scenario']}: {pair['candidate']} vs {pair['reference']}")
        total, rows = score(reference, candidate, args.scale)
        for panel, value, want in rows:
            print(f'  iou {panel:<10} {value:.3f}  expected {want}')
        verdict = 'pass' if total >= SCORE_TARGET else 'FAIL'
        print(f'  geometry score {total:.3f} (target {SCORE_TARGET}, scale={args.scale}) {verdict}')
        failed |= total < SCORE_TARGET
        for side in ('reference', 'candidate'):
            problems = gates(captures[pair[side]], images.get(pair[side]))
            for problem in problems:
                print(f'  {side} gate FAIL {problem}')
            if not problems:
                print(f'  {side} gates pass')
            failed |= bool(problems) and side == 'candidate'
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
