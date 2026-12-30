"""The drawing tools: a broad, soft pen with a different weight across and down.

Everything is drawn in the units of the old bitmap: one unit is one pixel of 9x15, the baseline is 0,
the x-height is 7, the capitals are 10 and the cell is 9 wide.  EM / 14 font units make one pixel, so at a
size of 14 px the new letters stand exactly where the old ones stood.

stroke()  a line with a direction and a weight at every node; between two nodes a tension says how square the turn is
line()    a straight stroke cut level, upright or square
poly(), blob(), ring()   plain shapes
finish()  joins the pieces, softens the outer corners, puts points at the extremes
"""
import math
import numpy as np
import pathops

U = 1000 / 14
V, H = 1.05, 0.97          # weight of an upright and of a level stroke, in pixels
SOFT = 0.17                # how far the softening of an outer corner reaches
T = 0.80                   # the usual tension of a turn: .55 is a circle, 1 is a square corner

DIRS = dict(r=0, u=90, l=180, d=270)
def ang(d): return math.radians(DIRS.get(d, d))
def unit(d): a = ang(d); return np.array([round(math.cos(a), 12), round(math.sin(a), 12)])
def weight(d):
    s = math.sin(ang(d)) ** 2
    return V * s + H * (1 - s)

# ---- segments: (p0, p1) is a line, (p0, p1, p2, p3) is a cubic ----
def bez(c, t):
    t = np.asarray(t)[:, None]; m = 1 - t
    return m**3 * c[0] + 3 * m * m * t * c[1] + 3 * m * t * t * c[2] + t**3 * c[3]
def dbez(c, t):
    t = np.asarray(t)[:, None]; m = 1 - t
    return 3 * (m * m * (c[1] - c[0]) + 2 * m * t * (c[2] - c[1]) + t * t * (c[3] - c[2]))
def split(c, t):
    a, b, c_, d = c; ab = a + (b - a) * t; bc = b + (c_ - b) * t; cd = c_ + (d - c_) * t
    abc = ab + (bc - ab) * t; bcd = bc + (cd - bc) * t; m = abc + (bcd - abc) * t
    return (a, ab, abc, m), (m, bcd, cd, d)
def cross(a, b): return a[0] * b[1] - a[1] * b[0]

def turn(p, d, q, e, t):
    """The cubic from p, leaving along d, to q, arriving along e."""
    t0, t1 = t if isinstance(t, (tuple, list)) else (t, t)
    den = cross(d, e); s = q - p
    if abs(den) > 1e-6:
        a = cross(s, e) / den; b = cross(s, d) / den      # p + a d = q - ... e
        x = p + a * d; b = np.dot(q - x, e)
        if a > 1e-6 and b > 1e-6: return (p, p + d * a * t0, q - e * b * t1, q)
    n = np.linalg.norm(s)
    return (p, p + d * n * t0, q - e * n * t1, q)       # an S between two level or two upright ends

def even(mid, i, j):
    """Slides the node between two turns along its tangent until both bend equally there."""
    a, b = mid[i], mid[j]
    if a is None or b is None: return
    h, k = a[2], b[1]; d = k - h; n = np.linalg.norm(d); d = d / n
    x, y = cross(d, a[1] - h), cross(d, b[2] - h)
    if x * y <= 1e-9: return                                   # the stroke changes its side here
    r = math.sqrt(abs(x)); s = math.sqrt(abs(y)); m = h + d * n * min(max(r / (r + s), .2), .8)
    mid[i] = (*a[:3], m); mid[j] = (m, *b[1:])

def fit(pts, d0, d1):
    """One cubic through a row of points with fixed ends and end directions."""
    p, q = pts[0], pts[-1]; L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(pts, axis=0), axis=1))]; t = L / L[-1]
    a = b = L[-1] / 3
    for _ in range(40):
        m = 1 - t; A = (3 * m * m * t)[:, None] * d0; B = -(3 * m * t * t)[:, None] * d1
        R = pts - ((m**3 + 3 * m * m * t)[:, None] * p + (3 * m * t * t + t**3)[:, None] * q)
        M = np.c_[A.ravel(), B.ravel()]; (a, b), *_ = np.linalg.lstsq(M, R.ravel(), rcond=None)
        a = max(a, 1e-3); b = max(b, 1e-3)
        c = (p, p + a * d0, q - b * d1, q); e = bez(c, t) - pts; g = dbez(c, t)
        t = np.clip(t - (e * g).sum(1) / np.maximum((g * g).sum(1), 1e-9), 0, 1); t[0] = 0; t[-1] = 1
    return c, np.abs(np.linalg.norm(bez(c, t) - pts, axis=1)).max()

def side(c, w0, w1, sign):
    """The edge of the stroke whose middle is c."""
    t = np.linspace(.02, .98, 97); d1 = dbez(c, t); d2 = np.gradient(d1, axis=0); k = np.sign(d1[:, 0] * d2[:, 1] - d1[:, 1] * d2[:, 0])
    f = np.nonzero(np.diff(k))[0]
    if len(f) and .1 < t[f[0]] < .9:                           # an S: do each bend for itself
        x = t[f[0]]; a, b = split(c, x); wm = w0 + (w1 - w0) * (3 * x**2 - 2 * x**3)
        return edge(a, w0, wm, sign) + edge(b, wm, w1, sign)
    return edge(c, w0, w1, sign)
def edge(c, w0, w1, sign):
    t = np.linspace(0, 1, 41); g = dbez(c, t); g /= np.linalg.norm(g, axis=1)[:, None]
    w = w0 + (w1 - w0) * (3 * t**2 - 2 * t**3); n = np.c_[-g[:, 1], g[:, 0]]
    pts = bez(c, t) + sign * n * w[:, None] / 2
    f, err = fit(pts, g[0], g[-1])
    if err * U > 4:
        k = 20; wm = w[k]; out = []
        for i0, i1 in ((0, k), (k, 40)):
            f2, _ = fit(pts[i0:i1 + 1], *( _dir(pts, i0, g, n, w, sign), _dir(pts, i1, g, n, w, sign))); out.append(f2)
        return out
    return [f]
def _dir(pts, i, g, n, w, sign):
    if i in (0, len(pts) - 1): return g[i]
    v = pts[i + 1] - pts[i - 1]; return v / np.linalg.norm(v)

def rev(segs): return [tuple(reversed(s)) for s in reversed(segs)]

def stroke(*items, cap=("b", "b"), close=False, weights=(V,H)):
    """stroke((x, y, dir[, weight]), tension, (x, y, dir[, weight]), ...)   without a tension the piece is straight
    cap: b square to the stroke, h level, v upright - at the first and at the last node"""
    nodes, tens = [], []
    for it in items:
        if isinstance(it, tuple) and len(it) >= 3: nodes.append(it); tens.append(None)
        else: tens[-1] = it
    if close: nodes.append(nodes[0]); last = tens
    P = [np.array(n[:2], float) for n in nodes]; D = [unit(n[2]) for n in nodes]
    W = [n[3] if len(n) > 3 else weights[1] + (weights[0] - weights[1]) * math.sin(ang(n[2]))**2 for n in nodes]
    mid = [None if tens[i] is None else turn(P[i], D[i], P[i + 1], D[i + 1], tens[i]) for i in range(len(nodes) - 1)]
    for i in range(0 if close else 1, len(mid)):
        even(mid, i - 1, i)
    left, right = [], []
    for i in range(len(nodes) - 1):
        p, q = P[i], P[i + 1]
        if tens[i] is None:
            d = (q - p) / np.linalg.norm(q - p); n = np.array([-d[1], d[0]])
            left.append((p + n * W[i] / 2, q + n * W[i + 1] / 2)); right.append((p - n * W[i] / 2, q - n * W[i + 1] / 2))
        else:
            c = mid[i]
            left += side(c, W[i], W[i + 1], 1); right += side(c, W[i], W[i + 1], -1)
    if close: return [left, rev(right)] if area(left) > 0 else [rev(left), right]
    for k, end in ((0, cap[0]), (-1, cap[1])):
        if end == "b": continue
        for s in (left, right):
            seg = s[k]; assert len(seg) == 2, "only a straight end can be cut"
            a, b = seg; d = b - a; at = P[0] if k == 0 else P[-1]; ax = 1 if end == "h" else 0
            u = (at[ax] - a[ax]) / d[ax]; pt = a + d * u
            s[k] = (pt, b) if k == 0 else (a, pt)
    out = left + [(left[-1][-1], right[-1][-1])] + rev(right) + [(right[0][0], left[0][0])]
    return [rev(out)]

def line(x0, y0, x1, y1, w=None, cap="bb"):
    d = math.degrees(math.atan2(y1 - y0, x1 - x0))
    w = weight(d) if w is None else w
    return stroke((x0, y0, d, w), (x1, y1, d, w), cap=cap)

def zig(*pts, w=None, cap="bb"):
    """A line with sharp bends."""
    p = [np.array(q, float) for q in pts]; w = w or (V + H) / 2; lr = []
    for sg in (1, -1):
        e = []
        for a, b in zip(p, p[1:]):
            d = (b - a) / np.linalg.norm(b - a); n = np.array([-d[1], d[0]]) * sg * w / 2; e.append([a + n, b + n, d])
        for (k, at) in ((0, p[0]), (-1, p[-1])):
            if cap[k] != "b":
                ax = 1 if cap[k] == "h" else 0; q, d = e[k][0], e[k][2]; e[k][0 if k == 0 else 1] = q + d * (at[ax] - q[ax]) / d[ax]
        o = [e[0][0]]
        for u, v in zip(e, e[1:]): o.append(u[0] + u[2] * cross(v[0] - u[0], v[2]) / cross(u[2], v[2]))
        lr.append(o + [e[-1][1]])
    return poly(*lr[0], *reversed(lr[1]))
def slant(x0, y0, x1, y1, w=None):
    """A diagonal cut level at both ends, given by its left edge."""
    w = w or (V + H) / 2; k = w / abs(math.sin(math.atan2(y1 - y0, x1 - x0)))
    return poly((x0, y0), (x0 + k, y0), (x1 + k, y1), (x1, y1))

def outline(start, *pieces, hole=False):
    """A contour drawn edge by edge. Each piece is a line end or two controls and an end."""
    at = first = np.array(start, float)
    path = []
    for pts in pieces:
        assert len(pts) in (2, 6)
        seg = (at, *np.asarray(pts, float).reshape(-1,2))
        if not np.array_equal(seg[-1], at): path.append(seg)
        at = seg[-1]
    if not np.array_equal(at, first): path.append((at, first))
    return [rev(path) if (area(path) < 0) != hole else path]


def poly(*pts):
    p = [np.array(q, float) for q in pts]; s = [(p[i], p[(i + 1) % len(p)]) for i in range(len(p))]
    a = sum(cross(u, v) for u, v in s)
    return [s if a > 0 else rev(s)]
def box(x0, y0, x1, y1): return poly((x0, y0), (x1, y0), (x1, y1), (x0, y1))
def stem(x, y0, y1, w=None): w = w or V; return box(x - w / 2, y0, x + w / 2, y1)
def bar(y, x0, x1, w=None): w = w or H; return box(x0, y - w / 2, x1, y + w / 2)

def blob(x, y, w, h=None, t=.70):
    """A dot: a small round with the same square shoulders as the o."""
    h = h or w; a, b = w / 2, h / 2
    n = [((x, y - b), "r"), ((x + a, y), "u"), ((x, y + b), "l"), ((x - a, y), "d")]
    return [[turn(np.array(n[i][0], float), unit(n[i][1]), np.array(n[(i + 1) % 4][0], float), unit(n[(i + 1) % 4][1]), t) for i in range(4)]]

def ring(x0, y0, x1, y1, tx=T, ty=T, wv=None, wh=None, mid=None):
    """A round, given by its outer edge."""
    wv = wv or V; wh = wh or H; cx = (x0 + x1) / 2; cy = (y0 + y1) / 2 if mid is None else mid
    x0 += wv / 2; x1 -= wv / 2; y0 += wh / 2; y1 -= wh / 2
    return stroke((cx, y1, "r", wh), (tx, ty), (x1, cy, "d", wv), (ty, tx), (cx, y0, "l", wh), (tx, ty), (x0, cy, "u", wv), (ty, tx), close=True)

# ---- moving pieces about ----
def tf(shape, f, flip=False):
    out = [[tuple(np.array(f(*p), float) for p in s) for s in c] for c in shape]
    return [rev(c) for c in out] if flip else out
def move(s, dx=0, dy=0): return tf(s, lambda x, y: (x + dx, y + dy))
def mirror(s, cx=4.5): return tf(s, lambda x, y: (2 * cx - x, y), True)
def flipy(s, cy): return tf(s, lambda x, y: (x, 2 * cy - y), True)
def rot180(s, cx=4.5, cy=5): return tf(s, lambda x, y: (2 * cx - x, 2 * cy - y))
def scale(s, kx, ky=None, cx=4.5, cy=0): ky = ky or kx; return tf(s, lambda x, y: (cx + (x - cx) * kx, cy + (y - cy) * ky))

# ---- joining ----
def to_path(shape, k=1.0):
    p = pathops.Path(); pen = p.getPen()
    for c in shape:
        pen.moveTo(tuple(c[0][0] * k))
        for s in c:
            if len(s) == 2: pen.lineTo(tuple(s[1] * k))
            else: pen.curveTo(*(tuple(q * k) for q in s[1:]))
        pen.closePath()
    return p
def from_path(p):
    out = []; cur = None
    for verb, pts in p.segments:
        pts = [np.array(q, float) for q in pts]
        if verb == "moveTo": cur = []; start = at = pts[0]; out.append(cur)
        elif verb == "lineTo": cur.append((at, pts[0])); at = pts[0]
        elif verb == "curveTo": cur.append((at, *pts)); at = pts[-1]
        elif verb == "qCurveTo":
            q = pts
            while len(q) > 2: m = (q[0] + q[1]) / 2; cur.append((at, at + (q[0] - at) * 2 / 3, m + (q[0] - m) * 2 / 3, m)); at = m; q = q[1:]
            cur.append((at, at + (q[0] - at) * 2 / 3, q[1] + (q[0] - q[1]) * 2 / 3, q[1])); at = q[1]
        elif verb in ("closePath", "endPath"):
            if np.linalg.norm(at - start) > 1e-4: cur.append((at, start))
    return [c for c in out if c]

def _op(a, b, op):
    r = from_path(pathops.op(to_path(a, 100), to_path(b, 100), op, fix_winding=True)); return [[tuple(q / 100 for q in s) for s in c] for c in r]
def clip(a, x0=-20, y0=-20, x1=20, y1=20): return _op(a, box(x0, y0, x1, y1), pathops.PathOp.INTERSECTION)
def cut(a, b): return _op(a, b, pathops.PathOp.DIFFERENCE)
def both(half, cx=4.5):
    """A half and its mirror image, met at the middle."""
    h = clip(half, x1=cx); return h + mirror(h, cx)

def tidy(c, eps=4.5):
    """Drops specks, closes the gaps they leave and joins straight pieces that run on."""
    c = list(c); go = True
    while go and len(c) > 2:
        go = False
        for i in range(len(c)):
            if seglen(c[i]) >= eps: continue
            j, k = i - 1, (i + 1) % len(c); a, b = c[j], c[k]; x = b[0]
            if len(a) == len(b) == 2:                          # let the two neighbours run on until they meet
                u, v = a[1] - a[0], b[1] - b[0]; den = cross(u, v)
                if abs(den) > .1 * np.linalg.norm(u) * np.linalg.norm(v):
                    y = a[0] + u * cross(b[0] - a[0], v) / den
                    if np.linalg.norm(y - x) < 12: x = y
            elif len(a) == 2: x = a[1]                         # never tilt a straight edge
            c[j] = (*a[:-1], x); c[k] = (x, *c[k][1:]); del c[i]; go = True; break
    go = True
    while go and len(c) > 2:
        go = False
        for i in range(len(c)):
            a, b = c[i - 1], c[i]
            if len(a) == len(b) == 2:
                u, v = a[1] - a[0], b[1] - b[0]
                if abs(cross(u, v)) < .004 * np.linalg.norm(u) * np.linalg.norm(v) and np.dot(u, v) > 0:
                    c[i - 1] = (a[0], b[1]); del c[i]; go = True; break
    return c

def seglen(s):
    if len(s) == 2: return np.linalg.norm(s[1] - s[0])
    p = bez(s, np.linspace(0, 1, 30)); return np.linalg.norm(np.diff(p, axis=0), axis=1).sum()
def cut_at(s, d, end):
    """Takes the length d off the end (or the start) of a segment."""
    L = seglen(s)
    if len(s) == 2:
        u = (s[1] - s[0]) / L; return (s[0], s[1] - u * d) if end else (s[0] + u * d, s[1])
    t = np.linspace(0, 1, 400); p = bez(s, t); l = np.r_[0, np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]
    k = float(np.interp(L - d if end else d, l, t)); a, b = split(s, k); return a if end else b

def soften(c, r):
    """Takes the edge off every outer corner, as ink and phosphor do."""
    n = len(c); cut = [0.0] * n                                # corner i lies between c[i-1] and c[i]
    for i in range(n):
        a, b = c[i - 1], c[i]; u = a[-1] - a[-2]; v = b[1] - b[0]
        u = u / (np.linalg.norm(u) or 1); v = v / (np.linalg.norm(v) or 1)
        th = math.degrees(math.atan2(cross(u, v), np.dot(u, v)))
        if th > 24: cut[i] = min(r * math.tan(math.radians(min(th, 125)) / 2) ** .6, .36 * seglen(a), .36 * seglen(b))
    out = []
    for i in range(n):
        s = c[i]; j = (i + 1) % n; e0, e1 = c[i][0], c[i][-1]
        if cut[i]: s = cut_at(s, cut[i], False)
        if cut[j]: s = cut_at(s, cut[j], True)
        out.append(s)
        if cut[j]:
            s2 = cut_at(c[j], cut[j], False); p, q = s[-1], s2[0]; u, v = s[-1] - s[-2], s2[1] - s2[0]
            x = p + u * cross(q - p, v) / cross(u, v); out.append((p, p + (x - p) * 2 / 3, q + (x - q) * 2 / 3, q))
    return out

def over(s, q):
    """How far the point q lies outside the box of the two ends."""
    lo, hi = np.minimum(s[0], s[-1]), np.maximum(s[0], s[-1]); return float(max((lo - q).max(), (q - hi).max()))
def extremes(c):
    out = []
    for s in c:
        if len(s) == 2: out.append(s); continue
        ts = []
        for ax in (0, 1):
            a, b, c_, d = (q[ax] for q in s); k = [3 * (-a + 3 * b - 3 * c_ + d), 6 * (a - 2 * b + c_), 3 * (b - a)]
            ts += [r.real for r in np.roots(k) if abs(r.imag) < 1e-9 and .03 < r.real < .97] if max(map(abs, k)) > 1e-9 else []
        t0 = 0; rest = s
        for t in sorted(ts):
            q = bez(s, [t])[0]
            if over(s, q) < .055: continue
            a, rest = split(rest, (t - t0) / (1 - t0)); t0 = t
            g = a[3] - a[2]; ax = 0 if abs(g[0]) < abs(g[1]) else 1    # make it exact
            a[2][ax] = a[3][ax]; rest[1][ax] = a[3][ax]; out.append(a)
        out.append(rest)
    # On the end of a slanted stroke an extremum can lie less than
    # two units from the join. Give it some tangent by borrowing the
    # last few units of the adjoining edge. Otherwise rounding can turn
    # the segment into a lump or a pair of coincident nodes.
    for i, seg in enumerate(out):
        if len(seg) != 4 or seglen(seg) >= 7: continue
        before, after = (i - 1) % len(out), (i + 1) % len(out)
        a, b = out[before], out[after]
        if max(seglen(a),seglen(b)) < 19: continue
        # Do not move the extremum itself. Move only the contact with
        # the adjoining curve or straight stroke.
        u,v = seg[1]-seg[0],seg[3]-seg[2]
        if min(abs(u)) < 1e-6: j = after
        elif min(abs(v)) < 1e-6: j = before
        else: continue
        dist = min(13,seglen(out[j])*.34)
        if dist < 5: continue
        out[j] = cut_at(out[j],dist,j==before)
        p,q = out[before][-1],out[after][0]
        if j==before: u = p - out[j][-2]
        else: v = out[j][1] - q
        d = np.linalg.norm(p-q)
        u,v = u/np.linalg.norm(u),v/np.linalg.norm(v)
        out[i] = (p,p+u*d*.42,q-v*d*.42,q)
    return out

def finish(shape, soft=None):
    p = to_path(shape, U); p.simplify(fix_winding=True, keep_starting_points=False)
    cs = [tidy(c) for c in from_path(p)]; res = []
    for c in cs:
        if len(c) < 2: continue
        a = area(c)
        if abs(a) < 60: continue
        res.append(c)
    # outer contours run anticlockwise here
    out = []
    for c in res:
        c = soften(c, (SOFT if soft is None else soft) * U) if (SOFT if soft is None else soft) else c
        out.append(extremes(c))
    return out
def area(c):
    p = np.concatenate([bez(s, np.linspace(0, 1, 12))[:-1] if len(s) == 4 else np.array([s[0]]) for s in c])
    x, y = p[:, 0], p[:, 1]; return .5 * float(np.sum(x * np.roll(y, -1) - np.roll(x, -1) * y))
