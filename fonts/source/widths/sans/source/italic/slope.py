"""From an upright drawing to a leaning one.

Every italic glyph is drawn standing up and leans once, at the end, one unit across for every
six up, about half the x-height. `turn`, `narrow` and `still` prepare a drawing for that, and
`lean` does it. All of them keep the number and the order of the points."""
from functools import cache
import numpy as np
import pathops
from fontTools.misc.bezierTools import splitCubicAtT
from draw import turns

RISE = 6
HALF = {False: 268, True: 273.5}      # half the x-height of each weight


# ---- Preparing a drawing ---------------------------------------------------

def remade(path, move):
    """The path with each contour put through move(points), a list of [op, points]."""
    out = pathops.Path()
    for contour in path.contours:
        segments = move([[op, [tuple(p) for p in pts]] for op, pts in contour.segments])
        pen = out.getPen()
        for op, pts in segments:
            getattr(pen, op)(*pts)
    return out


def turn(path, outside, inside=None, only=None):
    """Hold a round letter back from the slope.

    The crest of each curve moves to the left and its foot to the right, by `outside` along the
    outer edge of a stroke and by `inside` along its inner edge. The long sides keep their place
    and will follow the stems. `only` limits this to contours whose middle passes it."""
    inside = outside*.45 if inside is None else inside

    def move(segments):
        nodes = [s for s in segments if s[1]]
        points = [p for _, pts in nodes for p in pts]
        if only and not only(*((min(v)+max(v))/2 for v in zip(*points))):
            return segments
        first, last = nodes[0], nodes[-1]
        closed = first[1][-1] == last[1][-1]
        cycle = nodes[1:] if closed else nodes
        steps = []
        for s, t in zip(cycle, cycle[1:]+cycle[:1]):
            p = s[1][-1]
            back = s[1][-2] if len(s[1]) == 3 else None
            on = t[1][0] if len(t[1]) == 3 else None
            if back is None and on is None:
                continue
            before = back or cycle[cycle.index(s)-1][1][-1]
            after = on or t[1][-1]
            # A level tangent, or a level stroke that runs into a curve, going on in one direction.
            if before[1] != p[1] or after[1] != p[1] or (before[0]-p[0])*(after[0]-p[0]) >= 0:
                continue
            bend = sum(q[1]-p[1] for q in (back and s[1][0], on and t[1][1]) if q)
            if not bend:
                continue
            right = after[0] > p[0]
            crest = bend < 0
            by = outside if crest == right else inside
            steps.append((s, back, on, t, -by if crest else by))
        for s, back, on, t, by in steps:
            for seg, i in [(s, -1)]+[(s, 1)]*bool(back)+[(t, 0)]*bool(on):
                x, y = seg[1][i]
                seg[1][i] = x+by, y
        if closed:
            first[1][-1] = last[1][-1]
        return segments
    return remade(path, move)


def narrow(path, *spans):
    """Take width out of the white. Each span is (from, to, how much)."""
    def x(v):
        return v-sum(d*min(1, max(0, (v-a)/(b-a))) for a, b, d in spans)
    return remade(path, lambda segments: [[op, [(x(u), v) for u, v in pts]] for op, pts in segments])


def still(path, height):
    """A dot that stays as round as it is drawn, set where the slope takes its middle."""
    return path.transform(1, 0, -1/RISE, 1, height/RISE, 0)


# ---- The slope --------------------------------------------------------------

def firm(contour):
    """Bring the ends of straight strokes to whole units, so that both edges of a stem lean alike."""
    ends = {p for s in contour if len(s) == 2 for p in s}
    def by(p):
        return (round(p[0])-p[0], round(p[1])-p[1]) if p in ends else (0, 0)
    out = []
    for s in contour:
        (ax, ay), (bx, by_) = by(s[0]), by(s[-1])
        shifts = [(ax, ay)]*(len(s)//2)+[(bx, by_)]*(len(s)//2)
        out.append(tuple((x+dx, y+dy) for (x, y), (dx, dy) in zip(s, shifts)))
    return out


@cache      # accented letters have the curves of their letter
def fitted(first, second, end):
    """One cubic in place of two that meet smoothly. `end` says which of its ends stands upright."""
    def at(s, t):
        t = t[:, None]
        a, b, c, d = map(np.array, s)
        return (1-t)**3*a+3*t*(1-t)**2*b+3*t*t*(1-t)*c+t**3*d
    t = np.linspace(0, 1, 40)
    curve = np.concatenate([at(first, t), at(second, t)[1:]])
    p, q = curve[0], curve[-1]
    u = np.array(first[1])-first[0]
    v = np.array(second[2])-second[3]
    if end == 0:
        u = np.array([0, u[1]])
    else:
        v = np.array([0, v[1]])
    u, v = u/np.linalg.norm(u), v/np.linalg.norm(v)
    steps = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(curve, axis=0), axis=1))])
    s = steps/steps[-1]
    for _ in range(12):
        b0, b1, b2, b3 = (1-s)**3, 3*s*(1-s)**2, 3*s*s*(1-s), s**3
        rest = curve-(b0+b1)[:, None]*p-(b2+b3)[:, None]*q
        m = np.concatenate([np.stack([b1*u[i], b2*v[i]], 1) for i in (0, 1)])
        (l, r), *_ = np.linalg.lstsq(m, np.concatenate([rest[:, 0], rest[:, 1]]), rcond=None)
        cubic = tuple(p), tuple(p+l*u), tuple(q+r*v), tuple(q)
        here = at(cubic, s)
        a, b, c, d = map(np.array, cubic)
        w = s[:, None]
        slope = 3*(1-w)**2*(b-a)+6*w*(1-w)*(c-b)+3*w*w*(d-c)
        s = np.clip(s-((here-curve)*slope).sum(1)/(slope**2).sum(1), 0, 1)
    return cubic


def settled(before, after):
    """Move the point at the side of a round to where the leaning curve stands upright.
    `before` holds the upright contours of all weights, `after` the leaning ones."""
    count = len(before[0])
    for i in range(count):
        j = (i+1) % count
        if any(len(c[i]) != 4 or len(c[j]) != 4 for c in before):
            continue
        # The sides of a round stand upright in the drawing.
        if any(abs(c[i][2][0]-c[i][3][0]) > .6 or abs(c[j][1][0]-c[j][0][0]) > .6 or
               abs(c[i][2][1]-c[i][3][1]) < 1 or abs(c[j][1][1]-c[j][0][1]) < 1 for c in before):
            continue
        cuts = [([t for t, axis in turns(c[i]) if axis == 0], [t for t, axis in turns(c[j]) if axis == 0])
                for c in after]
        for c, (a, b) in zip(after, cuts):
            if a and a[-1] > .4:
                one, two = splitCubicAtT(*c[i], a[-1]), c[j]
                c[i], c[j] = one[0], fitted(one[1], two, 0)
            elif b and b[0] < .6:
                one, two = c[i], splitCubicAtT(*c[j], b[0])
                c[i], c[j] = fitted(one, two[0], 1), two[1]
            else:
                continue
            x, y = c[i][3]
            c[i] = (*c[i][:2], (x, c[i][2][1]), (x, y))
            c[j] = ((x, y), (x, c[j][1][1]), *c[j][2:])
    return after


def lean(drawings, halves):
    """The contours of all weights, leaning. They match point for point."""
    before = [[firm(c) for c in d] for d in drawings]
    after = [[[tuple((x+(y-half)/RISE, y) for x, y in s) for s in c] for c in d]
             for d, half in zip(before, halves)]
    for group in range(len(before[0])):
        settled([d[group] for d in before], [d[group] for d in after])
    return after
