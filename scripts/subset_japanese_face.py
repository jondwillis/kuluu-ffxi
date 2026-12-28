#!/usr/bin/env python3
"""Build the Japanese fallback face as a subset of Noto Sans JP.

Keeps every character that code page 932 (Windows Shift-JIS) can spell above U+04FF, plus the
half-width katakana; the bundled DejaVu faces draw the rest. Vertical metrics are set to DejaVu
Sans Mono's, so a line that holds Japanese keeps the height and baseline of a Latin line.
Needs fontTools. The source is the official release file; see assets/fonts/SOURCES.md.

  subset_japanese_face.py SOURCE OUTPUT
"""
import argparse

from fontTools import subset
from fontTools.ttLib import TTFont

FAMILY = 'Kuluu Japanese Sans'
POSTSCRIPT_NAME = FAMILY.replace(' ', '')
# Name table records that carry the family: family, unique id, full name, PostScript name.
RENAMED = {1: FAMILY, 3: FAMILY, 4: FAMILY, 6: POSTSCRIPT_NAME, 16: FAMILY}
# DejaVu Sans Mono's ascent and descent (1901 and 483 of 2048 units) in 1000 units per em.
ASCENT, DESCENT = 928, 236
# Below this code point the DejaVu faces already hold what Shift-JIS spells.
FIRST_CODE_POINT = 0x500
HALFWIDTH_KANA = range(0xFF61, 0xFFA0)
# cp932 decodes its user-defined area to private use; no face draws it.
PRIVATE_USE = range(0xE000, 0xF900)


def code_points():
    out = set(HALFWIDTH_KANA)
    for lead in [*range(0x81, 0xA0), *range(0xE0, 0xFD)]:
        for trail in range(0x40, 0xFD):
            try:
                text = bytes([lead, trail]).decode('cp932')
            except UnicodeDecodeError:
                continue
            code = ord(text) if len(text) == 1 else 0
            if code >= FIRST_CODE_POINT and code not in PRIVATE_USE:
                out.add(code)
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source')
    parser.add_argument('output')
    args = parser.parse_args()

    font = TTFont(args.source, recalcTimestamp=False)
    options = subset.Options()
    options.hinting = False
    options.layout_features = []
    options.name_IDs = ['*']
    options.drop_tables += ['GSUB', 'GPOS', 'vhea', 'vmtx', 'VORG']
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=code_points())
    subsetter.subset(font)

    for record in font['name'].names:
        if record.nameID in RENAMED:
            record.string = RENAMED[record.nameID]
    cff = font['CFF '].cff
    cff.fontNames = [POSTSCRIPT_NAME]
    cff[0].FullName = cff[0].FamilyName = FAMILY

    hhea, os2 = font['hhea'], font['OS/2']
    hhea.ascent, hhea.descent, hhea.lineGap = ASCENT, -DESCENT, 0
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = ASCENT, -DESCENT, 0
    os2.usWinAscent, os2.usWinDescent = ASCENT, DESCENT
    font.save(args.output)


if __name__ == '__main__':
    main()
