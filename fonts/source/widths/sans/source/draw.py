"""Contour tools for Explain Sans Skinny. All coordinates are in font units."""
import pathops
from fontTools.cu2qu.cu2qu import curves_to_quadratic
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.misc.bezierTools import splitCubicAtT
from fontTools.pens.basePen import decomposeQuadraticSegment
from fontTools.misc.roundTools import otRound


def shape(x, y, *segments):
    """One closed ink contour. (x,y) is a line, (a,b,c,d,x,y) a cubic."""
    p = pathops.Path()
    p.moveTo(x, y)
    for s in segments:
        if len(s) == 2:
            p.lineTo(*s)
        else:
            p.cubicTo(*s)
    p.close()
    if not p.clockwise:
        p.reverse()
    return p


def rect(x0, y0, x1, y1):
    return shape(x0, y0, (x0, y1), (x1, y1), (x1, y0))


def roundel(x, y, rx, ry=None, tension=.5523):
    if ry is None:
        ry = rx
    a, b = rx * tension, ry * tension
    return shape(x-rx, y, (x-rx, y+b, x-a, y+ry, x, y+ry),
                 (x+a, y+ry, x+rx, y+b, x+rx, y),
                 (x+rx, y-b, x+a, y-ry, x, y-ry),
                 (x-a, y-ry, x-rx, y-b, x-rx, y))


def join(*pieces):
    p = pathops.Path()
    for part in pieces:
        p.addPath(part)
    return p


def hollow(body, *counters):
    holes = join(*counters)
    holes.reverse()
    return join(body, holes)


def shift(p, x, y=0):
    return p.transform(translateX=x, translateY=y)


def flip(p, x=None, y=None):
    """Flip around x/2 or y/2, correcting winding for single reflections."""
    q = p.transform(-1 if x is not None else 1, 0, 0, -1 if y is not None else 1, x or 0, y or 0)
    if (x is None) != (y is None):
        q.reverse()
    return q


def ir(p):
    return tuple(map(otRound, p))


# ---- From drawings to TrueType, both weights at once ----------------------
#
# A contour becomes a list of segments. A segment is a tuple of points: two
# for a line, four for a cubic. Both weights travel through the same steps, so
# that every point of one has its partner in the other.

def contours(path):
    out = []
    for op, pts in (path.segments if path else ()):
        if op == "moveTo":
            first = here = pts[0]
            segs = []
        elif op in ("lineTo", "curveTo"):
            if op == "curveTo" or pts[0] != here:
                segs.append((here, *pts))
            here = pts[-1]
        elif op == "qCurveTo":
            # Merging pieces can turn a cubic into quadratics. Raise them.
            for q, e in decomposeQuadraticSegment(pts):
                segs.append((here, *(tuple(u+(v-u)*2/3 for u, v in zip(end, q))
                                     for end in (here, e)), e))
                here = e
        elif op == "closePath":
            if here != first:
                segs.append((here, first))
            out.append(segs)
        else:
            raise ValueError(op)
    return out


def merged(path):
    """The contours without overlaps, or the drawing itself if it has none."""
    raw = contours(path)
    if not raw:
        return raw
    p = join(path)
    p.simplify(clockwise=True)
    if len(contours(p)) == len(raw) and abs(abs(p.area) - abs(path.area)) < 2:
        return raw
    return contours(p)


def kinds(contour):
    return [len(s) for s in contour]


def pair(a, b, closely=False):
    """Give b the contour order and the starting points of a, if it can.

    Drawings that agree as they stand are left alone, unless asked to look
    `closely`. Merging pieces may start a contour elsewhere, so those are
    matched by shape and position.
    """
    if not closely and [kinds(c) for c in a] == [kinds(c) for c in b]:
        return b
    if sorted(map(len, a)) != sorted(map(len, b)):
        return None

    def frame(cs):
        pts = [p for c in cs for s in c for p in s]
        lo = [min(p[i] for p in pts) for i in (0, 1)]
        hi = [max(p[i] for p in pts) for i in (0, 1)]
        return lambda p: [(p[i]-lo[i])/((hi[i]-lo[i]) or 1) for i in (0, 1)]

    if not a:
        return []
    fa, fb = frame(a), frame(b)
    left, out = list(b), []
    for c in a:
        best = None
        for d in left:
            if len(d) != len(c):
                continue
            for r in range(len(d)):
                e = d[r:] + d[:r]
                if kinds(e) != kinds(c):
                    continue
                cost = sum(abs(u-v) for s, t in zip(c, e)
                           for u, v in zip(fa(s[0]), fb(t[0])))
                if best is None or cost < best[0]:
                    best = cost, d, e
        if best is None:
            return None
        left.remove(best[1])
        out.append(best[2])
    return out


def blend(a, b, t):
    return [[tuple(tuple(u+(v-u)*t for u, v in zip(p, q)) for p, q in zip(s, z))
             for s, z in zip(c, d)] for c, d in zip(a, b)]


def turns(cubic):
    """Where a cubic is level or upright, away from its ends."""
    found = []
    for axis in (0, 1):
        p0, p1, p2, p3 = (p[axis] for p in cubic)
        a, b, c = p3-3*p2+3*p1-p0, 2*(p2-2*p1+p0), p1-p0
        if abs(a) < 1e-6:
            roots = [-c/b] if abs(b) > 1e-6 else []
        else:
            q = b*b-4*a*c
            roots = [] if q <= 0 else [(-b-q**.5)/(2*a), (-b+q**.5)/(2*a)]
        found += [(t, axis) for t in roots if .015 < t < .985]
    return sorted(found)


def outlines(drawings):
    """TrueType glyphs, point for point alike, from drawings that match."""
    pens = [TTGlyphPen(None) for _ in drawings]
    for group in zip(*drawings):
        for pen, c in zip(pens, group):
            pen.moveTo(ir(c[0][0]))
        for segs in zip(*group):
            if len(segs[0]) == 2:
                ends = [ir(s[1]) for s in segs]
                if any(ir(s[0]) != e for s, e in zip(segs, ends)):
                    for pen, e in zip(pens, ends):
                        pen.lineTo(e)
                continue
            cuts = [turns(s) for s in segs]
            if len({tuple(k for _, k in c) for c in cuts}) > 1:
                most = max(cuts, key=len)
                cuts = [c if len(c) == len(most) else most for c in cuts]
            parts = [splitCubicAtT(*s, *(t for t, _ in c)) if c else [s]
                     for s, c in zip(segs, cuts)]
            for piece in zip(*parts):
                for pen, q in zip(pens, curves_to_quadratic(piece, [.54]*len(piece))):
                    pen.qCurveTo(*map(ir, q[1:]))
        for pen in pens:
            pen.closePath()
    return [pen.glyph() for pen in pens]
