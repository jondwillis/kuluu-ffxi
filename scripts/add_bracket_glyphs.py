#!/usr/bin/env python3
"""Add Kuluu-owned lenticular bracket glyphs (U+3010, U+3011) to the bundled faces.

English game text uses them and DejaVu has neither. Each is a solid block with a
concave inner side, drawn here as an outline; no game glyph is read. Needs fontTools.
Running it again on a patched face changes nothing.
"""
from pathlib import Path

from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

FONTS = Path(__file__).resolve().parents[1] / 'kuluu-render/assets/fonts'
# Face name, horizontal shear per font unit of height (the oblique faces lean).
FACES = {
    'DejaVuSansMono': 0.0,
    'DejaVuSansMono-Bold': 0.0,
    'DejaVuSansMono-Oblique': 0.194,
    'DejaVuSansCondensed-BoldOblique': 0.194,
    'DejaVuSans': 0.0,
}
# Vertical extent of the face's own square brackets.
BOTTOM, TOP = -270, 1556
# Ink width and the narrowest point of the block, as parts of the advance.
INK, WAIST = 0.46, 0.18
OPEN, CLOSE = 0x3010, 0x3011


def glyph(advance, shear, mirrored):
    ink = round(advance * INK)
    left = (advance - ink) // 2
    mid = (TOP + BOTTOM) // 2
    # The control point that puts the curve's middle at the waist width.
    control = left + 2 * round(advance * WAIST) - ink

    def at(x, y):
        x = advance - x if mirrored else x
        return (round(x + shear * (y - mid)), y)

    points = [at(left, BOTTOM), at(left, TOP), at(left + ink, TOP)]
    curve = [at(control, mid), at(left + ink, BOTTOM)]
    pen = TTGlyphPen(None)
    if mirrored:
        # Mirroring reverses the winding, so trace the outline backwards.
        pen.moveTo(curve[1])
        pen.qCurveTo(curve[0], points[2])
        pen.lineTo(points[1])
        pen.lineTo(points[0])
    else:
        pen.moveTo(points[0])
        pen.lineTo(points[1])
        pen.lineTo(points[2])
        pen.qCurveTo(*curve)
    pen.closePath()
    return pen.glyph()


def main():
    for face, shear in FACES.items():
        path = FONTS / f'{face}.ttf'
        font = TTFont(path, recalcTimestamp=False)
        if OPEN in font.getBestCmap():
            continue
        advance = font['hmtx']['bracketleft'][0]
        names = {OPEN: 'uni3010', CLOSE: 'uni3011'}
        order = font.getGlyphOrder() + list(names.values())
        font.setGlyphOrder(order)
        font['glyf'].glyphOrder = order
        for code, name in names.items():
            shape = glyph(advance, shear, code == CLOSE)
            font['glyf'].glyphs[name] = shape
            shape.recalcBounds(font['glyf'])
            font['hmtx'][name] = (advance, shape.xMin)
            for table in font['cmap'].tables:
                if table.isUnicode():
                    table.cmap[code] = name
        if 'post' in font and font['post'].formatType == 2.0:
            font['post'].extraNames = []
            font['post'].mapping = {}
        font.save(path)
        print(f'patched {path.name}')


if __name__ == '__main__':
    main()
