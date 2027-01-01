"""Smaller copies of characters, in strokes that hold their weight.

A copy is the character itself, blended further towards the strong drawing and then made small."""
from functools import cache
from importlib import import_module

from pathops import Path

import drawing
from drawing import art, blend, drawn, record, replay
from frame import HALF
from variable import contours


@drawn
def trace(*shapes):
    """Several contours as they run, so that those inside another cut a hole in it."""
    path = Path()
    for start, *segments in shapes:
        path.moveTo(*start)
        for s in segments:
            (path.lineTo if len(s) == 2 else path.cubicTo)(*s)
        path.close()
    return path


@cache
def blended(leans, part, t):
    """The characters of one part of the masters, a fraction t of the way from light to strong."""
    kept, tape = dict(art), drawing.tape
    masters = ('italic', 'bold_italic') if leans else ('regular', 'bold')
    light, strong = (getattr(import_module(f'{master}.{part}'), part) for master in masters)
    try:
        with record() as a:
            light()
        with record() as b:
            strong()
        with replay([blend(x, y, t) for x, y in zip(a, b)]):
            light()
            return dict(art)
    finally:
        art.clear()
        art.update(kept)
        drawing.tape = tape


def turned(a, b):
    """Contour b, starting where a does."""
    def apart(c):
        return sum(abs(p - q) for (_, x), (_, y) in zip(a, c) for u, v in zip(x, y) for p, q in zip(u, v))
    return min((b[i:] + b[:i] for i in range(len(b))), key=apart)


def echo(f, part, c, strength, size, high=None):
    """A copy of c on the baseline, without its lean: the width, and the outline. `strength` is how
    far it is blended in a light master, and how much further in a strong one. `size` is its scale
    across, and `high` that upwards."""
    base, gain = strength
    high = high or size
    # The strong italic is drawn as heavy as the Bold, the strong upright less so.
    unit = 1.3 if f.lean else 1
    (w0, light), (w1, strong) = (blended(bool(f.lean), part, (base + gain * w) / unit)[c] for w in (0, unit))
    first = contours(light)
    second = [turned(a, b) for a, b in zip(first, contours(strong))]
    if [*map(len, first)] != [*map(len, second)]:
        raise ValueError(f'{c} has other points at strength {strength}')
    width, chosen = (w1, second) if f.weight else (w0, first)

    def flat(points):
        return tuple(v for x, y in points for v in ((x - f.lean * (y - HALF)) * size, y * high))

    shapes = []
    for a, b, contour in zip(first, second, chosen):
        lines = [x and y for (x, _), (y, _) in zip(a, b)]
        shapes.append((flat(contour[0][1][:1]), *(flat(s[-1:] if line else s[1:]) for (_, s), line in zip(contour, lines))))
    return width * size, trace(*shapes)
