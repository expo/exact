"""Shared construction in Narrow's em. The arguments to bowl and cup are outer edges."""
from pen import Line, box, cut, oval, poly


def rule(y, left, right, h):
    return box(left, y-h/2, right, y+h/2)


def post(x, low, high, v):
    return box(x-v/2, low, x+v/2, high)


def slant(x, y, end, top, width):
    """A diagonal with level ends, width measured horizontally."""
    d = width/2
    return poly(x-d, y, x+d, y, end+d, top, end-d, top)


def ring(l, low, r, high, v, h, k=.745, j=None):
    j = j if j is not None else k
    return cut(oval(l, low, r, high, k, j),
               oval(l+v, low+h, r-v, high-h, k+.04, j+.04))


def bowl(x, m, r, low, top, v, h, k=.74):
    """The two curves of P and their straight runs, open at the stem."""
    y = (low+top)/2
    return (Line(x, top).h(m).hv(r, y, k).vh(m, low, k).h(x).v(low+h)
            .h(m).hv(r-v, y, k+.04).vh(m, top-h, k+.04).h(x).end())


def cup(l, r, bottom, top, bend, v, h):
    m = (l+r)/2
    return (Line(l, top).v(bend).vh(m, bottom, .76, .80)
            .hv(r, bend, .76, .80).v(top).h(r-v).v(bend+2)
            .vh(m, bottom+h, .82, .82).hv(l+v, bend+2, .82, .82).v(top).end())


def size(path, x0, y0, x1, y1):
    l, b, r, t = path.bounds
    sx, sy = (x1-x0)/(r-l), (y1-y0)/(t-b)
    return path.transform(sx, 0, 0, sy, x0-l*sx, y0-b*sy)


def dot(x, y, width, height=None, k=.68):
    a, b = width/2, (height or width)/2
    return oval(x-a, y-b, x+a, y+b, k)


def compose(face, key, *parts):
    """Reference earlier drawings with whole-unit offsets, never a scaled outline."""
    assert key not in face.components and key not in face.paths
    face.components[key] = [(part, 0, 0) if isinstance(part, str) else part for part in parts]
