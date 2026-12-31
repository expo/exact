"""Turns the two drawings of a character into outlines that match point for point.

The weights are drawn apart, so a corner or a bend can be one piece of path in one of
them and two in the other. align() finds the pieces that belong together and divides
the longer ones; write() then gives both the same number of quadratic arcs.
"""
import math
from itertools import permutations

import numpy as np
from fontTools.pens.ttGlyphPen import TTGlyphPen

import pen
from build import MID, controls, error, polish, put

MOST = 5                        # pieces that may stand against a single one
SKIP = 24.                      # price of each extra piece, in units
BEND = 34.                      # price of a line that must stand against a curve


def cubic(seg):
    """The same piece, written as a curve."""
    if len(seg) == 4:
        return seg
    a, b = seg
    return a, a + (b - a) / 3, a + (b - a) * 2 / 3, b


def heading(p, q):
    x, y = q[0] - p[0], q[1] - p[1]
    size = math.hypot(x, y) or 1.
    return x / size, y / size


def divide(seg, shares):
    """Cuts a piece in proportion to the shares."""
    out, rest, left = [], seg, float(sum(shares))
    for share in shares[:-1]:
        t = share / left
        left -= share
        if len(rest) == 2:
            m = rest[0] + (rest[1] - rest[0]) * t
            a, rest = (rest[0], m), (m, rest[1])
        else:
            a, rest = pen.split(rest, t)
        out.append(a)
    return out + [rest]


def frame(contour):
    p = np.concatenate([pen.bez(cubic(s), np.linspace(0, 1, 8)) for s in contour])
    lo, hi = p.min(0), p.max(0)
    return lo, np.maximum(hi - lo, 1.)


def ends(seg, lo, size, scale):
    """Where a piece begins and ends in its frame, how it is headed there, and its kind."""
    a, b = ((q - lo) / size * scale for q in (seg[0], seg[-1]))
    return (*map(float, a), *map(float, b), *heading(seg[0], seg[1]), *heading(seg[-2], seg[-1]), len(seg))


def gap(p, q):
    """How badly two pieces fit, from their ends and the directions there."""
    far = math.hypot(p[0] - q[0], p[1] - q[1]) + math.hypot(p[2] - q[2], p[3] - q[3])
    bend = 2 - p[4] * q[4] - p[5] * q[5] - p[6] * q[6] - p[7] * q[7]
    return far / 2 + 30. * bend + (BEND if p[8] != q[8] else 0.)


def straight(a, b, ea, eb):
    """The best turn when both contours have the same kinds of pieces."""
    kinds = [len(s) for s in a]
    n = len(a)
    best = None
    for turn in range(n):
        if [len(s) for s in b[turn:] + b[:turn]] != kinds:
            continue
        cost = sum(gap(p, q) for p, q in zip(ea, eb[turn:] + eb[:turn])) / n
        if best is None or cost < best[0]:
            best = cost, b[turn:] + b[:turn]
    return best


MATCHED = {}


def align(a, b):
    """Two contours, with the same number of pieces in the same places."""
    key = tuple(tuple(round(float(v), 1) for s in c for q in s for v in q) for c in (a, b))
    if key not in MATCHED:
        MATCHED[key] = search(a, b)
    return MATCHED[key]


def search(a, b):
    (la, sa), (lb, sb) = frame(a), frame(b)
    scale = (sa + sb) / 2
    ea = [ends(s, la, sa, scale) for s in a]
    eb = [ends(s, lb, sb, scale) for s in b]
    if len(a) == len(b):
        found = straight(a, b, ea, eb)
        if found and found[0] < 60.:
            return a, found[1]
    steps = [(1, 1)] + [(1, k) for k in range(2, MOST + 1)] + [(k, 1) for k in range(2, MOST + 1)]
    n, m = len(a), len(b)
    wide, tall = [float(pen.seglen(s)) for s in a], [float(pen.seglen(s)) for s in b]
    parts = {}

    def pieces(i, j, di, dj):
        """The di pieces of a from i, against the dj pieces of b from j."""
        p = [a[i + x] for x in range(di)]
        q = [b[(j + x) % m] for x in range(dj)]
        if di < dj:
            p = divide(p[0], [tall[(j + x) % m] for x in range(dj)])
        elif dj < di:
            q = divide(q[0], [wide[i + x] for x in range(di)])
        return p, q

    def price(i, j, di, dj):
        key = i, j % m, di, dj
        if key not in parts:
            if di == dj:
                parts[key] = gap(ea[i], eb[j % m])
            else:
                p, q = pieces(*key)
                p = [ends(s, la, sa, scale) for s in p] if di < dj else ea[i:i + di]
                q = [ends(s, lb, sb, scale) for s in q] if dj < di else [eb[(j + x) % m] for x in range(dj)]
                parts[key] = sum(map(gap, p, q)) + SKIP * (max(di, dj) - 1)
        return parts[key]

    best = None
    for turn in sorted(range(m), key=lambda j: gap(ea[0], eb[j])):
        limit = best[0] if best else math.inf
        cost, back = {(0, 0): 0.}, {}
        for i in range(n):
            for j in range(m):
                c = cost.get((i, j), math.inf)
                if c >= limit:
                    continue
                for di, dj in steps:
                    to = i + di, j + dj
                    if to[0] > n or to[1] > m:
                        continue
                    total = c + price(i, j + turn, di, dj)
                    if total < min(limit, cost.get(to, math.inf)):
                        cost[to], back[to] = total, (i, j)
        if (n, m) in cost:
            best = cost[n, m], turn, back
    assert best, "no way to match these contours"
    _, turn, back = best
    p, q, at = [], [], (n, m)
    while at != (0, 0):
        i, j = back[at]
        s, t = pieces(i, (j + turn) % m, at[0] - i, at[1] - j)
        p, q, at = s + p, t + q, (i, j)
    return p, q


def partners(a, b):
    """Puts the contours of b in the order of a."""
    assert len(a) == len(b), f"{len(a)} contours against {len(b)}"

    def far(p, q):
        fp, fq = frame(p), frame(q)
        away = np.abs(fp[0] - fq[0]).sum() + np.abs(fp[0] + fp[1] - fq[0] - fq[1]).sum()
        return away + (1e5 if (pen.area(p) > 0) != (pen.area(q) > 0) else 0)

    table = [[far(p, q) for q in b] for p in a]
    n = len(a)
    if n <= 6:
        order = min(permutations(range(n)), key=lambda o: sum(table[i][j] for i, j in enumerate(o)))
    else:
        order, free = [], set(range(n))
        for row in table:
            j = min(free, key=lambda k: row[k])
            free.remove(j)
            order.append(j)
    return [b[j] for j in order]


def rate(c, n):
    """The controls of n arcs along the curve c, and how far they are from it."""
    off = controls(c, n)
    pts = [put(c[0]), *off, put(c[-1])]
    if any(a == b for a, b in zip(pts, pts[1:])):
        return None
    far, lump = error(c, [np.array(q, float) - (MID, 0) for q in pts])
    drift = 0.
    for i, j in ((0, 1), (-1, -2)):
        u, v = c[j] - c[i], np.subtract(pts[j], pts[i])
        size = np.linalg.norm(u) * np.linalg.norm(v)
        drift += max(0., abs(pen.cross(u, v)) / max(1e-6, size) - .025)
    stub = min(math.dist(p, q) for p, q in zip(pts, pts[1:]))
    return lump + .02 * n + max(0, far - 1.3) * 2 + 5 * drift + 4 * max(0, 2 - stub), off


def middle(c):
    """A control for a piece too short to follow closely."""
    a, b = put(c[0]), put(c[-1])
    near = put((c[1] + c[2]) / 2)
    at = min(((x, y) for x in range(min(a[0], b[0]), max(a[0], b[0]) + 1)
              for y in range(min(a[1], b[1]), max(a[1], b[1]) + 1) if (x, y) not in (a, b)),
             key=lambda q: math.dist(q, near), default=None)
    return at and [at]


DONE = {}


def arcs(c, d):
    """The same number of arcs for a pair of curves."""
    key = tuple(round(float(v), 2) for s in (c, d) for q in s for v in q)
    if key not in DONE:
        long = max(pen.seglen(c), pen.seglen(d))
        best = None
        for n in ((1, 2) if long < 40 else (1, 2, 3, 4, 5)):
            p, q = rate(c, n), rate(d, n)
            if p and q and (best is None or p[0] + q[0] < best[0]):
                best = p[0] + q[0], p[1], q[1]
        DONE[key] = best[1:] if best else (middle(c), middle(d))
    return DONE[key]


def spread(glyph):
    """Moves a point by a unit where it is less than two from the point beside it."""
    xy, first = glyph.coordinates, 0
    for end in glyph.endPtsOfContours:
        size = end - first + 1
        contour = [xy[i] for i in range(first, end + 1)]
        on = [glyph.flags[i] & 1 for i in range(first, end + 1)]

        def turn(i):
            u, v = (heading(contour[j % size], contour[(j + 1) % size]) for j in (i - 1, i))
            return math.degrees(math.atan2(u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]))

        def sound(i):
            a, b, c = contour[i - 1], contour[i % size], contour[(i + 1) % size]
            return math.dist(a, b) >= 2 and (on[i % size] or all(
                min(p, r) <= q <= max(p, r) for p, q, r in zip(a, b, c)))

        for i in range(size):
            if math.dist(contour[i - 1], contour[i]) >= 2:
                continue
            best = None
            for k in (i, (i - 1) % size):
                near = [j % size for j in (k - 1, k, k + 1)]
                before, home = [turn(j) for j in near], contour[k]
                for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)):
                    contour[k] = home[0] + dx, home[1] + dy
                    if all(sound(j) for j in (*near, k + 2)):
                        cost = sum(abs(turn(j) - was) for j, was in zip(near, before) if on[j])
                        if best is None or cost < best[0]:
                            best = cost, k, contour[k]
                contour[k] = home
            if best:
                contour[best[1]] = xy[first + best[1]] = best[2]
        first = end + 1


def write(pairs):
    """Two TrueType glyphs from matched contours."""
    pens = TTGlyphPen(None), TTGlyphPen(None)
    for a, b in pairs:
        a, b = pen.rev(a), pen.rev(b)
        steps = []
        for s, t in zip(a, b):
            ends = put(s[-1]), put(t[-1])
            starts = put(s[0]), put(t[0])
            still = [p == q for p, q in zip(starts, ends)]
            if all(still):
                continue
            assert not any(still), f"a piece of no length at {starts}"
            if len(s) == len(t) == 2:
                steps.append((ends, None))
                continue
            off = arcs(cubic(s), cubic(t))
            assert all(off), f"no arcs for the curve at {starts}"
            steps.append((ends, off))
        for k, p in enumerate(pens):
            first = steps[-1][0][k]
            p.moveTo(first)
            for i, (ends, off) in enumerate(steps):
                if off:
                    p.qCurveTo(*off[k], ends[k])
                elif i < len(steps) - 1:
                    p.lineTo(ends[k])
            p.closePath()
    out = []
    for p in pens:
        glyph = p.glyph()
        polish(glyph)
        spread(glyph)
        glyph.recalcBounds(None)
        out.append(glyph)
    return out


def glyphs(regular, bold, soft=None):
    """The two glyphs of a character, from its two drawings."""
    a, b = pen.finish(regular, soft), pen.finish(bold, soft)
    return write([align(p, q) for p, q in zip(a, partners(a, b))])
