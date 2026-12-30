"""Drawing tools. Every drawing is a pair, Regular and Bold, with the same points.

A drawing is a list of contours, a contour a list of (operator, points), and a
point a pair of positions, one for each weight. Coordinates run up from the
baseline in thousandths of an em, with the cell centred on x = 300.
"""
import math
import re

import pathops
from fontTools.cu2qu import curves_to_quadratic
from fontTools.misc.bezierTools import solveQuadratic, splitCubicAtT
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen

ROUND = .552285
SLOPE = 1 / 6     # one across for every six up, as in Explain Sans Italic


def parse(text):
    contours, tokens = [], iter(re.findall(r'[MLCZ]|-?\d+\.?\d*', text))
    for op in tokens:
        if op == 'M':
            contours.append([])
        if op != 'Z':
            n = 3 if op == 'C' else 1
            points = [(float(next(tokens)), float(next(tokens))) for _ in range(n)]
            contours[-1].append((op, points))
    return contours


def pair(regular, bold=None):
    """M x y, L x y, C control1 control2 end, Z: the same letters in both weights."""
    r, b = parse(regular), parse(bold or regular)
    shape = [[op for op, _ in c] for c in r]
    assert shape == [[op for op, _ in c] for c in b], (regular, bold)
    return [[(op, list(zip(p, q))) for (op, p), (_, q) in zip(c, d)] for c, d in zip(r, b)]


def poly(regular, bold=None):
    def text(xy):
        points = list(zip(xy[::2], xy[1::2]))
        return 'M%g %g' % points[0] + ''.join(' L%g %g' % p for p in points[1:]) + 'Z'
    return pair(text(regular), text(bold or regular))


def rect(regular, bold=None):
    def corners(r):
        x, y, X, Y = r
        return x, y, x, Y, X, Y, X, y
    return poly(corners(regular), corners(bold or regular))


def oval(regular, bold=None):
    """x, y, horizontal radius, vertical radius"""
    def text(o):
        x, y, a, b = o
        p, q = ROUND * a, ROUND * b
        return (f'M{x} {y+b:.2f} C{x+p:.2f} {y+b:.2f} {x+a:.2f} {y+q:.2f} {x+a:.2f} {y} '
                f'C{x+a:.2f} {y-q:.2f} {x+p:.2f} {y-b:.2f} {x} {y-b:.2f} '
                f'C{x-p:.2f} {y-b:.2f} {x-a:.2f} {y-q:.2f} {x-a:.2f} {y} '
                f'C{x-a:.2f} {y+q:.2f} {x-p:.2f} {y+b:.2f} {x} {y+b:.2f}Z')
    return pair(text(regular), text(bold or regular))


def dot(regular, bold=None):
    """An oval which is not slanted with the letter it belongs to."""
    return still(oval(regular, bold), (regular[1], (bold or regular)[1]))


def weights(v):
    return v if isinstance(v, tuple) else (v, v)


def change(drawing, f):
    """f(x, y, weight) gives the new position. Weight is 0 in the Regular, 1 in the Bold."""
    return [[(op, [tuple(f(*p[w], w) for w in (0, 1)) for p in points])
             for op, points in c] for c in drawing]


def move(drawing, x=0, y=0):
    x, y = weights(x), weights(y)
    return change(drawing, lambda a, b, w: (a + x[w], b + y[w]))


def scale(drawing, sx, sy, x=300, y=0):
    sx, sy = weights(sx), weights(sy)
    return change(drawing, lambda a, b, w: (x + (a - x) * sx[w], y + (b - y) * sy[w]))


def mirror(drawing, axis=300):
    return change(drawing, lambda a, b, w: (2 * axis - a, b))


def turn(drawing, x=300, y=274):
    x, y = weights(x), weights(y)
    return change(drawing, lambda a, b, w: (2 * x[w] - a, 2 * y[w] - b))


def slant(drawing, slope, pivot):
    return change(drawing, lambda a, b, w: (a + slope * (b - pivot), b))


def still(drawing, y):
    """Undo the slant about the height y, so that a dot stays round."""
    y = weights(y)
    return change(drawing, lambda a, b, w: (a - SLOPE * (b - y[w]), b))


def ease(drawing, amount, y, where=lambda x, y: 1):
    """Lean the rounds back a little about the height y before the slant.

    A slanted bowl bulges at the top right and bottom left and seems to fall
    over. where(x, y) says how much of the correction a point takes, 0 to 1.
    """
    y = weights(y)
    return change(drawing, lambda a, b, w: (a - amount * (b - y[w]) * where(a, b), b))


def ramp(start, end):
    """For ease: nothing at x = start, all of it at x = end."""
    return lambda x, y: min(1, max(0, (x - start) / (end - start)))


def both(*drawings):
    """Drawings which do not touch."""
    return [c for d in drawings for c in d]


# Welding: skia finds the union in each weight, then the two results are
# lined up again, contour by contour and point by point.

def one(drawing, w):
    path = pathops.Path()
    for c in drawing:
        for op, points in c:
            xy = [v for p in points for v in p[w]]
            {'M': path.moveTo, 'L': path.lineTo, 'C': path.cubicTo}[op](*xy)
        path.close()
    return path


def outlines(path):
    """A skia path as contours, without the points that lie in a straight line."""
    pen, contours = RecordingPen(), []
    path.draw(pen)
    for op, points in pen.value:
        if op == 'moveTo':
            contours.append([('L', list(points))])
        elif op == 'lineTo':
            contours[-1].append(('L', list(points)))
        elif op == 'curveTo':
            contours[-1].append(('C', list(points)))
        elif op == 'qCurveTo':
            a, (q, b) = contours[-1][-1][1][-1], points
            contours[-1].append(('C', [tuple((u + 2 * v) / 3 for u, v in zip(a, q)),
                                       tuple((u + 2 * v) / 3 for u, v in zip(b, q)), b]))
    return [tidy(c) for c in contours]


def tidy(contour):
    first, *rest = contour
    if near(rest[-1][1][-1], first[1][0]):
        segments = rest
    else:
        segments = rest + [first]
    segments = [s for i, s in enumerate(segments)
                if s[0] == 'C' or not near(segments[i - 1][1][-1], s[1][0])]
    out = []
    for i, (op, points) in enumerate(segments):
        nxt = segments[(i + 1) % len(segments)]
        if op == nxt[0] == 'L':
            a, b, c = segments[i - 1][1][-1], points[0], nxt[1][0]
            cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
            if abs(cross) < 1.5 * (abs(c[0] - a[0]) + abs(c[1] - a[1])):
                continue
        out.append((op, points))
    return out


def near(a, b, d=.6):
    return abs(a[0] - b[0]) < d and abs(a[1] - b[1]) < d


def line_up(regular, bold):
    """Pair the contours of two weights which have the same construction."""
    def box(c):
        xs, ys = zip(*(s[1][-1] for s in c))
        return min(xs), min(ys), max(xs), max(ys)

    def placed(c, b):
        x, y, X, Y = b
        return [((s[1][-1][0] - x) / (X - x or 1), (s[1][-1][1] - y) / (Y - y or 1)) for s in c]

    drawing, left = [], list(bold)
    for c in regular:
        best = None
        for d in left:
            if len(d) != len(c):
                continue
            gap = sum(abs(u - v) for u, v in zip(box(c), box(d)))
            p, q = placed(c, box(c)), placed(d, box(d))
            for k in range(len(d)):
                if any(c[i][0] != d[(i + k) % len(d)][0] for i in range(len(c))):
                    continue
                cost = gap + 200 * sum(abs(p[i][0] - q[(i + k) % len(q)][0])
                                       + abs(p[i][1] - q[(i + k) % len(q)][1]) for i in range(len(p)))
                if best is None or cost < best[0]:
                    best = cost, d, k
        assert best, ('the weights differ', [''.join(s[0] for s in c) for c in regular],
                      [''.join(s[0] for s in c) for c in bold])
        _, d, k = best
        left.remove(d)
        d = d[k:] + d[:k]
        contour = [('M', [(c[-1][1][-1], d[-1][1][-1])])]
        contour += [(op, list(zip(p, q))) for (op, p), (_, q) in zip(c, d)]
        if contour[-1][0] == 'L':
            contour.pop()
        drawing.append(contour)
    assert not left, 'a contour of the Bold is left over'
    return drawing


def join(*drawings):
    done = []
    for w in (0, 1):
        path = pathops.Path()
        for d in drawings:
            part = one(d, w)
            part.fillType = pathops.FillType.EVEN_ODD
            part.simplify(clockwise=True)
            path.addPath(part)
        path.simplify(clockwise=True)
        done.append(outlines(path))
    return line_up(*done)


def cut(drawing, knife):
    done = []
    for w in (0, 1):
        a, b = one(drawing, w), one(knife, w)
        a.fillType = b.fillType = pathops.FillType.EVEN_ODD
        done.append(outlines(pathops.op(a, b, pathops.PathOp.DIFFERENCE, clockwise=True)))
    return line_up(*done)


# From drawings to glyphs.

def trace(contour, w):
    """Points along the outline, close enough together to stand for it."""
    points = []
    for op, p in contour:
        if op == 'C':
            a, b, c, d = points[-1], *(q[w] for q in p)
            for i in range(1, 9):
                t, u = i / 8, 1 - i / 8
                points.append(tuple(u ** 3 * e + 3 * u * u * t * f + 3 * u * t * t * g + t ** 3 * h
                                    for e, f, g, h in zip(a, b, c, d)))
        else:
            points.append(p[0][w])
    return points


def area(contour, w):
    points = trace(contour, w)
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2


def inside(point, contour):
    x, y = point
    points = trace(contour, 0)
    hits = 0
    for (a, b), (c, d) in zip(points, points[1:] + points[:1]):
        if (b > y) != (d > y) and x < a + (y - b) * (c - a) / (d - b):
            hits += 1
    return hits % 2


def reverse(contour):
    points = [contour[0][1][0]]
    out = []
    for op, p in contour[1:]:
        out.append((op, points[-1], p))
        points.append(p[-1])
    back = [('M', [points[-1]])]
    for op, start, p in reversed(out):
        back.append((op, [*reversed(p[:-1]), start]))
    return back


def direct(drawing):
    """Ink runs clockwise and paper anticlockwise."""
    out = []
    for c in drawing:
        depth = sum(inside(c[0][1][0][0], d) for d in drawing if d is not c)
        ink = depth % 2 == 0
        assert (area(c, 0) < 0) == (area(c, 1) < 0), 'the weights run in opposite directions'
        out.append(c if (area(c, 0) < 0) == ink else reverse(c))
    return out


def turns(p, w, axis):
    a, b, c, d = (q[w][axis] for q in p)
    found = solveQuadratic(-a + 3 * b - 3 * c + d, 2 * (a - 2 * b + c), b - a)
    return sorted(t for t in found if .001 < t < .999)


def split(start, points):
    """Cut a curve where it is upright or level, in the same number of places in both weights."""
    p = [start, *points]
    cuts = []
    for axis in (0, 1):
        r, b = turns(p, 0, axis), turns(p, 1, axis)
        if len(r) == len(b):
            cuts += zip(r, b)
        else:
            cuts += [(t, t) for t in max(r, b, key=len) if .1 < t < .9]
    if not cuts:
        return [points]
    cuts.sort()
    if any(v[1] <= u[1] for u, v in zip(cuts, cuts[1:])):
        cuts = [(t, t) for t, _ in cuts]
    parts = [splitCubicAtT(*(q[w] for q in p), *(t[w] for t in cuts)) for w in (0, 1)]
    return [list(zip(a[1:], b[1:])) for a, b in zip(*parts)]


def refine(contour):
    """Move the nodes of a slanted contour to its new extremes.

    The slant shifts the highest and widest points away from the nodes which
    marked them. First cut the curves at the new ones, then draw a single
    curve through each old node, as long as the shape stays the same to about a unit.
    """
    out = [contour[0]]
    for op, points in contour[1:]:
        parts = split(out[-1][1][-1], points) if op == 'C' else [points]
        out += [(op, part) for part in parts]
    if all(near(a, b, .01) for a, b in zip(out[-1][1][-1], out[0][1][0])):
        start = next((i for i, s in enumerate(out[1:], 1) if s[0] == 'L' or level(out, i)), None)
        if start and start != len(out) - 1:
            out = [('M', [out[start][1][-1]])] + out[start + 1:] + out[1:start + 1]
    i = 1
    while i < len(out) - 1:
        (op, p), (after, q) = out[i], out[i + 1]
        short = min(length(out, i), length(out, i + 1)) < 40
        if op == after == 'C' and (short or not level(out, i)):
            curves = [merge([out[i - 1][1][-1][w], *(v[w] for v in p)],
                            [p[-1][w], *(v[w] for v in q)], 1.2 if short else .6) for w in (0, 1)]
            if all(curves):
                out[i:i + 2] = [('C', list(zip(*curves)))]
                continue
        i += 1
    return out


def level(contour, i):
    """Is the outline upright or level at the end of segment i, in both weights?"""
    points = contour[i][1]
    if len(points) < 2:
        return False
    return all(min(abs(points[-1][w][k] - points[-2][w][k]) for k in (0, 1)) < .01 for w in (0, 1))


def length(contour, i):
    a, b = contour[i - 1][1][-1], contour[i][1][-1]
    return min(math.dist(a[w], b[w]) for w in (0, 1))


def merge(first, second, limit):
    """One curve in place of two which run smoothly into each other, or None."""
    def unit(a, b):
        d = math.dist(a, b)
        return ((b[0] - a[0]) / d, (b[1] - a[1]) / d) if d > .01 else None

    u, v = unit(first[2], first[3]), unit(second[0], second[1])
    start, end = unit(first[0], first[1]), unit(second[3], second[2])
    if None in (u, v, start, end) or u[0] * v[0] + u[1] * v[1] < .9995:
        return None
    path = [at(first, i / 12) for i in range(13)] + [at(second, i / 12) for i in range(1, 13)]
    run = [0]
    for a, b in zip(path, path[1:]):
        run.append(run[-1] + math.dist(a, b))
    ts = [r / run[-1] for r in run]
    a, d = path[0], path[-1]
    for _ in range(12):
        # The best handle lengths for these positions, by least squares.
        cc = ce = ee = xc = xe = 0
        for t, p in zip(ts, path):
            s = 1 - t
            f, g = 3 * s * s * t, 3 * s * t * t
            rest = [p[k] - a[k] * (s ** 3 + f) - d[k] * (g + t ** 3) for k in (0, 1)]
            cc, ee = cc + f * f, ee + g * g
            ce += f * g * (start[0] * end[0] + start[1] * end[1])
            xc += f * (rest[0] * start[0] + rest[1] * start[1])
            xe += g * (rest[0] * end[0] + rest[1] * end[1])
        det = cc * ee - ce * ce
        if abs(det) < 1e-9:
            return None
        m, n = (xc * ee - xe * ce) / det, (xe * cc - xc * ce) / det
        if m <= 0 or n <= 0:
            return None
        curve = [a, (a[0] + m * start[0], a[1] + m * start[1]), (d[0] + n * end[0], d[1] + n * end[1]), d]
        ts = [closer(curve, t, p) for t, p in zip(ts, path)]
    gap = max(math.dist(at(curve, t), p) for t, p in zip(ts, path))
    return curve[1:] if gap < limit else None


def closer(curve, t, p):
    """One step of Newton's method towards the point of the curve nearest to p."""
    a, b, c, d = curve
    s, q = 1 - t, at(curve, t)
    over = under = 0
    for k in (0, 1):
        first = 3 * (s * s * (b[k] - a[k]) + 2 * s * t * (c[k] - b[k]) + t * t * (d[k] - c[k]))
        second = 6 * (s * (c[k] - 2 * b[k] + a[k]) + t * (d[k] - 2 * c[k] + b[k]))
        over += (q[k] - p[k]) * first
        under += first * first + (q[k] - p[k]) * second
    return min(1, max(0, t - over / under)) if under > 1e-9 else t


def at(curve, t):
    a, b, c, d = curve
    s = 1 - t
    return tuple(s ** 3 * a[k] + 3 * s * s * t * b[k] + 3 * s * t * t * c[k] + t ** 3 * d[k] for k in (0, 1))


def glyphs(drawing, error=.45):
    """The Regular and the Bold glyph, in quadratic curves and whole numbers."""
    pens = [TTGlyphPen(None), TTGlyphPen(None)]
    for contour in direct(drawing):
        contour = refine(contour)
        point = contour[0][1][0]
        for w, pen in enumerate(pens):
            pen.moveTo(whole(point[w]))
        for op, points in contour[1:]:
            if op == 'L':
                for w, pen in enumerate(pens):
                    pen.lineTo(whole(points[0][w]))
            else:
                curves = [[point[w], *(p[w] for p in points)] for w in (0, 1)]
                for pen, curve in zip(pens, curves_to_quadratic(curves, [error, error])):
                    pen.qCurveTo(*map(whole, curve[1:]))
            point = points[-1]
        for pen in pens:
            pen.closePath()
    return [pen.glyph(dropImpliedOnCurves=False) for pen in pens]


def whole(p):
    return round(p[0]), round(p[1])
