"""A small drawing language for Extra Skinny.

A contour is a list of steps, drawn from a start point:

    (x, y)              straight line to x, y
    H(x, y, a, b)       curve that leaves horizontally and arrives vertically
    V(x, y, a, b)       curve that leaves vertically and arrives horizontally
    A(x, y, p, q, a, b) curve that leaves at angle p and arrives at angle q (degrees)
                        None for an angle: a quiet curve that needs no thought
    C(x1, y1, x2, y2, x, y)  plain cubic

a and b say how far the handles reach towards the corner where the two
tangents meet: 0.55 is a circle, more is squarer, less is slacker.
Outer contours run clockwise, whites anticlockwise.
"""
import math

ROUND = .56


class H:
    def __init__(s, x, y, a=ROUND, b=None): s.x, s.y, s.a, s.b = x, y, a, a if b is None else b
    def cubic(s, x0, y0): return (x0 + (s.x - x0) * s.a, y0), (s.x, s.y + (y0 - s.y) * s.b), (s.x, s.y)


class V:
    def __init__(s, x, y, a=ROUND, b=None): s.x, s.y, s.a, s.b = x, y, a, a if b is None else b
    def cubic(s, x0, y0): return (x0, y0 + (s.y - y0) * s.a), (s.x + (x0 - s.x) * s.b, s.y), (s.x, s.y)


class A:
    def __init__(s, x, y, p, q, a=ROUND, b=None): s.x, s.y, s.p, s.q, s.a, s.b = x, y, p, q, a, a if b is None else b
    def cubic(s, x0, y0):
        chord = math.degrees(math.atan2(s.y - y0, s.x - x0)); near = lambda t: chord + (t - chord + 180) % 360 - 180
        p = near(s.p) if s.p is not None else None; q = near(s.q) if s.q is not None else None
        if q is None: q = chord + (chord - p) * .8
        if p is None: p = chord + (chord - q) * .8
        p, q = math.radians(p), math.radians(q)
        ux, uy, vx, vy = math.cos(p), math.sin(p), math.cos(q), math.sin(q)
        dx, dy = s.x - x0, s.y - y0
        det = ux * vy - uy * vx
        t = (dx * vy - dy * vx) / det          # from the start to the corner
        w = (ux * dy - uy * dx) / det          # from the corner to the end
        if t <= 0 or w <= 0: raise ValueError(f"tangents do not meet between {x0, y0} and {s.x, s.y}: {t:.0f} {w:.0f}; the chord runs at {math.degrees(math.atan2(dy, dx)) % 360:.0f}, asked {s.p} to {s.q}")
        return (x0 + ux * t * s.a, y0 + uy * t * s.a), (s.x - vx * w * s.b, s.y - vy * w * s.b), (s.x, s.y)


class C:
    def __init__(s, *p): s.p = p
    def cubic(s, x0, y0): a, b, c, d, e, f = s.p; return (a, b), (c, d), (e, f)


def draw(pen, steps):
    x, y = steps[0]; pen.moveTo((x, y))
    for s in steps[1:]:
        if isinstance(s, tuple):
            if s != (x, y): pen.lineTo(s)
            x, y = s
        else:
            c = s.cubic(x, y); pen.curveTo(*c); x, y = c[2]
    pen.closePath()


def shift(steps, dx=0, dy=0):
    r = []
    for s in steps:
        if isinstance(s, tuple): r.append((s[0] + dx, s[1] + dy))
        elif isinstance(s, H): r.append(H(s.x + dx, s.y + dy, s.a, s.b))
        elif isinstance(s, V): r.append(V(s.x + dx, s.y + dy, s.a, s.b))
        elif isinstance(s, A): r.append(A(s.x + dx, s.y + dy, s.p, s.q, s.a, s.b))
        else: r.append(C(*[v + (dy if i % 2 else dx) for i, v in enumerate(s.p)]))
    return r


def turn(steps, cx, cy):
    """The same contour rotated half a turn around cx, cy. n becomes u."""
    f = lambda x, y: (2 * cx - x, 2 * cy - y); r = []
    for s in steps:
        if isinstance(s, tuple): r.append(f(*s))
        elif isinstance(s, (H, V)): r.append(type(s)(*f(s.x, s.y), s.a, s.b))
        elif isinstance(s, A): r.append(A(*f(s.x, s.y), s.p if s.p is None else s.p + 180, s.q if s.q is None else s.q + 180, s.a, s.b))
        else: p = s.p; r.append(C(*f(p[0], p[1]), *f(p[2], p[3]), *f(p[4], p[5])))
    return r


def box(x0, y0, x1, y1): return [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]


def oval(x0, y0, x1, y1, k=ROUND, cx=None, cy=None, hole=False, kv=None):
    """Clockwise oval; k is the pull of the horizontal handles, kv of the vertical ones."""
    kv = k if kv is None else kv
    cx = (x0 + x1) / 2 if cx is None else cx; cy = (y0 + y1) / 2 if cy is None else cy
    if hole: return [(x0, cy), V(cx, y0, kv, k), H(x1, cy, k, kv), V(cx, y1, kv, k), H(x0, cy, k, kv)]
    return [(x0, cy), V(cx, y1, kv, k), H(x1, cy, k, kv), V(cx, y0, kv, k), H(x0, cy, k, kv)]


def mirror(steps, cx):
    """Mirrored left to right, direction kept by reversing the contour."""
    m = lambda x: 2 * cx - x
    segs = []; x, y = steps[0]
    for s in steps[1:]:
        if isinstance(s, tuple): segs.append(((x, y), None, s)); x, y = s
        else: a, b, c = s.cubic(x, y); segs.append(((x, y), (a, b), c)); x, y = c
    r = [(m(x), y)]
    for p, hs, q in reversed(segs):
        if hs is None: r.append((m(p[0]), p[1]))
        else: (a, b) = hs; r.append(C(m(b[0]), b[1], m(a[0]), a[1], m(p[0]), p[1]))
    return r


def squeeze(steps, a, b, d):
    """Take d units out of the white between a and b; what stands left of a or right of b keeps its form."""
    f = lambda x: x if x <= a else x - d if x >= b else x - d * (x - a) / (b - a); r = []
    for s in steps:
        if isinstance(s, tuple): r.append((f(s[0]), s[1]))
        elif isinstance(s, (H, V)): r.append(type(s)(f(s.x), s.y, s.a, s.b))
        elif isinstance(s, A): r.append(A(f(s.x), s.y, s.p, s.q, s.a, s.b))
        else: r.append(C(*[v if i % 2 else f(v) for i, v in enumerate(s.p)]))
    return r
