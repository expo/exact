"""Contours for Extra, as nodes with tangents.

A contour is a list of nodes, drawn by hand in font units:
    (x, y)             a corner, straight lines on both sides
    (x, y, a)          a smooth point whose tangent runs in direction a (degrees)
    (x, y, a, b)       a corner with tangent a arriving and b leaving (None = straight)
Between two nodes a float k, or a pair (k0, k1), sets how far the handles reach
toward the meeting point of the two tangents (0.5523 is a circle, more is squarer).
Smooth points between two curves are harmonised: they slide along their own tangent
until the curvature is equal on both sides, so extremes stay extreme and nothing lumps.
"""
from math import atan2, cos, degrees, hypot, radians, sin, sqrt

K = .56


def _dir(a):
    return cos(radians(a)), sin(radians(a))


def _isk(n):
    return isinstance(n, (int, float)) or (len(n) == 2 and .2 <= n[0] <= 1.6 and .2 <= n[1] <= 1.6)


def _parse(nodes):
    pts, ks = [], []
    for n in nodes:
        if isinstance(n, (int, float)):
            ks[-1] = (n, n)
        elif _isk(n):
            ks[-1] = n
        else:
            if len(n) == 2:
                p = (n[0], n[1], None, None, False)
            elif len(n) == 3:
                p = (n[0], n[1], n[2], n[2], True)
            else:
                p = (n[0], n[1], n[2], n[3], False)
            pts.append(p)
            ks.append((K, K))
    return pts, ks


def _seg(A, B, k):
    """Return ('l', B) or ('c', c1, c2, B)."""
    ax, ay, bx, by = A[0], A[1], B[0], B[1]
    da, db = A[3], B[2]
    if da is None and db is None:
        return ["l", (bx, by)]
    chord = degrees(atan2(by - ay, bx - ax))
    off = [abs((t - chord + 180) % 360 - 180) for t in (da, db) if t is not None]
    if max(off) < 0.6:
        return ["l", (bx, by)]
    if da is None or db is None:
        # one free end: a single-sided curve, its free handle aimed at the other handle
        L = hypot(bx - ax, by - ay)
        if da is None:
            u = _dir(db); c2 = (bx - u[0] * L * k[1] * .75, by - u[1] * L * k[1] * .75)
            c1 = (ax + (c2[0] - ax) * k[0], ay + (c2[1] - ay) * k[0])
        else:
            u = _dir(da); c1 = (ax + u[0] * L * k[0] * .75, ay + u[1] * L * k[0] * .75)
            c2 = (bx + (c1[0] - bx) * k[1], by + (c1[1] - by) * k[1])
        return ["c", c1, c2, (bx, by)]
    u, v = _dir(da), _dir(db)
    det = u[0] * -v[1] + v[0] * u[1]
    ok = False
    if abs(det) > 1e-3:
        dx, dy = bx - ax, by - ay
        s = (dx * -v[1] + v[0] * dy) / det      # distance forward from A
        t = (u[1] * dx - u[0] * dy) / det       # distance back from B
        ok = s > 0 and t > 0
    if not ok:                                  # an S: handles by chord length
        L = hypot(bx - ax, by - ay) * 0.62
        s = t = L
    return ["c", (ax + u[0] * s * k[0], ay + u[1] * s * k[0]),
            (bx - v[0] * t * k[1], by - v[1] * t * k[1]), (bx, by)]


def _h(p, q, r):
    """distance of r from the line p-q"""
    L = hypot(q[0] - p[0], q[1] - p[1]) or 1
    return abs((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])) / L


def contour(nodes):
    """-> (start, [segments]) with cubic segments, harmonised."""
    pts, ks = _parse(nodes)
    n = len(pts)
    segs = [_seg(pts[i], pts[(i + 1) % n], ks[i]) for i in range(n)]
    for _ in range(12):
        for i in range(n):                      # node i sits between segs[i-1] and segs[i]
            if not pts[i][4]:
                continue
            a, b = segs[i - 1], segs[i]
            if a[0] != "c" or b[0] != "c":
                continue
            c0, c1, c2, c3 = a[1], a[2], b[1], b[2]
            h1, h2 = _h(c1, c2, c0), _h(c1, c2, c3)
            if h1 < 1e-6 or h2 < 1e-6:
                continue
            r = sqrt(h1) / (sqrt(h1) + sqrt(h2))
            a[3] = (c1[0] + (c2[0] - c1[0]) * r, c1[1] + (c2[1] - c1[1]) * r)
    start = segs[-1][-1]
    return start, segs


def draw(contours, pen):
    for c in contours:
        start, segs = c if isinstance(c, tuple) else orient(c)
        pen.moveTo(start)
        for s in segs[:-1]:
            (pen.lineTo if s[0] == "l" else pen.curveTo)(*s[1:])
        if segs[-1][0] == "c":
            pen.curveTo(*segs[-1][1:])
        pen.closePath()


# --- moving node lists about -------------------------------------------------
def _map(nodes, f, g):
    out = type(nodes)()
    for n in nodes:
        if _isk(n):
            out.append(n)
        else:
            out.append(tuple(f(n[0], n[1])) + tuple(None if a is None else g(a) for a in n[2:]))
    return out


def shift(c, dx=0, dy=0):
    return _map(c, lambda x, y: (x + dx, y + dy), lambda a: a)


def turn(c, cx, cy):
    """half a turn about (cx, cy)"""
    return _map(c, lambda x, y: (2 * cx - x, 2 * cy - y), lambda a: a + 180)


def scale(c, k):
    """about the origin"""
    return _map(c, lambda x, y: (x * k, y * k), lambda a: a)


def flip(c, cx):
    """mirror left-right about x = cx"""
    return _map(c, lambda x, y: (2 * cx - x, y), lambda a: 180 - a)


def box(x0, y0, x1, y1):
    return [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]


class Hole(list):
    """a white: drawn in the opposite direction whatever order its nodes are in"""


def area(c):
    start, segs = c
    pts = [start]
    for s in segs:
        pts += s[1:]
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1])) / 2


def _reverse(c):
    start, segs = c
    pts = [start] + [s[-1] for s in segs]
    out = []
    for i in range(len(segs) - 1, -1, -1):
        s = segs[i]
        out.append(["l", pts[i]] if s[0] == "l" else ["c", s[2], s[1], pts[i]])
    return start, out


def orient(nodes):
    c = contour(nodes)
    want = 1 if isinstance(nodes, Hole) else -1
    return c if area(c) * want > 0 else _reverse(c)
