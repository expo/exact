"""What the added alphabets share: how a letter is taken off the sheet and put on it."""
from fontTools import agl
from pen import shift, oval, A, C, H, V
from glyphs import AIR


def called(c):
    """Glyph name of a character, as in Extra."""
    return agl.UV2AGL.get(ord(c), "uni%04X" % ord(c))


def raw(G, c):
    """A finished letter in the measures it was drawn in, without the air make() added."""
    w, cs = G[c]
    return w - AIR, [shift(k, -(AIR // 2)) for k in cs]


def put(G, c, w, cs):
    """A new letter, with the same air round it as the others."""
    G[c] = w + AIR, [shift(k, AIR // 2) for k in cs]


def scaled(steps, kx, ky=None, dx=0, dy=0):
    """The contour scaled about the origin, then moved. Only for small figures and marks: it changes the strokes too."""
    ky = kx if ky is None else ky; r = []
    for s in steps:
        if isinstance(s, tuple): r.append((s[0] * kx + dx, s[1] * ky + dy))
        elif isinstance(s, (H, V)): r.append(type(s)(s.x * kx + dx, s.y * ky + dy, s.a, s.b))
        elif isinstance(s, A): assert kx == ky; r.append(A(s.x * kx + dx, s.y * ky + dy, s.p, s.q, s.a, s.b))
        else: r.append(C(*[v * (ky if i % 2 else kx) + (dy if i % 2 else dx) for i, v in enumerate(s.p)]))
    return r


def disc(cx, cy, r): return oval(cx - r, cy - r, cx + r, cy + r, .5523)
