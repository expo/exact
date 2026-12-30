"""Small figures. There is one set, drawn once at the height of an exponent; fractions and indices move it."""
from math import hypot

from pen import A, C, box, mirror, shift
from glyphs import CAP, O
from shared import raw

WIDE, TALL = .64, .58                                # the size of a small figure
SIDE, LEVEL = 7, 6                                   # and what its strokes gain on either side
RAISED, LOWERED = 296, -110                          # where exponents and indices stand

FIGURES = dict(zip("0123456789", "zero one two three four five six seven eight nine".split()))
UPPER = "⁰¹²³⁴⁵⁶⁷⁸⁹"
LOWER = "₀₁₂₃₄₅₆₇₈₉"
FRACTIONS = {"¼": "14", "½": "12", "¾": "34", "⅓": "13", "⅔": "23", "⅛": "18", "⅜": "38", "⅝": "58", "⅞": "78"}
LETTERS = [*UPPER, *LOWER, *FRACTIONS, *"⁺⁻⁽⁾ⁿ⁄"]
STROKE, LEAN = 70, 252                               # a fraction's stroke: how wide, and how far it leans from foot to head
AFTER = {"1": -66}                                   # from the right side of the upper figure to the foot of the stroke
BEFORE = {"4": -112}                                 # from the head of the stroke to the left side of the lower figure
NEAR = -74                                           # the same for all other figures


TUCK = 57                                            # how far the stroke of a typed fraction reaches under its neighbours


def cubics(steps):
    """The contour as [start, first handle, second handle, end]; a straight line has no handles."""
    x, y = steps[0]
    segments = []
    for s in steps[1:] + [steps[0]]:
        if isinstance(s, tuple):
            if s != (x, y):
                segments.append(((x, y), None, None, s))
            x, y = s
        else:
            a, b, end = s.cubic(x, y)
            segments.append(((x, y), a, b, end))
            x, y = end
    return segments


def corner(p, u, q, v):
    """Where the line through p along u meets the line through q along v, as distances from p and q."""
    det = u[0] * v[1] - u[1] * v[0]
    if abs(det) < .05 * hypot(*u) * hypot(*v):
        return None
    dx, dy = q[0] - p[0], q[1] - p[1]
    return (dx * v[1] - dy * v[0]) / det, (dx * u[1] - dy * u[0]) / det


def stout(steps, side, level):
    """The outline with every edge moved out, by `side` across and `level` up and down. Works on whites too, which run the other way."""
    segments = cubics(steps)
    way = []                                         # the directions in which each segment leaves and arrives
    for p, a, b, q in segments:
        first, last = (q, p) if a is None else (a, b)
        way.append(((first[0] - p[0], first[1] - p[1]), (q[0] - last[0], q[1] - last[1])))

    def out(u):
        n = hypot(*u)
        return -u[1] / n * side, u[0] / n * level

    moved = []
    for i, (p, *_) in enumerate(segments):
        u, v = way[i - 1][1], way[i][0]
        (ax, ay), (bx, by) = out(u), out(v)
        p1, p2 = (p[0] + ax, p[1] + ay), (p[0] + bx, p[1] + by)
        meet = corner(p1, u, p2, v)
        moved.append((p1[0] + u[0] * meet[0], p1[1] + u[1] * meet[0]) if meet else p1)
    result = [moved[0]]
    for i, (p, a, b, q) in enumerate(segments):
        p1, q1 = moved[i], moved[(i + 1) % len(moved)]
        if a is None:
            result.append(q1)
            continue
        u, v = way[i]
        was, now = corner(p, u, q, v), corner(p1, u, q1, v)
        if was and now and was[0] > 0 and now[0] > 0 and was[1] < 0 and now[1] < 0:      # handles keep their reach
            s, t = now[0] / was[0], now[1] / was[1]
        else:
            s = t = hypot(q1[0] - p1[0], q1[1] - p1[1]) / hypot(q[0] - p[0], q[1] - p[1])
        result.append(C(p1[0] + u[0] * s, p1[1] + u[1] * s, q1[0] - v[0] * t, q1[1] - v[1] * t, *q1))
    return result


def reduced(steps, y):
    """A small figure: smaller all round, then as strong again as the text beside it."""
    def small(px, py):
        return px * WIDE, py * TALL + y

    res = [small(*steps[0])]
    for _, a, b, q in cubics(steps):
        res.append(small(*q) if a is None else C(*small(*a), *small(*b), *small(*q)))
    return stout(res, SIDE, LEVEL)


def ink(contours):
    """The left and right end of a drawing whose ends are points on the outline."""
    xs = [p[0] for k in contours for p, *_ in cubics(k)]
    return min(xs), max(xs)


def add(G, M):
    figures = {}                                     # the outline from x = 0, its width, the room left and right of it
    for c, u in zip(FIGURES, UPPER):
        w, cs = raw(G, c)
        x0, x1 = ink(cs)
        small = [reduced(k, RAISED + LEVEL) for k in cs]
        a, b = ink(small)
        left, right = x0 * .7, (w - x1) * .7
        figures[c] = [shift(k, -a) for k in small], b - a, left, right
        G[u] = left + b - a + right, [shift(k, left) for k in figures[c][0]]
    for d, (c, name) in zip(LOWER, FIGURES.items()):
        w, cs = G[UPPER[int(c)]]
        G[d] = w, [shift(k, 0, LOWERED - RAISED) for k in cs]
        G[name + ".dnom"] = w, [shift(k, 0, -RAISED) for k in cs]
    w, (n,) = raw(G, "n")
    small = reduced(n, RAISED + LEVEL)
    a, b = ink([small])
    G["ⁿ"] = b - a + 50, [shift(small, 26 - a)]

    m, t, c = RAISED + 212, 29, 138                  # small signs stand on the middle of the small figures
    r = c - 24
    G["⁺"] = 2 * c, [[(24, m - t), (24, m + t), (c - t, m + t), (c - t, m + r), (c + t, m + r), (c + t, m + t), (c + r, m + t),
                      (c + r, m - t), (c + t, m - t), (c + t, m - r), (c - t, m - r), (c - t, m - t)]]
    G["⁻"] = 2 * c, [box(24, m - t, c + r, m + t)]
    paren = [(88, 772), A(24, 508, 238, 270, .55, .55), A(88, 244, 270, 302, .55, .55), (156, 244),
             A(98, 508, 118, 90, .55, .55), A(156, 772, 90, 62, .55, .55)]
    G["⁽"] = 166, [paren]
    G["⁾"] = 166, [mirror(paren, 83)]

    stroke = [(0, -O), (LEAN, CAP + O), (LEAN + STROKE, CAP + O), (STROKE, -O)]
    G["⁄"] = LEAN + STROKE - 2 * TUCK, [shift(stroke, -TUCK)]
    for f, (over, under) in FRACTIONS.items():
        upper, w, left, _ = figures[over]
        lower, v, _, right = figures[under]
        foot = left + w + AFTER.get(over, NEAR)
        x = foot + LEAN + STROKE + BEFORE.get(under, NEAR)
        G[f] = x + v + right, [shift(k, left) for k in upper] + [shift(stroke, foot)] + [shift(k, x, -RAISED) for k in lower]


def features(G, name):
    """A fraction may also be typed, with figures on either side of its stroke. It is set as close as the ones above."""
    names = " ".join(FIGURES.values())
    over = " ".join(name(c) for c in UPPER)
    under = " ".join(n + ".dnom" for n in FIGURES.values())
    pairs = []
    for (c, n), u in zip(FIGURES.items(), UPPER):
        w, cs = G[u]
        x0, x1 = ink(cs)
        pairs.append(f"    pos {name(u)} {name('⁄')} {round(AFTER.get(c, NEAR) + TUCK - w + x1)};")
        pairs.append(f"    pos {name('⁄')} {n}.dnom {round(BEFORE.get(c, NEAR) + TUCK - x0)};")
    close = "\n".join(pairs)
    return f"""
feature numr {{ sub [{names}] by [{over}]; }} numr;
feature dnom {{ sub [{names}] by [{under}]; }} dnom;
feature kern {{
  lookup fractions {{
{close}
  }} fractions;
}} kern;"""
