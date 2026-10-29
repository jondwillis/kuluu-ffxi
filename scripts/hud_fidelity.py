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
# Glyph against the pixels touching it: WCAG large-text level.
SURROUND_MIN = 3.0
SURROUND_RING_PX = 2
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


def surround_contrast(image, box, pixel_scale, foreground=None):
    """WCAG ratio between glyph pixels and the pixels that touch them.

    Glyph pixels are the bright ones: above the midpoint between the box median
    (the background, for thin text) and the 98th percentile luminance. Their 4-neighbors that are not glyph pixels form the
    edge; its median is the background the eye separates the glyph from. An
    outline passes only where it actually surrounds the glyph; a glyph on a
    similar background fails, which a 5th-percentile shadow cannot hide.
    Optional foreground RGB comes from TextColor and excludes unrelated bars.
    """
    x0, y0, x1, y1 = (int(round(v * pixel_scale)) for v in box)
    rgb = image.convert('RGB')
    width, height = rgb.size
    lum = {}
    for y in range(max(0, y0 - 1), min(height, y1 + 2)):
        for x in range(max(0, x0 - 1), min(width, x1 + 2)):
            lum[(x, y)] = relative_luminance(rgb.getpixel((x, y)))
    inside = sorted(v for (x, y), v in lum.items() if x0 <= x <= x1 and y0 <= y <= y1)
    if not inside:
        return None
    peak = inside[int(0.98 * (len(inside) - 1))]
    median = inside[len(inside) // 2]
    threshold = median + 0.5 * (peak - median)
    glyph = {k for k, v in lum.items() if v >= threshold and x0 <= k[0] <= x1 and y0 <= k[1] <= y1}
    if foreground is not None:
        # Exclude bright bars or scene pixels inside an overlapping text box.
        glyph = {k for k in glyph if max(abs(rgb.getpixel(k)[i] - foreground[i])
                                         for i in range(3)) <= 48}
    edge = [lum[n] for (x, y) in glyph for n in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1))
            if n in lum and n not in glyph]
    if not glyph or not edge:
        return 0.0 if foreground is not None else None
    edge.sort()
    background = edge[len(edge) // 2]
    glyph_lum = sorted(lum[k] for k in glyph)[len(glyph) // 2]
    hi, lo = max(glyph_lum, background), min(glyph_lum, background)
    return (hi + 0.05) / (lo + 0.05)


def gray(image, box, pixel_scale, size=None):
    """Luminance rows of a panel crop, optionally resampled to `size`."""
    x0, y0, x1, y1 = (int(round(v * pixel_scale)) for v in box)
    crop = image.convert('L').crop((x0, y0, x1 + 1, y1 + 1))
    if size and crop.size != size:
        from PIL import Image
        crop = crop.resize(size, Image.BILINEAR)
    w, h = crop.size
    data = crop.tobytes()
    return [list(data[r * w:(r + 1) * w]) for r in range(h)]


def ssim(a, b, window=8, step=4):
    """Mean structural similarity of two equal-size luminance grids."""
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    h, w = len(a), len(a[0])
    scores = []
    for y in range(0, max(1, h - window + 1), step):
        for x in range(0, max(1, w - window + 1), step):
            pa = [a[j][i] for j in range(y, min(h, y + window)) for i in range(x, min(w, x + window))]
            pb = [b[j][i] for j in range(y, min(h, y + window)) for i in range(x, min(w, x + window))]
            n = len(pa)
            ma, mb = sum(pa) / n, sum(pb) / n
            va = sum((v - ma) ** 2 for v in pa) / n
            vb = sum((v - mb) ** 2 for v in pb) / n
            cov = sum((u - ma) * (v - mb) for u, v in zip(pa, pb)) / n
            scores.append(((2 * ma * mb + c1) * (2 * cov + c2)) / ((ma * ma + mb * mb + c1) * (va + vb + c2)))
    return sum(scores) / len(scores)


# The reference fill is near opaque from 60% of a panel's height down
# (docs/hud-reference-baseline.md), so that band does not depend on the scene.
OPAQUE_FROM = 0.6


def opaque_band(box):
    x0, y0, x1, y1 = box
    return [x0, y0 + OPAQUE_FROM * (y1 - y0), x1, y1]


def similarity(reference, ref_image, candidate, cand_image, region='panel'):
    """Per-panel SSIM between reference and candidate crops.

    `region='opaque'` compares only the opaque lower band of each panel, so
    the scene behind the translucent upper fill does not enter the score.
    """
    rows = []
    for name, ref_box in reference['panels'].items():
        box = candidate['panels'].get(name)
        if box is None:
            continue
        if region == 'opaque':
            ref_box, box = opaque_band(ref_box), opaque_band(box)
        a = gray(ref_image, ref_box, reference.get('pixel_scale', 1.0))
        size = (len(a[0]), len(a))
        b = gray(cand_image, box, candidate.get('pixel_scale', 1.0), size)
        rows.append((name, ssim(a, b)))
    return rows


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
            around = surround_contrast(image, text['box'], capture.get('pixel_scale', 1.0),
                                       text.get('foreground'))
            if around is not None and around < SURROUND_MIN:
                failures.append(f'text {name} surround contrast {around:.2f} < {SURROUND_MIN}')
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
    parser.add_argument('--ssim-region', choices=['panel', 'opaque'], default='panel',
                        help='Whole panel crops, or only their opaque lower band.')
    parser.add_argument('--candidate-file', action='append', default=[],
                        help='CAPTURE=PATH: load a capture exported by capture_harness instead of the stored boxes.')
    args = parser.parse_args()

    data = json.loads(args.geometry.read_text())
    captures = data['captures']
    for spec in args.candidate_file:
        name, path = spec.split('=', 1)
        captures[name] = json.loads(Path(path).read_text())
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
        if pair['reference'] in images and pair['candidate'] in images:
            for panel, value in similarity(reference, images[pair['reference']],
                                           candidate, images[pair['candidate']],
                                           args.ssim_region):
                print(f'  ssim {args.ssim_region} {panel:<10} {value:.3f}')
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
