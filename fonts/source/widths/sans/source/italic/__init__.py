"""The Italic and the Bold Italic: their drawings, on top of the uprights, and what finishes them."""
from math import atan, degrees
import grid
import spacing
from . import letters, capitals, figures, marks, symbols, latin, greek, cyrillic, pairs, room, slope

# The heights that hinting holds. The a is a round letter here, and f and j have tails.
LIKE = {**grid.LIKE, 'a': 'o', 'а': 'o'}


def drawings(upright, bold):
    """Every glyph of the upright again, drawn for the slope but still standing up."""
    f = {'.notdef': upright['.notdef']}
    for part in letters, capitals, figures, marks, symbols, latin, greek, cyrillic:
        getattr(part, part.__name__.rpartition('.')[2])(f, upright, bold)
    assert set(f) == set(upright)
    return {c: f[c] for c in upright}


def lean(weights):
    """The outlines of the Regular and the Bold, leaning about half their x-height."""
    return slope.lean(weights, [slope.HALF[False], slope.HALF[True]])


def finish(tt, name, bold, first, later):
    """The slope of the caret and of raised figures, hinting and kerning."""
    half = slope.HALF[bold]
    at = lambda y: round((y-half)/slope.RISE)
    tt['post'].italicAngle = -round(degrees(atan(1/slope.RISE)), 2)
    tt['hhea'].caretSlopeRise, tt['hhea'].caretSlopeRun, tt['hhea'].caretOffset = slope.RISE, 1, at(0)
    os2 = tt['OS/2']
    os2.ySubscriptXOffset, os2.ySuperscriptXOffset = at(130), at(612)
    grid.control(tt, bold, LIKE, 'fjſ')
    spacing.fit(tt, name, bold, first, later, pairs.change)
