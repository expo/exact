"""What the letters of another script are drawn with, in all four masters.

Everything here is upright. A letter is built from pairs of drawings, light and strong, and from
parts of the letters already there; `add` leans it for an italic. Every measure of the masters
lies on one line from light to strong, so one pair serves them all."""
from pathops import Path

from drawing import art, blend, box, cut, merge, p, put, shift as move

HALF = 265   # half the x-height
FAR = 3000


def tidy(path):
    """path without the points that a join leaves along a straight line, or right beside another.
    Light and strong can differ in those."""
    result = Path()
    for contour in path.contours:
        parts = [part for op, part in contour.segments if op != 'closePath']
        start, *parts = parts
        if parts[-1][-1] != start[0]:
            parts.append(start)
        changed = True
        while changed:
            changed = False
            for i, part in enumerate(parts):
                before, after = parts[i - 1][-1], parts[(i + 1) % len(parts)]
                near = max(abs(before[0] - part[-1][0]), abs(before[1] - part[-1][1])) < .05
                if len(part) == 1 and near:
                    parts[i - 1] = (*parts[i - 1][:-1], part[-1])
                elif not (len(part) == len(after) == 1 and between(before, part[0], after[0])):
                    continue
                del parts[i]
                changed = True
                break
        result.moveTo(*parts[-1][-1])
        for part in parts:
            draw = {1: result.lineTo, 2: result.quadTo, 3: result.cubicTo}[len(part)]
            draw(*(v for point in part for v in point))
        result.close()
    return result


def between(a, b, c):
    """Whether b lies on the straight line from a to c."""
    (x, y), (u, v) = (b[0] - a[0], b[1] - a[1]), (c[0] - a[0], c[1] - a[1])
    return x * u + y * v >= 0 and abs(x * v - y * u) < .05 * (abs(u) + abs(v))


class Frame:
    def __init__(self, weight, lean):
        """`weight` runs from 0, light, to 1, strong, and on to the Bold Italic."""
        self.weight, self.lean = weight, lean
        self.narrow = .97 if lean else 1    # the italics are a little narrower
        self.x = self.take((530, 540))      # x-height
        self.stem, self.bar = self.take((96, 141)), self.take((59, 82))
        self.capital, self.beam = self.take((97, 149)), self.take((74, 103))

    def take(self, pair):
        return blend(*pair, self.weight)

    def up(self, c):
        """The outline of c without its lean."""
        return art[c][1].transform(1, 0, -self.lean, 1, self.lean * HALF, 0)

    def add(self, c, width, *paths):
        put(c, width, tidy(merge(*paths)).transform(1, 0, self.lean, 1, -self.lean * HALF, 0))

    def copy(self, letters):
        """Letters that look the same: 'АA' draws А as A."""
        for new, old in letters.split():
            put(new, *art[old])

    def draw(self, pair, x=0):
        """One contour of a (light, strong) pair."""
        k = self.narrow
        return p(*(tuple(v * k + x if i % 2 == 0 else v for i, v in enumerate(s)) for s in self.take(pair)))

    def mark(self, c, above):
        """What c has above that height, with the middle of what is under it at 0."""
        g = self.up(c)
        under = self.below(g, above).bounds
        return move(self.above(g, above), -(under[0] + under[2]) / 2)

    def footed(self, g, source):
        """g with the foot of the last stroke of `source`, l or u, under its own last stroke."""
        def stroke(g, y):
            slab = self.above(self.below(g, y + 1), y).contours
            return max((part.bounds for part in slab), key=lambda b: b[2])[::2]

        def fork(g, x):
            """Where a curve meets the stroke that starts near x: the end of the white wedge."""
            white = min(cut(box(x - 60, 0, x + 30, 200), g).contours, key=lambda part: part.bounds[3])
            return max((q[-1] for _, q in white.segments if q), key=lambda point: (round(point[1]), -point[0]))

        a, b = stroke(g, 15)
        c, d = stroke(source, 330)
        x, wedge = fork(g, a)
        fill = []
        if x < a - 3:       # a stroke that leans at its end starts from the fork
            a = x + .5
            c = fork(source, c)[0] + .5
        else:               # one that does not lets the curve run on into the foot
            fill = [p((a + .4, wedge + .5), (a + .4, 236), (a + 40, 236), (a + 40, wedge + 44))]
        wide = (b - a - .6) / (d - c)     # a hair narrower, so that every weight joins alike
        foot = self.right_of(self.below(source, 240), c)
        return merge(cut(cut(g, box(a + .6, -FAR, FAR, 238)), box(a - .5, -FAR, FAR, wedge)), move(foot, a + .3 - wide * c, 0, wide), *fill)

    @staticmethod
    def above(g, y):
        return cut(g, box(-FAR, -FAR, FAR, y))

    @staticmethod
    def below(g, y):
        return cut(g, box(-FAR, y, FAR, FAR))

    @staticmethod
    def right_of(g, x):
        return cut(g, box(-FAR, -FAR, x, FAR))

    @staticmethod
    def left_of(g, x):
        return cut(g, box(x, -FAR, FAR, FAR))


def mirror(g, width):
    """g as in a mirror, in the same width."""
    return move(g, width, 0, -1)
