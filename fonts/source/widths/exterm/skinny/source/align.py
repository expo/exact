"""Matching outlines for two drawings whose pieces do not quite correspond.

Joining shapes can leave a side in one piece in one weight and in two in the other.
pair.py wants the same pieces; where they differ, the pieces that belong together are
found here and the longer ones divided.
"""
from itertools import permutations
from math import hypot, inf

import pair
from pen import heading, length, split

MOST = 5                                # pieces that may stand against a single one
EXTRA = 24.                             # price of each further piece, in units
BEND = 34.                              # price of a line against a curve


def curve(seg):
    """The same piece as a cubic."""
    if len(seg) == 4:
        return seg
    if len(seg) == 2:
        a = b = None
        (x, y), (X, Y) = seg
        a, b = (x + (X - x) / 3, y + (Y - y) / 3), (x + (X - x) * 2 / 3, y + (Y - y) * 2 / 3)
    else:
        p, c, q = seg
        a, b = (tuple(e + (m - e) * 2 / 3 for e, m in zip(end, c)) for end in (p, q))
    return seg[0], a, b, seg[-1]


def divide(seg, shares):
    out, rest, left = [], seg, float(sum(shares))
    for share in shares[:-1]:
        t = share / left
        left -= share
        if len(rest) == 2:
            m = tuple(p + (q - p) * t for p, q in zip(*rest))
            first, rest = (rest[0], m), (m, rest[1])
        else:
            first, rest = split(rest, t)
        out.append(first)
    return out + [rest]


def frame(contour):
    points = [p for s in contour for p in (s[0], s[-1])]
    low = tuple(min(p[i] for p in points) for i in (0, 1))
    return low, tuple(max(1., max(p[i] for p in points) - low[i]) for i in (0, 1))


def ends(seg, low, size, scale):
    a, b = (tuple((q[i] - low[i]) / size[i] * scale[i] for i in (0, 1)) for q in (seg[0], seg[-1]))
    return (*a, *b, *heading(seg[0], seg[1]), *heading(seg[-2], seg[-1]), len(seg))


def gap(p, q):
    """How badly two pieces fit, from their ends and the directions there."""
    far = hypot(p[0] - q[0], p[1] - q[1]) + hypot(p[2] - q[2], p[3] - q[3])
    turned = 2 - p[4] * q[4] - p[5] * q[5] - p[6] * q[6] - p[7] * q[7]
    return far / 2 + 30 * turned + (BEND if p[8] != q[8] else 0)


def align(a, b):
    """Two contours cut into the same number of pieces in the same places."""
    (la, sa), (lb, sb) = frame(a), frame(b)
    scale = tuple((p + q) / 2 for p, q in zip(sa, sb))
    ea = [ends(s, la, sa, scale) for s in a]
    eb = [ends(s, lb, sb, scale) for s in b]
    n, m = len(a), len(b)
    wide, tall = [length(s) for s in a], [length(s) for s in b]
    steps = [(1, 1)] + [(1, k) for k in range(2, MOST + 1)] + [(k, 1) for k in range(2, MOST + 1)]
    prices = {}

    def pieces(i, j, di, dj):
        p = [a[i + x] for x in range(di)]
        q = [b[(j + x) % m] for x in range(dj)]
        if di < dj:
            p = divide(p[0], [tall[(j + x) % m] for x in range(dj)])
        elif dj < di:
            q = divide(q[0], [wide[i + x] for x in range(di)])
        return p, q

    def price(i, j, di, dj):
        key = i, j % m, di, dj
        if key not in prices:
            p, q = pieces(*key)
            prices[key] = (sum(gap(ends(s, la, sa, scale), ends(t, lb, sb, scale)) for s, t in zip(p, q))
                           + EXTRA * (max(di, dj) - 1))
        return prices[key]

    best = None
    for start in sorted(range(m), key=lambda j: gap(ea[0], eb[j])):
        limit = best[0] if best else inf
        cost, back = {(0, 0): 0.}, {}
        for i in range(n):
            for j in range(m):
                here = cost.get((i, j), inf)
                if here >= limit:
                    continue
                for di, dj in steps:
                    to = i + di, j + dj
                    if to[0] > n or to[1] > m:
                        continue
                    total = here + price(i, j + start, di, dj)
                    if total < min(limit, cost.get(to, inf)):
                        cost[to], back[to] = total, (i, j)
        if (n, m) in cost:
            best = cost[n, m], start, back
    _, start, back = best
    p, q, at = [], [], (n, m)
    while at != (0, 0):
        i, j = back[at]
        s, t = pieces(i, (j + start) % m, at[0] - i, at[1] - j)
        p, q, at = s + p, t + q, (i, j)
    return p, q


def area(contour):
    points = [q for s in contour for q in curve(s)[:3]]
    return sum(p[0] * q[1] - q[0] * p[1] for p, q in zip(points, points[1:] + points[:1])) / 2


def partners(a, b):
    """The contours of b in the order of a."""
    if len(a) != len(b):
        raise ValueError(f"{len(a)} and {len(b)} contours")

    def far(p, q):
        (lp, sp), (lq, sq) = frame(p), frame(q)
        off = sum(abs(lp[i] - lq[i]) + abs(lp[i] + sp[i] - lq[i] - sq[i]) for i in (0, 1))
        return off + (1e5 if (area(p) > 0) != (area(q) > 0) else 0)

    table = [[far(p, q) for q in b] for p in a]
    order = min(permutations(range(len(b))), key=lambda o: sum(table[i][j] for i, j in enumerate(o)))
    return [b[j] for j in order]


def match(regular, bold):
    a, b = pair.contours(regular), pair.contours(bold)
    done = [], []
    for p, q in zip(a, partners(a, b)):
        p, q = align(p, q)
        for i, (s, t) in enumerate(zip(p, q)):
            if len(s) != len(t):
                p[i], q[i] = curve(s), curve(t)
        done[0].append(p)
        done[1].append(q)
    return done


def monotone(seg):
    """A piece whose controls do not pass its ends, however it was rounded."""
    return [seg[0]] + [tuple(sorted((p, c, q))[1] for p, c, q in zip(seg[0], m,
                                                                     seg[-1])) for m in seg[1:-1]] + [seg[-1]]


def outlines(regular, bold):
    """The TrueType glyphs of both weights."""
    if not list(regular):
        return pair.glyph([]), pair.glyph([])
    try:
        matched = pair.match(regular, bold)
    except ValueError:
        matched = match(regular, bold)
    done = [], []
    for a, b in zip(*matched):
        loops = [[(pair.integer(c[0][0]), True)] for c in (a, b)]
        for s, t in zip(a, b):
            if len(s) == 2:
                for loop, seg in zip(loops, (s, t)):
                    loop.append((pair.integer(seg[1]), True))
                continue
            try:
                steps = pair.quads((s, t))
            except ValueError:          # a turn that only one weight has, too slight to see
                steps = pair.quads((monotone(s), monotone(t)))
            for loop, step in zip(loops, steps):
                for control, end in step:
                    loop.extend([(pair.integer(control), False), (pair.integer(end), True)])
        for loop in loops:
            loop.pop()
        pair.simplify(loops)
        if not loops[0][0][1]:
            loops = [loop[1:] + loop[:1] for loop in loops]
        for d, loop in zip(done, loops):
            d.append(loop)
    return pair.glyph(done[0]), pair.glyph(done[1])
