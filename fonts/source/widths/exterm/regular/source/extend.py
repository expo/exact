"""Adds the later characters to the two approved fonts.

Each module draws into a Sheet per weight; pair.py makes matching outlines of the two.
The signs of cells.py are the same in both. Then come the codes, the hints and the marks.
"""
import copy

from fontTools.agl import UV2AGL
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.ttGlyphPen import TTGlyphPen

import cells
import combining
import components
import cyrillic
import figures
import fitting
import greek
import latin
import marks
import pair
import pointers
import shaping
import signs
from sheet import Sheet

MODULES = latin, marks, greek, cyrillic, figures, signs, pointers, cells, combining
WIDTH = 643
SPACES = (0x2002, 0x2003, 0x2007, 0x2008, 0x2009, 0x200a, 0x2800)
NARROW_SPACE = "\u202f"                 # drawn as a single point, which has a place but no ink
SHARED = {**latin.SHARED, **greek.SHARED, **cyrillic.SHARED, **signs.SHARED}


def sheets():
    both = Sheet(False), Sheet(True)
    for module in MODULES:
        for sheet in both:
            module.draw(sheet)
    regular, bold = both
    assert list(regular.new) == list(bold.new)
    return both


def drawings():
    """Compile both weights together so identical curves share one cache."""
    regular, bold = sheets()
    out = {}
    for key in regular.new:
        try:
            out[key] = pair.glyphs(regular.g(key), bold.g(key))
        except AssertionError as problem:
            raise ValueError(f"{key}: {problem}") from problem
    return out


def computed():
    out = {}
    for ch, path in cells.paths().items():
        pen = TTGlyphPen(None)
        path.draw(Cu2QuPen(pen, .5))
        glyph = pen.glyph(round=cells.at)
        cells.extend_edges(ch, glyph)
        glyph.recalcBounds(None)
        out[ch] = glyph, copy.deepcopy(glyph)
    return out


def point():
    pen = TTGlyphPen(None)
    pen.moveTo((0, 0))
    pen.lineTo((0, 0))
    pen.closePath()
    glyph = pen.glyph()
    glyph.recalcBounds(None)
    return glyph


def glyph_name(key):
    if len(key) > 1:
        return key
    code = ord(key)
    return UV2AGL.get(code, f"u{code:04X}")


def extend(builders):
    """The builders hold the Regular and the Bold, in that order."""
    cell = computed()
    everything = drawings() | cell
    everything[NARROW_SPACE] = point(), point()

    zones = []
    for i, builder in enumerate(builders):
        font = builder.font
        glyf, metrics, order = font["glyf"], font["hmtx"].metrics, font.getGlyphOrder()
        names = {chr(code): name for code, name in font.getBestCmap().items()}
        added = {}
        for key, weights in everything.items():
            name = glyph_name(key)
            assert name not in metrics, name
            glyf.glyphs[name] = weights[i]
            metrics[name] = WIDTH, weights[i].xMin
            names[key] = added[key] = name
        # Keep Unicode ranges and the parallel series of mark alternates
        # consecutive so cmap and the substitution tables can use ranges.
        order.extend(added[k] for k in sorted(added, key=lambda k: (len(k) > 1, k.partition(".")[2], k)))
        font.setGlyphOrder(order)
        glyf.glyphOrder = order
        font["maxp"].numGlyphs = len(order)

        names.update({ch: names[model] for ch, model in SHARED.items()})
        cmap = {ord(ch): name for ch, name in names.items() if len(ch) == 1}
        builder.setupCharacterMap(cmap | dict.fromkeys(SPACES, "space"))
        shaping.install(font, names, bool(i))
        zones.append(fitting.install(font, names, added, set(cell), bool(i)))
        font["OS/2"].recalcUnicodeRanges(font)
        font["OS/2"].recalcCodePageRanges(font)

    components.pack([builder.font for builder in builders], names, added, zones)
