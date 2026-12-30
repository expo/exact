"""Strokes for the later characters.

ink.py draws a shape by its outline. Here a stroke is given by its middle: a node has a
place, a direction and a weight, and the tension between two nodes says how square the
turn is. Both weights use the same nodes, so their outlines correspond. The corners are
left sharp; soften() rounds them when the parts are joined.
"""
from math import atan2, cos, degrees, hypot, radians, sin, tan

from fontTools.misc.bezierTools import splitCubicAtT, splitQuadraticAtT

from ink import box, flip, join, path, poly
from pair import contours
import pathops as po

DIRECTIONS = {"r": 0, "u": 90, "l": 180, "d": 270}
TURN = .74, .75                         # the usual tension along and up, as on o
INNER = .045                            # the inner side of a turn is a little squarer


def unit(direction):
    a = radians(DIRECTIONS.get(direction, direction))
    return round(cos(a), 9), round(sin(a), 9)


def cross(a, b):
    return a[0] * b[1] - a[1] * b[0]


def bend(p, d, q, e, tension):
    """The controls of a curve that leaves p along d and reaches q along e."""
    s = q[0] - p[0], q[1] - p[1]
    den = cross(d, e)
    a = b = hypot(*s)
    if abs(den) > 1e-6:
        x, y = cross(s, e) / den, cross(s, d) / den
        y = (q[0] - p[0] - d[0] * x) * e[0] + (q[1] - p[1] - d[1] * x) * e[1]
        if x > 0 and y > 0:
            a, b = x, y
    a, b = a * tension[0], b * tension[1]
    return p[0] + d[0] * a, p[1] + d[1] * a, q[0] - e[0] * b, q[1] - e[1] * b


def stroke(*items, v, h, cap="bb", inner=INNER):
    """stroke((x, y, direction[, weight]), tension, (x, y, direction), ...)

    Without a tension the piece is straight. v and h are the weights of an upright and of
    a level stroke. The cap is b for square to the stroke, h for cut level, v for cut upright.
    """
    nodes, tensions = [], []
    for item in items:
        if len(item) > 2:
            nodes.append(item)
            tensions.append(None)
        else:
            tensions[-1] = item
    ways = [unit(n[2]) for n in nodes]
    weights = [n[3] if len(n) > 3 else h + (v - h) * d[1] ** 2 for n, d in zip(nodes, ways)]
    sides = []
    for hand in (1, -1):
        def edge(i, d=None):
            d = d or ways[i]
            s = hand * weights[i] / 2
            return nodes[i][0] - d[1] * s, nodes[i][1] + d[0] * s
        first = None
        steps = []
        for i in range(len(nodes) - 1):
            d = e = None
            if tensions[i] is None:
                x, y = nodes[i + 1][0] - nodes[i][0], nodes[i + 1][1] - nodes[i][1]
                d = e = x / hypot(x, y), y / hypot(x, y)
            p, q = edge(i, d), edge(i + 1, e)
            for k, node, at, way in ((0, 0, p, d), (len(nodes) - 2, 1, q, d)):
                if way and k == i and cap[node] != "b":
                    axis = 1 if cap[node] == "h" else 0
                    want = nodes[0 if node == 0 else -1][axis]
                    t = (want - at[axis]) / way[axis]
                    at = at[0] + way[0] * t, at[1] + way[1] * t
                    p, q = (at, q) if node == 0 else (p, at)
            if first is None:
                first = p
            elif hypot(p[0] - steps[-1][-2], p[1] - steps[-1][-1]) > .01:
                steps.append(p)
            if tensions[i] is None:
                steps.append(q)
            else:
                t = tensions[i]
                if cross(ways[i], ways[i + 1]) * hand > 1e-6:
                    t = tuple(min(.97, k + inner) for k in t)
                steps.append((*bend(p, ways[i], q, ways[i + 1], t), *q))
        sides.append((first, steps))
    (first, there), (last, back) = sides
    ends = [last] + [s[-2:] for s in back]
    home = []
    for i in range(len(back) - 1, -1, -1):
        s = back[i]
        home.append(ends[i] if len(s) == 2 else (*s[2:4], *s[:2], *ends[i]))
    return path(first, *there, ends[-1], *home)


def bar(y, x0, x1, weight):
    """A level stroke, y in its middle."""
    return box(x0, y - weight / 2, x1, y + weight / 2, r=0)


def stem(x, y0, y1, weight):
    """An upright, x in its middle."""
    return box(x - weight / 2, y0, x + weight / 2, y1, r=0)


def line(x0, y0, x1, y1, weight, cap="bb"):
    d = degrees(atan2(y1 - y0, x1 - x0))
    return stroke((x0, y0, d, weight), (x1, y1, d, weight), v=weight, h=weight, cap=cap)


def zigzag(*points, weight, cap="bb"):
    """A line with sharp corners."""
    sides = []
    for hand in (1, -1):
        edges = []
        for (x, y), (X, Y) in zip(points, points[1:]):
            d = (X - x) / hypot(X - x, Y - y), (Y - y) / hypot(X - x, Y - y)
            s = hand * weight / 2
            edges.append([(x - d[1] * s, y + d[0] * s), (X - d[1] * s, Y + d[0] * s), d])
        for k, want in ((0, points[0]), (-1, points[-1])):
            if cap[k] != "b":
                axis = 1 if cap[k] == "h" else 0
                p, d = edges[k][0], edges[k][2]
                t = (want[axis] - p[axis]) / d[axis]
                edges[k][0 if k == 0 else 1] = p[0] + d[0] * t, p[1] + d[1] * t
        side = [edges[0][0]]
        for (p, _, d), (q, _, e) in zip(edges, edges[1:]):
            t = cross((q[0] - p[0], q[1] - p[1]), e) / cross(d, e)
            side.append((p[0] + d[0] * t, p[1] + d[1] * t))
        sides.append(side + [edges[-1][1]])
    return poly(*sides[0], *reversed(sides[1]), r=0)


def clip(drawing, x0=-900, y0=-900, x1=1300, y1=1900):
    """What lies inside a box."""
    return po.op(drawing, box(x0, y0, x1, y1, r=0), po.PathOp.INTERSECTION, clockwise=True)


def both(half, x=215):
    """A half and its mirror image."""
    half = clip(half, x1=x)
    return join(half, flip(half, x))


def stretch(drawing, kx, ky=None, x=215, y=0):
    """Resize about a point. Only for signs that are drawn to be resized."""
    ky = kx if ky is None else ky
    return drawing.transform(kx, 0, 0, ky, x - x * kx, y - y * ky)


def fit(drawing, x0, y0, x1, y1):
    """The drawing in another box."""
    a, b, c, d = drawing.bounds
    kx, ky = (x1 - x0) / (c - a), (y1 - y0) / (d - b)
    return drawing.transform(kx, 0, 0, ky, x0 - a * kx, y0 - b * ky)


def portion(drawing, wanted):
    """The contours whose bounds (x0, y0, x1, y1) are wanted."""
    out = po.Path()
    for contour in drawing.contours:
        if wanted(*contour.bounds):
            out.addPath(contour)
    return out


# ---- Corners ----

def split(seg, t):
    return (splitCubicAtT if len(seg) == 4 else splitQuadraticAtT)(*seg, t)


def length(seg):
    if len(seg) == 2:
        return hypot(seg[1][0] - seg[0][0], seg[1][1] - seg[0][1])
    n = 12
    total, at = 0, seg[0]
    for i in range(1, n + 1):
        p = split(seg, i / n)[0][-1] if i < n else seg[-1]
        total, at = total + hypot(p[0] - at[0], p[1] - at[1]), p
    return total


def shorten(seg, d, end):
    """Takes the length d off the end, or off the start."""
    share = d / length(seg)
    if len(seg) == 2:
        (x, y), (X, Y) = seg
        if end:
            return seg[0], (X + (x - X) * share, Y + (y - Y) * share)
        return (x + (X - x) * share, y + (Y - y) * share), seg[1]
    low, high = 0., 1.
    for _ in range(18):                 # find the place by halving
        t = (low + high) / 2
        off = length(split(seg, t)[1 if end else 0])
        if (off > d) == end:
            low = t
        else:
            high = t
    return split(seg, t)[0 if end else 1]


def heading(p, q):
    n = hypot(q[0] - p[0], q[1] - p[1]) or 1
    return (q[0] - p[0]) / n, (q[1] - p[1]) / n


def soften(drawing, radius=10):
    """Rounds every outer corner as poly() does, and leaves the inner ones sharp."""
    out = po.Path()
    for c in contours(drawing):
        n = len(c)
        setback = []
        for a, b in zip(c[-1:] + c[:-1], c):
            u, v = heading(a[-2], a[-1]), heading(b[0], b[1])
            angle = degrees(atan2(cross(u, v), u[0] * v[0] + u[1] * v[1]))
            d = 0
            if angle < -20:
                d = radius * min(1.35, max(.5, tan(radians(min(-angle, 150)) / 2) ** .6))
                d = min(d, .42 * length(a), .42 * length(b))
            setback.append(d)
        segs = []
        for i, s in enumerate(c):
            if setback[i]:
                s = shorten(s, setback[i], False)
            if setback[(i + 1) % n]:
                s = shorten(s, setback[(i + 1) % n], True)
            segs.append(s)
        out.moveTo(*segs[0][0])
        for i, s in enumerate(segs):
            {2: out.lineTo, 3: out.quadTo, 4: out.cubicTo}[len(s)](*(v for p in s[1:] for v in p))
            after = segs[(i + 1) % n]
            if setback[(i + 1) % n]:
                p, q = s[-1], after[0]
                u, v = heading(s[-2], p), heading(q, after[1])
                t = cross((q[0] - p[0], q[1] - p[1]), v) / cross(u, v)
                out.quadTo(p[0] + u[0] * t, p[1] + u[1] * t, *q)
        out.close()
    return out


class Sheet(dict):
    """The drawings of one weight by character, or by name if they have no code.

    What is put in is joined and softened. A composed letter is a list of (part, x, y).
    """

    def __init__(self, bold, approved):
        super().__init__(approved)
        self.bold = bold
        self.approved = set(approved)
        self.composed = {}

    def w(self, regular, bold):
        return bold if self.bold else regular

    def __setitem__(self, key, drawing):
        assert key not in self, key
        drawing = po.Path(drawing)
        drawing.simplify(fix_winding=True, clockwise=True)      # a stroke may run over itself
        super().__setitem__(key, soften(drawing))

    def exact(self, key, drawing):
        """Keeps a drawing with its corners."""
        assert key not in self, key
        super().__setitem__(key, drawing)

    def compose(self, key, *parts):
        """Parts are names, or (name, x) or (name, x, y) with the distance they move."""
        assert key not in self, key
        parts = [(p, 0, 0) if isinstance(p, str) else (*p, 0)[:3] for p in parts]
        self.composed[key] = [(p, round(x), round(y)) for p, x, y in parts]
        whole = po.Path()
        for p, x, y in self.composed[key]:
            whole.addPath(self[p].transform(1, 0, 0, 1, x, y))
        super().__setitem__(key, whole)
