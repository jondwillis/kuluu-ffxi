#!/usr/bin/env python3
"""Build the list face from DejaVu Sans by thickening its vertical stems.

Each outline point with ink to its left moves right, in proportion to how much
its edge faces right. Advances, vertical metrics and horizontal strokes stay as
they are, so line widths and row pitch do not move. Needs fontTools.
The source is the bracket-patched DejaVuSans.ttf; see assets/fonts/SOURCES.md.

  embolden_list_face.py SOURCE OUTPUT [--shift UNITS]
"""
import argparse
import math

from fontTools.ttLib import TTFont
from fontTools.ttLib.tables._g_l_y_f import GlyphCoordinates

# Stem growth in font units (2048 per em): the one setting of the list face weight.
STEM_SHIFT = 14
FAMILY = 'Kuluu List Sans'
# Name table records that carry the family: family, unique id, full name, PostScript name.
RENAMED = {1: FAMILY, 3: FAMILY, 4: FAMILY, 6: FAMILY.replace(' ', ''), 16: FAMILY}


def outward_x(start, end):
    """The rightward part of the edge's normal. TrueType ink lies right of the travel
    direction, so only a downward edge has ink to its left."""
    dx, dy = end[0] - start[0], end[1] - start[1]
    length = math.hypot(dx, dy)
    return max(0.0, -dy / length) if length else 0.0


def thicken_contour(points, shift):
    moved = []
    for index, point in enumerate(points):
        before = next((p for p in (points[index - step] for step in range(1, len(points))) if p != point), point)
        after = next(
            (p for p in (points[(index + step) % len(points)] for step in range(1, len(points))) if p != point),
            point,
        )
        weight = max(outward_x(before, point), outward_x(point, after))
        moved.append((point[0] + round(shift * weight), point[1]))
    return moved


def thicken(font, shift):
    glyphs = font['glyf']
    for name in font.getGlyphOrder():
        glyph = glyphs[name]
        # A composite draws its components, which thicken as glyphs of their own.
        if glyph.isComposite() or glyph.numberOfContours <= 0:
            continue
        points = list(glyph.coordinates)
        moved = []
        first = 0
        for last in glyph.endPtsOfContours:
            moved += thicken_contour(points[first:last + 1], shift)
            first = last + 1
        glyph.coordinates = GlyphCoordinates(moved)
        glyph.removeHinting()
    # Moved points invalidate the hinting programs, which the renderer does not run.
    for table in ('fpgm', 'prep', 'cvt ', 'hdmx', 'LTSH', 'VDMX'):
        if table in font:
            del font[table]


def rename(font):
    for record in font['name'].names:
        if record.nameID in RENAMED:
            record.string = RENAMED[record.nameID]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('source')
    parser.add_argument('output')
    parser.add_argument('--shift', type=int, default=STEM_SHIFT)
    args = parser.parse_args()
    font = TTFont(args.source, recalcTimestamp=False)
    thicken(font, args.shift)
    rename(font)
    font.save(args.output)


if __name__ == '__main__':
    main()
