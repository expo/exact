"""Adds the later characters to the two approved fonts.

Each module draws into a Sheet per weight, and align.py makes matching outlines of the two.
A composed letter becomes components. The signs of cells.py are the same in both weights.
Then come the codes, the hints and the marks.
"""
from copy import deepcopy

from fontTools.agl import UV2AGL
from fontTools.otlLib.maxContextCalc import maxCtxFont
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables._g_l_y_f import Glyph, GlyphComponent

import accents
import cells
import cyrillic
import fitting
import greek
import latin
import pointers
import shaping
import small
import symbols
from align import outlines
from design import draw
from forms import forms
from pen import Sheet

MODULES = latin, accents, greek, cyrillic, small, symbols, pointers, cells
SHARED = {ch: model for module in MODULES for ch, model in getattr(module, "SHARED", {}).items()}
WIDTH = 430
SPACES = 0x2002, 0x2003, 0x2007, 0x2008, 0x2009, 0x200a, 0x2800
NARROW_SPACE = "\u202f"                 # drawn as a single point, which has a place but no ink
DOT = "braille.dot"
ROUND_XY = 0x0004


def sheets():
    """The drawings of both weights."""
    out = []
    for bold in (False, True):
        sheet = Sheet(bold, draw(bold))
        tools = forms(sheet)
        for module in MODULES:
            if hasattr(module, "draw"):
                module.draw(sheet, tools)
        out.append(sheet)
    return out


def quadratic(drawing):
    pen = TTGlyphPen(None)
    drawing.draw(Cu2QuPen(pen, .5))
    return pen.glyph()


def point():
    pen = TTGlyphPen(None)
    pen.moveTo((0, 0))
    pen.lineTo((0, 0))
    pen.closePath()
    return pen.glyph()


def composite(parts):
    """A glyph of components (glyph name, x, y)."""
    glyph = Glyph()
    glyph.numberOfContours = -1
    glyph.components = []
    for name, x, y in parts:
        part = GlyphComponent()
        part.glyphName, part.x, part.y = name, x, y
        # What moves up or down goes by whole pixels and keeps the hints of its model.
        part.flags = ROUND_XY if y else 0
        glyph.components.append(part)
    return glyph


def glyph_name(key):
    if len(key) > 1:
        return key
    code = ord(key)
    return UV2AGL.get(code, f"uni{code:04X}" if code < 0x10000 else f"u{code:X}")


def extend(builders):
    """The builders hold the Regular and the Bold, in that order."""
    pair = sheets()
    keys = [key for key in pair[0] if key not in pair[0].approved]
    assert keys == [key for key in pair[1] if key not in pair[1].approved]
    drawn = {key: outlines(pair[0][key], pair[1][key]) for key in keys if key not in pair[0].composed}
    computed = {ch: quadratic(drawing) for ch, drawing in cells.paths().items()}
    computed[DOT] = quadratic(cells.braille_dot())
    computed[NARROW_SPACE] = point()

    for i, builder in enumerate(builders):
        font, sheet = builder.font, pair[i]
        glyf, metrics, order = font["glyf"], font["hmtx"].metrics, font.getGlyphOrder()
        names = {chr(code): name for code, name in font.getBestCmap().items()}
        names.update({key: glyph_name(key) for key in [*keys, *computed, *cells.BRAILLE]})
        glyphs = {key: drawn[key][i] for key in drawn}
        for key in keys:
            if key in sheet.composed:
                glyphs[key] = composite([(names[part], x, y) for part, x, y in sheet.composed[key]])
        glyphs.update({key: deepcopy(glyph) for key, glyph in computed.items()})
        glyphs.update({ch: composite([(names[DOT], x, y) for x, y in cells.braille(ch)]) for ch in cells.BRAILLE})
        for key, glyph in glyphs.items():
            assert names[key] not in metrics, key
            glyf.glyphs[names[key]] = glyph
            order.append(names[key])
        font.setGlyphOrder(order)
        glyf.glyphOrder = order
        for key, glyph in glyphs.items():
            glyph.recalcBounds(glyf)
            metrics[names[key]] = WIDTH, glyph.xMin
        font["maxp"].numGlyphs = len(order)

        names.update({ch: names[model] for ch, model in SHARED.items()})
        codes = {ord(ch): name for ch, name in names.items() if len(ch) == 1}
        builder.setupCharacterMap(codes | dict.fromkeys(SPACES, "space"))
        fitting.install(font, names, glyphs, sheet.composed, bool(i))
        shaping.install(font, names, bool(i))
        font["OS/2"].recalcUnicodeRanges(font)
        font["OS/2"].recalcCodePageRanges(font)
        font["OS/2"].usMaxContext = maxCtxFont(font)
