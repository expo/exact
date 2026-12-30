"""Characters made of others, and the points where combining marks sit.

`compose` places parts that are drawn already, and the fonts store it as references to them. Like
the drawing functions, both take part in recording and blending."""
from fontTools.pens.ttGlyphPen import TTGlyphPen

from drawing import art, drawn, merge, name, shift

parts = {}      # character: the name of each part and where it stands
released = set()     # the characters that were there before
seats = {}      # character: {kind of mark: the point where one sits}


@drawn
def compose(c, width, *placed):
    # A part that is composed itself gives its own parts.
    parts[c] = [(inner, round(x) + u, round(y) + v) for part, x, y in placed
                for inner, u, v in parts.get(part, [(part, 0, 0)])]
    art[c] = width, merge(*(shift(art[part][1], x, y) for part, x, y in parts[c]))


@drawn
def seat(c, *points):
    seats[c] = {kind: (round(x), round(y)) for kind, x, y in points}


def references():
    """The composed characters as TrueType glyphs."""
    glyphs = {}
    names = {name(c) for c in art}
    for c, placed in parts.items():
        pen = TTGlyphPen(names)
        for part, x, y in placed:
            pen.addComponent(name(part), (1, 0, 0, 1, x, y))
        glyphs[name(c)] = pen.glyph()
    return glyphs
