"""One font file that holds every weight from Regular to Bold.

A variable font moves each point along a line between two drawings, so both must have the
same points in the same order. Uniting and cutting shapes can reorder them. `pair` puts them
back in step, and `quadratics` converts the curves of both together."""
from itertools import permutations
from math import dist

from fontTools.cu2qu.cu2qu import curves_to_quadratic
from fontTools.designspaceLib import DesignSpaceDocument
from fontTools.misc.bezierTools import splitCubicAtT
from fontTools.otlLib.builder import buildStatTable
from fontTools.otlLib.optimize.gpos import COMPRESSION_LEVEL
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables.otBase import USE_HARFBUZZ_REPACKER
from fontTools.varLib import build as build_variable


def contours(path):
    """Each contour as a list of cubic segments that ends where it starts, with its lines marked."""
    found = []
    for op, pts in path.segments:
        if op == 'moveTo':
            start = last = pts[0]
            found.append([])
            continue
        if op == 'closePath':
            pts = [start] if dist(start, last) > .01 else []
        if len(pts) == 1:
            third = [(b - a) / 3 for a, b in zip(last, pts[0])]
            handles = [tuple(a + d for a, d in zip(last, third)), tuple(b - d for b, d in zip(pts[0], third))]
            found[-1].append((True, (last, *handles, pts[0])))
        elif len(pts) == 2:
            handles = [tuple(e + (q - e) * 2 / 3 for e, q in zip(end, pts[0])) for end in (last, pts[1])]
            found[-1].append((False, (last, *handles, pts[1])))
        elif pts:
            found[-1].append((False, (last, *pts)))
        if pts:
            last = pts[-1]
    return found


def distance(a, b):
    return sum(dist(p, q) for (_, x), (_, y) in zip(a, b) for p, q in zip(x, y))


def turned(a, b):
    """Contour b, starting from the segment that keeps it closest to a."""
    return min((b[i:] + b[:i] for i in range(len(b))), key=lambda c: distance(a, c))


def pair(name, a, b):
    """The contours of two drawings of a glyph, in the same order and with the same starts."""
    a, b = contours(a), contours(b)
    if sorted(map(len, a)) != sorted(map(len, b)):
        raise ValueError(f'{name} has {[*map(len, a)]} segments in one drawing and {[*map(len, b)]} in the other')
    orders = ([turned(x, y) for x, y in zip(a, order)] for order in permutations(b)
              if all(len(x) == len(y) for x, y in zip(a, order)))
    return a, min(orders, key=lambda o: sum(map(distance, a, o)), default=[])


def quadratics(name, a, b, turns, error=.53):
    """The TrueType outlines of two drawings of a glyph, point for point alike.

    `turns` finds where a curve is level or upright. Points belong there."""
    pens = TTGlyphPen(None), TTGlyphPen(None)
    for ca, cb in zip(*pair(name, a, b)):
        for pen, c in zip(pens, (ca, cb)):
            pen.moveTo(rounded(c[0][1][0]))
        for (line_a, x), (line_b, y) in zip(ca, cb):
            if line_a and line_b:
                for pen, c in zip(pens, (x, y)):
                    pen.lineTo(rounded(c[-1]))
                continue
            t, u = turns(x), turns(y)
            at = [(i + j) / 2 for i, j in zip(t, u)] if len(t) == len(u) else sorted({*t, *u})
            for parts in zip(*(splitCubicAtT(*c, *at) if at else [c] for c in (x, y))):
                for pen, chain in zip(pens, curves_to_quadratic(parts, [error, error])):
                    pen.qCurveTo(*map(rounded, chain[1:]))
        for pen in pens:
            pen.closePath()
    return [pen.glyph() for pen in pens]


def rounded(xy):
    return tuple(round(z) for z in xy)


def combine(light, bold, weights, italic):
    """One variable font from two fonts whose outlines `quadratics` made alike."""
    doc = DesignSpaceDocument()
    low, high = min(weights.values()), max(weights.values())
    doc.addAxisDescriptor(name='Weight', tag='wght', minimum=low, default=low, maximum=high)
    for font, weight in ((light, low), (bold, high)):
        doc.addSourceDescriptor(font=font, location={'Weight': weight})
    for style, weight in weights.items():
        doc.addInstanceDescriptor(styleName=style, location={'Weight': weight})
    light.cfg[COMPRESSION_LEVEL] = 9
    font, _, _ = build_variable(doc)
    # Menus read the name of each weight here, and the link from Regular to its Bold.
    buildStatTable(font, [
        dict(tag='wght', name='Weight', values=[
            dict(value=w, name=style.replace('Italic', '').strip() or 'Regular',
                 **({'flags': 2, 'linkedValue': high} if w == low else {}))
            for style, w in weights.items()]),
        dict(tag='ital', name='Italic', values=[
            dict(value=1, name='Italic') if italic else dict(value=0, name='Roman', flags=2, linkedValue=1)]),
    ])
    font.cfg[USE_HARFBUZZ_REPACKER] = False
    font.recalcTimestamp = False
    return font
