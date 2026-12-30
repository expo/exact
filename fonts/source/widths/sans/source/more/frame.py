"""What the added characters are drawn with.

A `Sheet` holds one of the four drawings, Regular or Bold, upright or italic, with the approved
letters already on it. Italics stand up here as well; they lean at the end, like the letters."""
import numpy as np
import pathops
from fontTools.agl import UV2AGL

from draw import roundel, shape as p
from italic import room
from italic.slope import still, turn

FAR = 3000


def name(c):
    return UV2AGL.get(ord(c), f'uni{ord(c):04X}') if len(c) == 1 else c


# ---- Contours as lists of points ---------------------------------------------
#
# A contour is a ring of steps. A step leads to its last point, as in the drawings: (x, y) is a
# line, (a, b, c, d, x, y) a curve.

def rings(path):
    found = []
    for contour in path.contours:
        steps = [tuple(v for q in pts for v in q) for op, pts in contour.segments if op != 'closePath']
        start, *steps = steps
        if not steps or not near(steps[-1][-2:], start):
            steps.append(start)
        found.append(steps)
    return found


def drawn(found):
    path = pathops.Path()
    for steps in found:
        path.moveTo(*steps[-1][-2:])
        for s in steps[:-1] if len(steps[-1]) == 2 else steps:
            {2: path.lineTo, 4: path.quadTo, 6: path.cubicTo}[len(s)](*s)
        path.close()
    return path


def near(a, b, by=.6):
    return abs(a[0]-b[0]) < by and abs(a[1]-b[1]) < by


def find(path, point):
    """The ring that passes a point, and where."""
    for steps in rings(path):
        for i, s in enumerate(steps):
            if near(s[-2:], point):
                return steps, i
    raise ValueError(f'no point at {point}')


def walk(path, first, last):
    """The steps from one point of a contour to another. The first is a line to where they begin."""
    steps, i = find(path, first)
    steps = steps[i:]+steps[:i]
    j = next(j for j, s in enumerate(steps) if near(s[-2:], last))
    return [steps[0][-2:], *steps[1:j+1]]


def regrow(path, first, last, steps):
    """The path with other steps in the place of the points from `first` to `last`."""
    out = []
    for ring in rings(path):
        i = next((i for i, s in enumerate(ring) if near(s[-2:], first)), None)
        if i is not None and any(near(s[-2:], last) for s in ring):
            ring = ring[i:]+ring[:i]
            j = next(j for j, s in enumerate(ring) if near(s[-2:], last))
            ring = [*steps, *ring[j+1:]]
        out.append(ring)
    return drawn(out)


def moved(steps, x, y=0, sx=1, sy=1):
    return [tuple(v*sy+y if i % 2 else v*sx+x for i, v in enumerate(s)) for s in steps]


def back(steps):
    """The same steps walked the other way."""
    points = [steps[0], *steps[1:]]
    out = [points[-1][-2:]]
    for before, s in zip(points[-2::-1], points[:0:-1]):
        end = before[-2:]
        out.append((*s[2:4], *s[:2], *end) if len(s) == 6 else end)
    return out


def mirrored(steps, x):
    """The steps seen in a mirror at x, walked the other way so that they still turn clockwise."""
    return back(moved(steps, 2*x, 0, -1))


# ---- Solid shapes --------------------------------------------------------------

def box(x0, y0, x1, y1):
    return p(x0, y0, (x0, y1), (x1, y1), (x1, y0))


def oval(x0, y0, x1, y1):
    return roundel((x0+x1)/2, (y0+y1)/2, (x1-x0)/2, (y1-y0)/2)


def merge(*paths):
    """One outline around all of them."""
    out = pathops.Path()
    for part in paths:
        out.addPath(part)
    before = len(list(out.contours)), abs(out.area)
    clean = pathops.Path()
    clean.addPath(out)
    clean.simplify(clockwise=True)
    if before[0] == len(list(clean.contours)) and abs(before[1]-abs(clean.area)) < 2:
        return out
    return tidy(clean)


def cut(body, *holes):
    for hole in holes:
        body = pathops.op(body, hole, pathops.PathOp.DIFFERENCE, clockwise=True)
    return tidy(body)


def tidy(path):
    """The path without the points that a join leaves along a straight line, or right beside another."""
    out = []
    for steps in rings(path):
        i = 0
        while i < len(steps):
            s, before, after = steps[i], steps[i-1][-2:], steps[(i+1) % len(steps)]
            if len(s) == 2 and near(before, s, .05):
                del steps[i]
                i = 0
            elif len(s) == len(after) == 2 and between(before, s, after):
                del steps[i]
                i = 0
            else:
                i += 1
        out.append(steps)
    return drawn(out)


def between(a, b, c):
    """Whether b lies on the straight line from a to c."""
    x, y, u, v = b[0]-a[0], b[1]-a[1], c[0]-a[0], c[1]-a[1]
    return x*u+y*v >= 0 and abs(x*v-y*u) < .05*(abs(u)+abs(v))


def edges(path):
    """How far the path reaches to the left and to the right at each whole height: a pair of
    arrays that `span` reads."""
    left, right = np.full(2*FAR, float(FAR)), np.full(2*FAR, -float(FAR))
    for steps in rings(path):
        here = steps[-1][-2:]
        for s in steps:
            q = np.array([*here, *s]).reshape(-1, 2)
            here, n = s[-2:], len(q)-1
            t = np.linspace(0, 1, min(n, 2)*int(np.ptp(q, axis=0).max())+3)[:, None]
            terms = {1: (1, 1), 2: (1, 2, 1), 3: (1, 3, 3, 1)}[n]
            line = sum(k*(1-t)**(n-i)*t**i*q[i] for i, k in enumerate(terms))
            rows = np.rint(line[:, 1]).astype(int)+FAR
            np.minimum.at(left, rows, line[:, 0])
            np.maximum.at(right, rows, line[:, 0])
    return left, right


def span(sides, low, high=None):
    """The outermost points between two heights."""
    rows = slice(int(low)+FAR, int(low if high is None else high)+FAR+1)
    return sides[0][rows].min(), sides[1][rows].max()


def gap(a, b):
    """The least distance between two outlines, as far as they are level with each other."""
    return (edges(b)[0]-edges(a)[1]).min()


# ---- The four drawings ------------------------------------------------------------

class Sheet:
    def __init__(self, f, upright, weights, bold, lean):
        """`f` is drawn on, `upright` the approved letters without italic changes, and `weights`
        the approved letters of both weights, for copies that lie between them."""
        self.f, self.upright, self.weights = f, upright, weights
        self.bold, self.lean = bold, lean

    def pick(self, *values):
        """The value for this drawing out of (Regular, Bold) or (Regular, Bold, Italic, Bold Italic)."""
        return values[self.bold+2*self.lean] if len(values) == 4 else values[self.bold]

    def up(self, c):
        return self.f[c][1]

    def width(self, c):
        return self.f[c][0]

    def add(self, c, width, *parts):
        self.f[c] = width, merge(*parts) if parts else None

    def copy(self, twins):
        """'ҮY һh' draws Ү as Y and һ as h."""
        for new, old in twins.split():
            self.f[new] = self.f[old]

    def dot(self, x, y, rx, ry=None):
        """A dot that stays round when the letter leans."""
        d = roundel(x, y, rx, ry or rx)
        return still(d, y) if self.lean else d

    def before(self, c):
        """How far an italic letter has been moved to the right within its width."""
        return room.before(c, self.bold) if self.lean else 0

    def after(self, c):
        return room.after(c, self.bold) if self.lean else 0

    def held(self, path, outside, inside=None):
        """A round shape held back from the slope of an italic."""
        return turn(path, outside, inside) if self.lean else path
