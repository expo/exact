"""Build all new glyphs in pairs, then assemble accented forms and cell patterns."""
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.agl import UV2AGL

import cyrillic
import cells
import figures
import signs
import symbols
import greek
import latin
import marks
from design import Face
from pen import pair

MODULES = (latin, greek, cyrillic, marks, cells, figures, signs, symbols)
SHARED = {**latin.SHARED, **greek.SHARED, **cyrillic.SHARED, **signs.SHARED}
SPACES = "\u00a0\u2002\u2003\u2007\u2008\u2009\u200a\u2800"


def name(ch):
    if len(ch) > 1:
        return ch
    u = ord(ch)
    return UV2AGL.get(u, f"uni{u:04X}" if u <= 0xffff else f"u{u:X}")


def composite(parts, glyphs):
    pen = TTGlyphPen(glyphs)
    for key, dx, dy in parts:
        assert name(key) in glyphs, key
        pen.addComponent(name(key), (1, 0, 0, 1, dx, dy))
    return pen.glyph(componentFlags=0)


def no_ink():
    # U+202F has a location for measuring but paints no pixels.
    pen = TTGlyphPen(None)
    pen.moveTo((0, 0))
    pen.lineTo((0, 0))
    pen.closePath()
    return pen.glyph()


def prepare(bold):
    face = Face(bold)
    face.components = {}
    for module in MODULES:
        module.draw(face)
    return face


def extend(regular, bold):
    a, b = prepare(False), prepare(True)
    assert list(a.paths) == list(b.paths)
    assert list(a.components) == list(b.components)
    base = list(regular)
    for ch in a.paths:
        if ch in regular:
            continue
        one, two, match = pair(a.paths[ch], b.paths[ch], a.radius.get(ch, 11))
        assert match, ch
        regular[ch], bold[ch] = one, two
    for glyphs, face in ((regular, a), (bold, b)):
        glyphs["\u202f"] = no_ink()
        named = {name(ch): g for ch, g in glyphs.items()}
        for ch, parts in face.components.items():
            assert ch not in glyphs
            glyphs[ch] = named[name(ch)] = composite(parts, named)
        assert len(glyphs) == len(named)
        # Retain the original GIDs. Consecutive Unicode and glyph ranges make
        # the supplementary-plane cmap compact.
        extra = sorted(glyphs.keys()-set(base), key=lambda ch: (len(ch) > 1, ch))
        ordered = {ch: glyphs[ch] for ch in base+extra}
        glyphs.clear()
        glyphs.update(ordered)


def names_of(glyphs):
    names = {ch: name(ch) for ch in glyphs}
    for ch, model in SHARED.items():
        names[ch] = names[model]
    names["μ"] = names["µ"]
    names.update(dict.fromkeys(SPACES, "space"))
    return names
