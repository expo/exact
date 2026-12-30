"""A small drawing table: outlines with cubic curves, given by their turning points.

A curve is said by where it goes, the direction it leaves and arrives in, and how far
each handle reaches (as a fraction of the way to the corner, .55 being an ellipse).
Directions are 'h', 'v', or a (dx, dy) pair; None carries on smoothly."""
import math
import pathops
from fontTools.cu2qu.cu2qu import curves_to_quadratic
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.misc.bezierTools import splitCubicAtT, solveQuadratic

def _dir(d):
    return {'h': (1, 0), 'v': (0, 1)}.get(d, d) if isinstance(d, str) else d

def _meet(p, d, q, e):
    det = d[0] * e[1] - d[1] * e[0]
    if abs(det) < 1e-9: return None
    t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / det
    return (p[0] + t * d[0], p[1] + t * d[1])

class Shape:
    """A list of closed contours; each is a start point and segments."""
    def __init__(s): s.c = []; s.d = None
    # --- drawing
    def M(s, x, y): s.c.append([(x, y)]); s.d = None; return s
    @property
    def at(s):
        l = s.c[-1][-1]; return l if len(l) == 2 else l[4:]
    def L(s, *pts):
        """Straight lines through x, y, x, y ..."""
        for i in range(0, len(pts), 2):
            p = s.at; q = (pts[i], pts[i + 1]); s.d = (q[0] - p[0], q[1] - p[1]); s.c[-1].append(q)
        return s
    def B(s, *c): s.c[-1].append(tuple(c)); s.d = (c[4] - c[2], c[5] - c[3]); return s
    def C(s, x, y, d0, d1, a=.55, b=None):
        """A curve to x, y leaving along d0 and arriving along d1."""
        b = a if b is None else b
        p, q = s.at, (x, y); d0 = _dir(d0) if d0 is not None else s.d; d1 = _dir(d1)
        m = _meet(p, d0, q, d1)
        if m is None: raise ValueError(f"no corner between {p} {q}")
        c1 = (p[0] + a * (m[0] - p[0]), p[1] + a * (m[1] - p[1])); c2 = (q[0] + b * (m[0] - q[0]), q[1] + b * (m[1] - q[1]))
        return s.B(*c1, *c2, x, y)
    def hv(s, x, y, a=.55, b=None): return s.C(x, y, 'h', 'v', a, b)
    def vh(s, x, y, a=.55, b=None): return s.C(x, y, 'v', 'h', a, b)
    def toh(s, x, y, f=.45, a=.5, b=.6):
        """Arrives level; the corner stands f of the way along."""
        p = s.at; return s.C(x, y, (f * (x - p[0]), y - p[1]), 'h', a, b)
    def frh(s, x, y, f=.45, a=.6, b=.5):
        """Leaves level; f is measured from the far end, so toh and frh mirror each other."""
        p = s.at; return s.C(x, y, 'h', (f * (x - p[0]), y - p[1]), a, b)
    def S(s, x, y, d0, d1, a, b):
        """An S-bend: handle lengths in units, directions pointing the way of travel."""
        p = s.at; d0 = _dir(d0) if d0 is not None else s.d; d1 = _dir(d1)
        n0 = math.hypot(*d0); n1 = math.hypot(*d1)
        return s.B(p[0] + d0[0] / n0 * a, p[1] + d0[1] / n0 * a, x - d1[0] / n1 * b, y - d1[1] / n1 * b, x, y)
    # --- ready parts
    def poly(s, *pts): return s.M(*pts[:2]).L(*pts[2:])
    def box(s, x0, y0, x1, y1): return s.poly(x0, y0, x0, y1, x1, y1, x1, y0)
    def oval(s, x0, y0, x1, y1, dx=0, dy=0, k=.56, j=None, hole=False):
        """k: the easy quarters (top left, bottom right). j: the brisk ones."""
        j = k if j is None else j; cx = (x0 + x1) / 2; cy = (y0 + y1) / 2
        k, k2 = k if isinstance(k, tuple) else (k, k); j, j2 = j if isinstance(j, tuple) else (j, j)
        if hole: return s.M(cx + dx, y1).hv(x0, cy - dy, k, k2).vh(cx - dx, y0, j2, j).hv(x1, cy + dy, k, k2).vh(cx + dx, y1, j2, j)
        return s.M(cx + dx, y1).hv(x1, cy + dy, j, j2).vh(cx - dx, y0, k2, k).hv(x0, cy - dy, j, j2).vh(cx + dx, y1, k2, k)
    # --- changes
    def map(s, f):
        r = Shape()
        r.c = [[tuple(v for i in range(0, len(g), 2) for v in f(g[i], g[i + 1])) for g in c] for c in s.c]; return r
    def move(s, dx, dy=0): return s.map(lambda x, y: (x + dx, y + dy))
    def flip(s, w): return s.map(lambda x, y: (w - x, y))
    def flop(s, h): return s.map(lambda x, y: (x, h - y))
    def turn(s, w, h): return s.map(lambda x, y: (w - x, h - y))
    def scale(s, a, b=None, ox=0, oy=0):
        b = a if b is None else b; return s.map(lambda x, y: (ox + (x - ox) * a, oy + (y - oy) * b))
    def ease(s, *knots):
        """Shift the strokes between knots (x, dx), so that their weight survives a new width."""
        def rule(x, y):
            if x <= knots[0][0]: return x + knots[0][1], y
            for (a, da), (b, db) in zip(knots, knots[1:]):
                if x <= b: return x + da + (db - da) * (x - a) / (b - a), y
            return x + knots[-1][1], y
        return s.map(rule)
    def descend(s, depth):
        """Carry the last foot on the baseline down to depth at the weight of its own stroke.
        An upright runs on; a diagonal turns down with a mitred bend."""
        r = Shape(); r.c = [list(c) for c in clean(s).c]
        feet = [(max(c[i][-2], c[i + 1][-2]), c, i) for c in r.c for i in range(len(c) - 1)
                if len(c[i + 1]) == 2 and max(abs(c[i][-1]), abs(c[i + 1][-1])) < .01]
        _, c, i = max(feet, key=lambda f: f[0])
        ends = [g[-2:] for g in c]; n = len(ends)
        forward = ends[i][0] > ends[i + 1][0]
        right, left = (ends[i][0], ends[i + 1][0]) if forward else (ends[i + 1][0], ends[i][0])
        x, y = ends[(i + 2) % n] if forward else ends[i - 1]
        slope = (x - left) / y
        inner = left if abs(slope) < .01 else right - round((right - left) / math.hypot(1, slope))
        low = 0 if inner == left else (inner - left) / slope
        turn = [(right, 0), (right, depth), (inner, depth), (inner, low)]
        turn = turn if forward else turn[::-1]
        if len(c[i]) == 6: turn.insert(0, c[i])
        c[i:i + 2] = turn
        return r
    def __add__(s, o): r = Shape(); r.c = s.c + o.c; return r
    # --- output
    def path(s):
        p = pathops.Path(); n = p.getPen()
        for c in s.c:
            n.moveTo(c[0])
            for g in c[1:]: n.lineTo(g) if len(g) == 2 else n.curveTo(g[:2], g[2:4], g[4:])
            n.closePath()
        return p
    def _op(s, o, kind):
        a, b = clean(s).path(), clean(o).path(); return from_path(pathops.op(a, b, kind))
    def cut(s, o): return s._op(o, pathops.PathOp.DIFFERENCE)
    def join(s, o): return s._op(o, pathops.PathOp.UNION)
    def meet(s, o): return s._op(o, pathops.PathOp.INTERSECTION)

def inset(points, t):
    """The corners of a clockwise polygon after every side has moved in by t."""
    sides = []
    for (x, y), (X, Y) in zip(points, points[1:]+points[:1]):
        u, v = (X-x)/math.dist((x, y), (X, Y)), (Y-y)/math.dist((x, y), (X, Y))
        sides.append((x+t*v, y-t*u, u, v))
    corners = []
    for (x, y, u, v), (X, Y, U, V) in zip(sides[-1:]+sides, sides):
        k = ((X-x)*V-(Y-y)*U)/(u*V-v*U)
        corners.append((round(x+k*u), round(y+k*v)))
    return corners

def hollow(points, t):
    """An outlined sign of one even stroke, drawn within the given corners."""
    return Shape().poly(*(n for q in points for n in q)).cut(
        Shape().poly(*(n for q in inset(points, t) for n in q)))

def fit(s, left, base, right, top):
    x, y, r, t = s.path().bounds
    return s.move(-x, -y).scale((right-left)/(r-x), (top-base)/(t-y)).move(left, base)

def from_path(p):
    r = Shape()
    for v, a in p.segments:
        if v == 'moveTo': r.c.append([tuple(a[0])])
        elif v == 'lineTo': r.c[-1].append(tuple(a[0]))
        elif v == 'curveTo': r.c[-1].append(tuple(x for q in a for x in q))
        elif v == 'qCurveTo':
            pts = list(a)
            while len(pts) > 2:
                m = ((pts[0][0] + pts[1][0]) / 2, (pts[0][1] + pts[1][1]) / 2); r.c[-1].append(_q(r.at, pts[0], m)); pts = pts[1:]
            r.c[-1].append(_q(r.at, *pts))
    return r
def _q(p, c, q): return (p[0] + 2 / 3 * (c[0] - p[0]), p[1] + 2 / 3 * (c[1] - p[1]), q[0] + 2 / 3 * (c[0] - q[0]), q[1] + 2 / 3 * (c[1] - q[1]), *q)

def extrema(s):
    """Puts a point at every horizontal and vertical turn."""
    r = Shape()
    for c in s.c:
        n = [c[0]]; p = c[0]
        for g in c[1:]:
            if len(g) == 2: n.append(g); p = g; continue
            q = [p, g[:2], g[2:4], g[4:]]; ts = set()
            for i in (0, 1):
                a, b, d, e = (v[i] for v in q)
                A = -a + 3 * b - 3 * d + e; B = 2 * (a - 2 * b + d); D = b - a
                roots = solveQuadratic(A, B, D) if abs(A) > 1e-9 else ([-D / B] if abs(B) > 1e-9 else [])
                ts |= {round(t, 4) for t in roots if .02 < t < .98}
            for t in splitCubicAtT(*q, *sorted(ts)) if ts else [q]: n.append((*t[1], *t[2], *t[3]))
            p = g[4:]
        r.c.append(n)
    return r

def area(c):
    a = 0; p = c[0]
    for g in c[1:] + [c[0]]:
        pts = [p, g] if len(g) == 2 else [p, g[:2], g[2:4], g[4:]]
        if len(pts) == 4:
            (x0, y0), (x1, y1), (x2, y2), (x3, y3) = pts
            a += (x0 * (6 * y1 + 3 * y2 + y3) + 3 * x1 * (-2 * y0 + y2 + y3) + 3 * x2 * (-y0 - y1 + 2 * y3) + x3 * (-y0 - 3 * y1 - 6 * y2)) / 20
        else: a += (p[0] * g[1] - g[0] * p[1]) / 2
        p = g[-2:]
    return a

def clean(s):
    """Overlaps removed, outer contours one way and holes the other."""
    p = s.path(); p.simplify(fix_winding=True, keep_starting_points=False); return from_path(p)

def tidy(s):
    """Rounds, drops doubled points and points in the middle of straight lines."""
    r = Shape()
    for c in s.c:
        n = [tuple(round(v) for v in g) for g in c]
        out = [n[0]]
        for g in n[1:]:
            p = out[-1][-2:]
            if g[-2:] == p and (len(g) == 2 or max(abs(g[0] - p[0]), abs(g[1] - p[1]), abs(g[2] - p[0]), abs(g[3] - p[1])) < 3): continue
            if len(g) == 6 and max(abs(g[4] - p[0]), abs(g[5] - p[1])) <= 2: g = g[4:]
            out.append(g)
        while len(out) > 2 and len(out[-1]) == 2 and out[-1] == out[0]: out.pop()
        i = 1
        while i < len(out) - 1:
            a, b, d = out[i - 1][-2:], out[i], out[i + 1]
            if len(b) == 2 and len(d) == 2 and abs((b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0])) <= .6 * math.dist(a, d): out.pop(i); continue
            i += 1
        if len(out) > 2: r.c.append(out)
    return r

def contours(shape):
    """Return directed segments with an explicit closing edge, clockwise outside."""
    s = tidy(extrema(clean(shape)))
    reverse = max((area(c) for c in s.c), key=abs, default=0) > 0
    for c in s.c:
        p = c[0]
        edges = []
        for g in c[1:]:
            edges.append((p, g) if len(g) == 2 else (p, g[:2], g[2:4], g[4:]))
            p = g[-2:]
        if p != c[0]:
            edges.append((p, c[0]))
        if reverse:
            edges = [e[::-1] for e in reversed(edges)]
        yield edges

def rotations(a, pool):
    """Boolean operations can reorder paths and change the first point."""
    kinds = list(map(len, a))
    for index, candidate in enumerate(pool):
        if len(candidate) != len(a):
            continue
        for i in range(len(a)):
            b = candidate[i:] + candidate[:i]
            if list(map(len, b)) != kinds:
                continue
            cost = sum((x - u)**2 + (y - v)**2 for e, f in zip(a, b)
                       for (x, y), (u, v) in zip(e, f))
            yield cost, index, b

def glyph_pair(regular, bold):
    """Convert corresponding cubics together so both drawings get the same knots."""
    pens = TTGlyphPen(None), TTGlyphPen(None)
    pool = list(contours(bold))
    for a in contours(regular):
        _, index, b = min(rotations(a, pool))
        pool.pop(index)
        for pen, path in zip(pens, (a, b)):
            pen.moveTo(path[0][0])
        for pair in zip(a, b):
            if len(pair[0]) == 2:
                for pen, line in zip(pens, pair):
                    pen.lineTo(line[-1])
            else:
                for pen, curve in zip(pens, curves_to_quadratic(pair, [.45, .45])):
                    pen.qCurveTo(*curve[1:])
        for pen in pens:
            pen.closePath()
    assert not pool, 'extra Bold contour'
    r, b = [pen.glyph() for pen in pens]
    assert r.endPtsOfContours == b.endPtsOfContours and r.flags == b.flags
    return r, b


def assemble(pairs, *parts):
    """Build matching composites from (glyph name, x, y) placements."""
    def composite():
        out = TTGlyphPen(pairs)
        for name, x, y in parts:
            assert name in pairs, name
            out.addComponent(name, (1, 0, 0, 1, x, y))
        # Keep translations fractional on screen, like the unhinted outlines.
        return out.glyph(componentFlags=0)
    return composite(), composite()
