"""python3 build.py   writes ExchequerMono-Italic.ttf and ExchequerMono-BoldItalic.ttf to the folder above source.

The letters are drawn upright, as pairs of outlines, in the other files. Here
they are slanted, turned into quadratic curves and put into the two fonts.
Arrows, blocks and other signs which do not slant come from the upright fonts there.
Build those first: ../build.py builds all four.
"""
import sys
from pathlib import Path

FONTS = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True

from fontTools import agl
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables.O_S_2f_2 import Panose

import caps, cyrillic, features, figures, greek, latin, letters, lower, marks, punctuation, signs, symbols
from draw import SLOPE, both, glyphs, move, rect, slant, weights
from parts import Sheet

ANGLE = -9.46           # the arc tangent of SLOPE
PIVOT = 300             # the height that stays where it was drawn
CELL, BEARING = 606, 3
ASCENT, DESCENT = 960, -250
FAMILY = 'Exchequer Mono'
COPYRIGHT = 'Copyright 2026 The Exchequer Mono Project Authors (https://github.com/expo/exact)'
LICENCE = ('This Font Software is licensed under the SIL Open Font License, Version 1.1. '
           'This license is available with a FAQ at: https://openfontlicense.org')
EDITION = 3881347200    # 2026-12-29, in seconds from 1904, so that every build is the same

SPACES = (0xa0, 0x2002, 0x2003, 0x2007, 0x2008, 0x2009, 0x200a, 0x202f)
HYPHENS = (0xad, 0x2010, 0x2011)
# Arrows, key signs, line drawing, blocks, shapes, stars, braille, sextants and Powerline signs.
UPRIGHT = (range(0x2190, 0x2200), range(0x2300, 0x2424), range(0x2500, 0x2900),
           range(0xe000, 0xf900), range(0x1fb00, 0x1fc00))


def drawings():
    g = Sheet()
    for sheet in (lower, caps, figures, punctuation, signs, latin, cyrillic, greek, letters, marks,
                  symbols, features):
        sheet.draw(g)
    return g


def lean(drawing):
    return move(slant(drawing, SLOPE, PIVOT), BEARING)


def name(key):
    if len(key) > 1:
        return key
    return agl.UV2AGL.get(ord(key), f'uni{ord(key):04X}' if ord(key) < 0x10000 else f'u{ord(key):X}')


def composed(parts, w, table):
    pen = TTGlyphPen(table)
    for key, x, y in parts:
        x, y = weights(x)[w], weights(y)[w]
        pen.addComponent(name(key), (1, 0, 0, 1, round(x + SLOPE * y), round(y)))
    return pen.glyph(componentFlags=0)


def borrow(font, taken):
    """The glyphs which stand upright in the italic too, from the upright of the same weight."""
    cmap = {c: n for c, n in font.getBestCmap().items() if any(c in r for r in UPRIGHT)}
    table, wanted = {}, list(cmap.values())
    for n in wanted:
        glyph = table[n] = font['glyf'][n]
        assert n not in taken, n
        if glyph.isComposite():
            wanted += [c.glyphName for c in glyph.components if c.glyphName not in wanted]
    return cmap, table


def build(path, w, g, made, style):
    keys = sorted(g, key=lambda k: (len(k) > 1, k))
    upright = TTFont(FONTS / f'ExchequerMono-{("Regular", "Bold")[w]}.ttf')
    missing = both(rect((96, 0, 504, 722), (80, 0, 520, 722)), rect((155, 59, 445, 663), (180, 92, 420, 630)))
    table = {'.notdef': glyphs(lean(missing))[w], 'space': TTGlyphPen(None).glyph()}
    table |= {name(k): made[k][w] if k in made else None for k in keys}
    table |= {name(k): composed(parts, w, table) for k, parts in g.parts.items()}
    names, borrowed = borrow(upright, table)
    table |= borrowed
    names |= {ord(k): name(k) for k in keys if len(k) == 1}
    names |= {c: 'space' for c in (32, *SPACES)} | {c: 'hyphen' for c in HYPHENS}
    bold = w == 1

    font = FontBuilder(1000, isTTF=True)
    font.setupGlyphOrder(list(table))
    font.setupCharacterMap(names)
    font.setupGlyf(table)
    font.setupHorizontalMetrics({n: (CELL, getattr(v, 'xMin', 0)) for n, v in table.items()})
    font.setupHorizontalHeader(ascent=ASCENT, descent=DESCENT, lineGap=0,
                               caretSlopeRise=6, caretSlopeRun=1)
    postscript = 'ExchequerMono-' + style.replace(' ', '')
    font.setupNameTable(dict(
        copyright=COPYRIGHT, familyName=FAMILY, styleName=style,
        uniqueFontIdentifier='1.000;' + postscript, fullName=f'{FAMILY} {style}',
        version='Version 1.000', psName=postscript,
        licenseDescription=LICENCE, licenseInfoURL='https://openfontlicense.org'))
    panose = Panose()
    panose.bFamilyType, panose.bSerifStyle, panose.bProportion = 2, 11, 9
    panose.bWeight, panose.bLetterForm = (8 if bold else 5), 9
    font.setupOS2(
        version=4, achVendID='    ', fsType=0, fsSelection=1 << 7 | 1 | bold << 5,
        sTypoAscender=ASCENT, sTypoDescender=DESCENT, sTypoLineGap=0,
        usWinAscent=ASCENT, usWinDescent=-DESCENT, sxHeight=(548, 552)[w], sCapHeight=722,
        usWeightClass=700 if bold else 400, usWidthClass=5, xAvgCharWidth=CELL,
        panose=panose, yStrikeoutSize=(64, 96)[w], yStrikeoutPosition=(290, 306)[w],
        ySubscriptXSize=650, ySubscriptYSize=650, ySubscriptYOffset=150,
        ySuperscriptXSize=650, ySuperscriptYSize=650, ySuperscriptYOffset=350)
    font.setupPost(isFixedPitch=1, italicAngle=ANGLE, underlinePosition=-95,
                   underlineThickness=(70, 100)[w])
    f = font.font
    f['OS/2'].recalcUnicodeRanges(f)
    f['OS/2'].recalcCodePageRanges(f)
    f['gasp'] = newTable('gasp')
    f['gasp'].version, f['gasp'].gaspRange = 1, {0xffff: 0xf}
    # The programs of the borrowed blocks need the upright's values. Without a prep table
    # FreeType hints the letters by itself, in the italic as in the upright.
    f['cvt '] = upright['cvt ']
    for limit in ('maxStackElements', 'maxSizeOfInstructions', 'maxZones'):
        setattr(f['maxp'], limit, getattr(upright['maxp'], limit))
    f['head'].macStyle = 2 | bold
    f['head'].created = f['head'].modified = EDITION
    f.recalcTimestamp = False
    features.Features(g, {k: name(k) for k in keys}, w).install(f)
    f.save(path)
    return len(names)


def main():
    g = drawings()
    made = {k: glyphs(lean(d)) for k, d in g.items() if k not in g.parts}
    for w, style in enumerate(('Italic', 'Bold Italic')):
        file = f'ExchequerMono-{style.replace(" ", "")}.ttf'
        print(file, build(FONTS / file, w, g, made, style), 'characters')


if __name__ == '__main__':
    main()
