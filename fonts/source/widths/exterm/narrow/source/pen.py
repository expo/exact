"""Outline construction in upright, 1000-em coordinates.

`Line` draws one contour with a small vocabulary: straight runs, quarter
turns between an upright and a level tangent (vh, hv), and free cubics (c).
Winding is automatic. Corner easing is applied to exposed corners *after*
the shapes have been combined.

`pair` turns the Regular and the Bold of one character into TrueType curves
together, so that both get the same contours and the same points in the same
order wherever the two drawings are built alike. It says if they are not.
"""
from itertools import permutations
from math import atan2, tan, hypot
import pathops
from fontTools.cu2qu.cu2qu import curves_to_quadratic
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.misc.bezierTools import solveQuadratic


class Line:
    def __init__(self, x, y):
        self.at = (x, y); self.path = pathops.Path(); self.path.moveTo(x, y)

    def to(self, *xy):
        """Straight through any number of points: to(x,y, x,y, ...)"""
        for i in range(0, len(xy), 2):
            self.at = xy[i:i+2]; self.path.lineTo(*self.at)
        return self

    def h(self, x): return self.to(x, self.at[1])
    def v(self, y): return self.to(self.at[0], y)

    def c(self, *a):
        self.at = a[-2:]; self.path.cubicTo(*a); return self

    def vh(self, x, y, k=.72, j=None):
        """Quarter turn that leaves upright and arrives level."""
        a, b = self.at; j = k if j is None else j
        return self.c(a, b+(y-b)*j, x-(x-a)*k, y, x, y)

    def hv(self, x, y, k=.72, j=None):
        """Quarter turn that leaves level and arrives upright."""
        a, b = self.at; j = k if j is None else j
        return self.c(a+(x-a)*k, b, x, y-(y-b)*j, x, y)

    def end(self):
        self.path.close()
        if not self.path.clockwise: self.path.reverse()
        return self.path


def poly(*xy):
    return Line(*xy[:2]).to(*xy[2:]).end()


def box(x, y, X, Y):
    return poly(x,y, x,Y, X,Y, X,y)


def oval(x, y, X, Y, k=.72, j=None):
    a, b = (X+x)/2, (Y+y)/2
    return Line(x,b).vh(a,Y,k,j).hv(X,b,k,j).vh(a,y,k,j).hv(x,b,k,j).end()


def bar(w, *xy):
    """A stroke of width w through the points, with square ends and mitres."""
    p = [complex(*xy[i:i+2]) for i in range(0, len(xy), 2)]
    d = [(b-a)/abs(b-a) for a, b in zip(p, p[1:])]
    side = []
    for i, z in enumerate(p):
        a, b = d[max(i-1, 0)], d[min(i, len(d)-1)]
        n = (a+b)/abs(a+b)*1j
        side.append(n*(w/2)/((n/(a*1j)).real))
    q = [z+s for z, s in zip(p, side)] + [z-s for z, s in zip(p, side)][::-1]
    return poly(*(v for z in q for v in (z.real, z.imag)))


def join(*parts):
    p = pathops.Path()
    for part in parts:
        if not part.clockwise:
            part = part.transform(); part.reverse()
        p.addPath(part)
    p.simplify(clockwise=True)
    return p


def cut(p, *counters):
    return pathops.op(p, join(*counters), pathops.PathOp.DIFFERENCE, clockwise=True)


def flip(p): return p.transform(-1,0,0,1,500,0)
def turn(p, height=714): return p.transform(-1,0,0,-1,500,height)
def down(p, height=714): return p.transform(1,0,0,-1,0,height)
def shift(p, x=0, y=0): return p.transform(1,0,0,1,x,y)


# ---- from paths to TrueType curves

def split(seg, t):
    l, r = [], []
    while seg:
        l.append(seg[0]); r.insert(0, seg[-1])
        seg = [a+(b-a)*t for a, b in zip(seg, seg[1:])]
    return l, r


def subdivide(seg, times):
    last = 0
    for t in times:
        left, seg = split(seg, (t-last)/(1-last)); last = t
        yield left
    yield seg


def segments(contour):
    out = []
    for op, pts in contour.segments:
        z = [complex(x, y) for x, y in pts]
        if op == 'moveTo':
            start = here = z[0]
        elif op == 'closePath':
            if abs(here-start) > .6: out.append([here, start])
        else:
            if len(z) == 2:  # some cubics come back from the union as quadratics
                q = z[0]; z = [here+(q-here)*2/3, z[1]+(q-z[1])*2/3, z[1]]
            if abs(here-z[-1]) > .6: out.append([here]+z)
            here = z[-1]
    # Straight runs that continue in one direction are one run.
    i = 0
    while i < len(out) and len(out) > 3:
        a, b = out[i-1], out[i]
        if len(a) == len(b) == 2 and abs(((b[1]-b[0])/(a[1]-a[0])).imag) < 1e-4*abs((b[1]-b[0])/(a[1]-a[0])):
            out[i-1] = [a[0], b[1]]; del out[i]
        else: i += 1
    return out


def softened(lines, radius):
    """Ease the outside corners of one contour, in all weights alike."""
    n = len(lines[0]); work = []
    def turnat(e, i):
        u, w = e[i-1][-1]-e[i-1][-2], e[i][1]-e[i][0]
        if min(abs(u), abs(w)) < .01: return 0
        d = w/u; return -atan2(d.imag, d.real)
    corner = [radius and max(turnat(e, i) for e in lines) >= .22 for i in range(n)]
    for e in lines:
        lo, hi = [0.]*n, [1.]*n
        for i in range(n):
            if not corner[i]: continue
            a, b = e[i-1], e[i]
            trim = radius*min(1.65, tan(max(.3, turnat(e, i))*.5))
            hi[i-1] -= min(.46, trim/(abs(a[-1]-a[-2])*(len(a)-1)))
            lo[i] += min(.46, trim/(abs(b[1]-b[0])*(len(b)-1)))
        parts = []
        for a, t, s in zip(e, lo, hi):
            if s < 1: a = split(a, s)[0]
            if t > 0: a = split(a, t/s)[1]
            parts.append(a)
        out = []
        for i, b in enumerate(parts):
            if corner[i]:
                a, c, d = parts[i-1][-1], e[i][0], b[0]
                def align(p, q, r):
                    bound = max(min(p, r), min(q, max(p, r)))
                    return bound if abs(bound-q) < 2.25 else q
                out.append([a, complex(align(a.real, c.real, d.real), align(a.imag, c.imag, d.imag)), d])
            out.append(b)
        work.append(out)
    return work


def turns(seg):
    """The places where a curve is upright or level."""
    t = []
    for attr in ('real', 'imag'):
        a, b, c = [getattr(p, attr) for p in seg[:3]]
        if len(seg) == 3:
            if abs(a-2*b+c) > 1e-6: t.append((a-b)/(a-2*b+c))
        else:
            d = getattr(seg[3], attr)
            t += solveQuadratic(d-3*c+3*b-a, 2*(a-2*b+c), b-a)
    return sorted(x for x in t if .004 < x < .996)


def together(segs):
    """Divide at the extremes. Same number of pieces in every weight."""
    t = [turns(s) for s in segs]
    if len({len(x) for x in t}) > 1:
        most = max(t, key=len); t = [x if len(x) == len(most) else most for x in t]
    return zip(*[list(subdivide(s, x)) for s, x in zip(segs, t)])


def quadratics(segs):
    if len(segs[0]) == 3:
        yield from together(segs); return
    for v in together(segs):
        qs = curves_to_quadratic([[(p.real, p.imag) for p in s] for s in v], [.72]*len(v))
        qs = [[complex(*p) for p in q] for q in qs]
        at = [q[0] for q in qs]
        for j in range(1, len(qs[0])-1):
            to = [q[-1] if j == len(q)-2 else (q[j]+q[j+1])/2 for q in qs]
            yield from together([[a, q[j], c] for a, q, c in zip(at, qs, to)])
            at = to


def draw(contours, radius):
    """contours: one list of matched contours for each weight."""
    pens = [TTGlyphPen(None) for _ in contours]
    whole = lambda z: (round(z.real), round(z.imag))
    for lines in zip(*contours):
        steps = []
        for segs in zip(*softened(lines, radius)):
            for q in [segs] if len(segs[0]) == 2 else quadratics(segs):
                q = [list(map(whole, s)) for s in q]
                if all(s[0] == s[-1] for s in q): continue
                if all((s[-1][1]-s[0][1])*(s[1][0]-s[0][0]) == (s[-1][0]-s[0][0])*(s[1][1]-s[0][1]) for s in q):
                    q = [[s[0], s[-1]] for s in q]
                steps.append(q)
        for i, pen in enumerate(pens):
            pen.moveTo(steps[0][i][0])
            for q in steps:
                s = q[i]
                if len(s) == 2: pen.lineTo(s[1])
                else: pen.qCurveTo(*s[1:])
            pen.closePath()
    return [pen.glyph() for pen in pens]


def contours(path):
    if path is None: return []
    if isinstance(path, list):
        return [c for part in path for c in contours(part)]
    p = path.transform(); p.simplify(clockwise=True)
    return [s for s in map(segments, p.contours) if s]


def matched(A, B):
    """The contours of B in the order and with the starting points of A."""
    if len(A) != len(B): return None
    if not A: return B
    def middle(c): return sum(s[0] for s in c)/len(c)
    def kinds(c): return [len(s) for s in c]
    best = None
    for order in permutations(range(len(B))) if len(B) < 6 else [range(len(B))]:
        out, cost = [], 0
        for a, i in zip(A, order):
            b = B[i]; found = None
            if len(a) != len(b): break
            for r in range(len(b)):
                c = b[r:]+b[:r]
                if kinds(c) == kinds(a):
                    far = sum(abs(s[0]-t[0])**2 for s, t in zip(a, c))
                    if found is None or far < found[0]: found = far, c
            if found is None: break
            out.append(found[1]); cost += found[0]
        else:
            if best is None or cost < best[0]: best = cost, out
    return best and best[1]


def pair(regular, bold, radius=10.5):
    A, B = contours(regular), contours(bold)
    M = matched(A, B)
    if M is not None:
        return *draw([A, M], radius), True
    return draw([A], radius)[0], draw([B], radius)[0], False
