"""Build Extra: python3 build_extra.py replaces the font in ../extra."""
from datetime import datetime, timezone
from unicodedata import category

import pathops
from fontTools import agl
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.misc.timeTools import timestampSinceEpoch
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables.otBase import USE_HARFBUZZ_REPACKER
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

from build import LICENSE, OUT, to_tt
from extra import accents, african, cyrillic, greek, maths, money, signs, small, turkic
from extra.anchors import combining_marks, marks
from extra.european import called, european, NAMES
from extra.figures import figures
from extra.keys import keys
from extra.lower import lower
from extra.outline import Hole, box, draw
from extra.parts import CAP, X, Sheet
from extra.room import added, Edges, released
from extra.spacing import features, pairs
from extra.symbols import symbols
from extra.upper import upper

AIR = 2  # Added to both sides of every glyph, for 12 and 13 px.
TABULAR = 580
TABULAR_SHIFT = {'one': -14}
FIGURES = 'zero one two three four five six seven eight nine'.split()
ADDED = accents, african, turkic, money, small, maths, signs
NEW = {called(c): ord(c) for part in (cyrillic, greek, *ADDED) for c in part.LETTERS}
UNICODE = {**{v: k for k, v in agl.UV2AGL.items()}, **NAMES, **NEW, 'periodcentered': 0xB7, 'hyphen': 0x2D, 'minus': 0x2212,
           'command': 0x2318, 'option': 0x2325, 'shift': 0x21E7, 'control': 0x2303, 'return': 0x21A9, 'tab': 0x21E5, 'delete': 0x232B, 'escape': 0x238B}


def path(contours, union=None):
    """One outline. Overlapping parts are merged only where asked, so other curves stay as drawn."""
    apart = [c for c in contours if union == 'solids' and isinstance(c, Hole)]
    res = pathops.Path()
    draw([c for c in contours if c not in apart], res.getPen())
    if union:
        res.simplify(clockwise=True)
    draw(apart, res.getPen())
    return res


def composite(table, *parts):
    pen = TTGlyphPen(table)
    for part, x, y in parts:
        pen.addComponent(part, (1, 0, 0, 1, x, y))
    glyph = pen.glyph()
    glyph.recalcBounds(table)
    return glyph


def draw_glyphs(sheet):
    """Outlines, advances and characters, in glyph order."""
    table = {'.notdef': to_tt(path([box(60, 0, 440, 716), Hole(box(130, 70, 370, 646))])), 'space': TTGlyphPen(None).glyph()}
    widths = {'.notdef': 500, 'space': 218}
    cmap = {0x20: 'space', 0xA0: 'space'}
    for name, (contours, left, right) in sheet.glyphs.items():
        outline = path(contours, sheet.union.get(name))
        x0, _, x1, _ = outline.bounds
        table[name] = to_tt(outline.transform(1, 0, 0, 1, left + AIR - x0, 0))
        table[name].recalcBounds(None)
        widths[name] = round(x1 - x0 + left + right + 2 * AIR)
        if '.' not in name:
            cmap[UNICODE[name] if name in UNICODE else ord(name)] = name
    for name, (base, mark, dx, dy) in sheet.accented.items():
        b, m = table[base], table[mark]
        x = round((b.xMin + b.xMax) / 2 - (m.xMin + m.xMax) / 2 + dx)
        table[name] = composite(table, (base, 0, 0), (mark, x, dy))
        widths[name], cmap[UNICODE[name]] = widths[base], name
    for name, (base, letter, found) in sheet.composed.items():
        b = table[letter]
        middle = (b.xMin + b.xMax) / 2
        parts = [(mark, round(middle - (table[mark].xMin + table[mark].xMax) / 2 + dx), dy) for mark, dx, dy in found]
        table[name] = composite(table, (base, 0, 0), *parts)
        widths[name], cmap[UNICODE[name]] = widths[base], name
    for name, (parts, left, right) in sheet.placed.items():
        table[name] = composite(table, *((part, round(left + AIR + x - table[part].xMin), dy) for part, x, dy in parts))
        widths[name] = round(table[name].xMax + right + AIR)
        if '.' not in name:
            cmap[UNICODE[name]] = name
    for name, (mark, x) in sheet.overlaid.items():
        table[name] = composite(table, (mark, round(x - table[mark].xMin), 0))
        widths[name] = 0
        if '.' not in name:
            cmap[int(name[3:], 16)] = name
    for name in FIGURES:
        g = table[name]
        x = round((TABULAR - (g.xMax - g.xMin)) / 2 - g.xMin + TABULAR_SHIFT.get(name, 0))
        table[name + '.tnum'], widths[name + '.tnum'] = composite(table, (name, x, 0)), TABULAR
    for part in cyrillic, greek, african, turkic, maths, signs:
        cmap.update(part.SAME)
    for c, width in signs.SPACES.items():
        name = f'uni{c:04X}'
        table[name], widths[name], cmap[c] = TTGlyphPen(None).glyph(), width, name
    return table, widths, cmap


def spaced(font, order):
    """The feature code for kerning and figures."""
    cmap = font.getBestCmap()
    kerning = pairs(order)
    letters = {c for part in (accents, african, turkic) for c in part.LETTERS}
    fresh = {called(c) for part in ADDED for c in part.LETTERS}
    old = [n for c, n in cmap.items() if n not in fresh and c not in signs.SAME and category(chr(c)) not in ('Mn', 'Zs')]
    edges = Edges(font, dict.fromkeys(old))
    own = released(edges, kerning, {**NAMES, **{called(c): c for c in cyrillic.LETTERS + greek.LETTERS}})
    kerning |= own
    edges = Edges(font, dict.fromkeys(cmap.values()))
    return features(order, own) + '\n' + added(edges, kerning, letters, cmap)


def main():
    sheet = Sheet()
    for part in (lower, upper, figures, symbols, european, cyrillic.cyrillic, greek.greek, keys,
                 accents.accents, african.african, turkic.turkic, money.money, small.small, maths.maths, signs.signs, combining_marks):
        part(sheet)
    table, widths, cmap = draw_glyphs(sheet)

    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(list(table))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(table)
    fb.setupHorizontalMetrics({n: (w, getattr(table[n], 'xMin', 0)) for n, w in widths.items()})
    fb.setupHorizontalHeader(ascent=960, descent=-250, lineGap=0)
    fb.setupNameTable(dict(**{**LICENSE, 'copyright': LICENSE['copyright'].replace('Explain Sans', 'Extra')},
                           familyName='Extra', styleName='Regular', fullName='Extra', psName='Extra-Regular',
                           uniqueFontIdentifier='1.000;NONE;Extra-Regular', version='Version 1.000'))
    # Extra is strong as drawn and has one style, so it is a Regular. Headings on the web need
    # font-weight: 400, or the browser thickens it into a false bold.
    fb.setupOS2(version=4, fsSelection=0xc0, fsType=0, achVendID='NONE', usWeightClass=400, usWidthClass=5,
                sxHeight=X, sCapHeight=CAP, sTypoAscender=960, sTypoDescender=-250, sTypoLineGap=0,
                usWinAscent=990, usWinDescent=250, usMaxContext=3, ulCodePageRange1=0x19f)
    fb.setupPost(underlinePosition=-120, underlineThickness=80)
    fb.setupMaxp()
    # The same treatment as Explain Sans: smooth rendering, and a control program that only keeps
    # FreeType from replacing the spacing of small text.
    fb.font['gasp'] = newTable('gasp')
    fb.font['gasp'].gaspRange = {65535: 10}
    fb.font['prep'] = newTable('prep')
    fb.font['prep'].program = Program()
    fb.font['prep'].program.fromBytecode(bytes([0xB0, 0, 0x21] * 6))
    order = list(table)
    code = spaced(fb.font, order), small.features(), marks(fb.font)
    addOpenTypeFeaturesFromString(fb.font, '\n'.join(code))

    # Use the release date so subsequent builds of a version are identical.
    fb.font.cfg[USE_HARFBUZZ_REPACKER] = False          # packs the same with or without HarfBuzz
    fb.font.recalcTimestamp = False
    fb.font['head'].created = fb.font['head'].modified = timestampSinceEpoch(datetime(2026, 12, 28, tzinfo=timezone.utc).timestamp())
    ttf = OUT / 'extra/Extra-Regular.ttf'
    fb.save(ttf)
    print(f'{ttf.name}  {ttf.stat().st_size:,} bytes')


if __name__ == '__main__':
    main()
