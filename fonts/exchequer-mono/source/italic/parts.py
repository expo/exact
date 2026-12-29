"""Shared parts of the larger set: drawings written as formulas, bowls fitted to a box, composed letters."""
from draw import both, change, move, pair


class Sheet(dict):
    """The drawings by character or by name. Composed letters also remember their parts."""

    def __init__(self, drawings=()):
        super().__init__(drawings)
        self.parts = {}

    def __setitem__(self, key, drawing):
        self.parts.pop(key, None)
        super().__setitem__(key, drawing)

    def compose(self, key, *parts):
        """Parts are keys, or (key, dx, dy), which do not touch."""
        placed = [(p, 0, 0) if isinstance(p, str) else p for p in parts]
        self[key] = both(*(move(self[k], x, y) for k, x, y in placed))
        self.parts[key] = placed

    def share(self, letters, models):
        for letter, model in zip(letters, models, strict=True):
            self.compose(letter, model)


def twice(f):
    """f(w) writes the drawing for one weight, where w(regular, bold) picks a number.

    It returns the text of one drawing, or of several which are still to be joined.
    """
    regular, bold = f(lambda r, b: r), f(lambda r, b: b)
    if isinstance(regular, str):
        return pair(regular, bold)
    return [pair(r, b) for r, b in zip(regular, bold, strict=True)]


def line(*xy):
    points = list(zip(xy[::2], xy[1::2]))
    return 'M%f %f' % points[0] + ''.join(' L%f %f' % p for p in points[1:]) + 'Z'


def box(x, y, X, Y):
    return line(x, y, x, Y, X, Y, X, y)


def bounds(drawing, w):
    """The box around the nodes, which stand at the extremes of an upright drawing."""
    xs, ys = zip(*(points[-1][w] for c in drawing for _, points in c))
    return min(xs), min(ys), max(xs), max(ys)


def fit(drawing, regular, bold=None):
    """Stretch a drawing to the box x, y, X, Y."""
    boxes = regular, bold or regular

    def rule(a, b, w):
        x, y, X, Y = bounds(drawing, w)
        u, v, U, V = boxes[w]
        return u + (a - x) * (U - u) / (X - x), v + (b - y) * (V - v) / (Y - y)
    return change(drawing, rule)


def ring(model, regular, bold=None):
    """The bowl of o or O in another size. x, y, X, Y, weight at the side, weight at the top."""
    body, eye = model
    sizes = regular, bold or regular
    inner = [(x + s, y + t, X - s, Y - t) for x, y, X, Y, s, t in sizes]
    return both(fit([body], *(s[:4] for s in sizes)), fit([eye], *inner))


def pick(drawing, test):
    """The contours whose box in the Regular passes the test."""
    return [c for c in drawing if test(*bounds([c], 0))]
