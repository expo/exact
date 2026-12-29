"""The combining marks, and the smaller forms they take when two or more meet.

A plain mark fits over the lowercase and a .cap one over the capitals. Of two marks over
lowercase each is .short and they climb; over capitals they are .side by side. Three and
four share the width as .third and .quarter. Two marks below are a .pair.
"""
import numpy as np

import pen
from pen import bar, blob, cut, flipy, mirror, move, rot180, stem
from marks import (ACUTE, BELOW, BREVE, CARON, CEDILLA, CIRC, COMMA, DOTS, GRAVE, HIGH, HOOK, HORN, LOW, MACRON,
                   OGONEK, TILDE, small)

NARROW = [chr(c) for c in (0x318, 0x319, 0x31d, 0x31e, 0x31f, 0x320, 0x324, 0x325)]
ABOVE = [chr(c) for c in (*range(0x300, 0x316), 0x31a)]
UNDER = [chr(c) for c in (*range(0x316, 0x31a), *range(0x31c, 0x329))]
CEILING = 13.42                         # just under the top of the line

# Where the first mark of a row stands, how wide it may be, and the way to the next.
ROWS = {"side": (2.18, 1.64), "third": (1.62, 1.12), "quarter": (1.18, .88)}
STEPS = {"side": 4.64, "third": 2.88, "quarter": 2.213}


def name(mark, form=None):
    """A mark is its character; a form of it has a name."""
    return f"uni{ord(mark):04X}.{form}" if form else mark


def bounds(shape):
    p = np.concatenate([pen.bez(s, np.linspace(0, 1, 9)) if len(s) == 4 else np.array(s) for c in shape for s in c])
    return (*p.min(0), *p.max(0))


def fit(shape, x0, y0, x1, y1):
    a, b, c, d = bounds(shape)
    return pen.tf(shape, lambda x, y: (x0 + (x - a) * (x1 - x0) / (c - a), y0 + (y - b) * (y1 - y0) / (d - b)))


def seat(shape, y):
    """Moves a shape so that its foot is at y."""
    return move(shape, 0., y - bounds(shape)[1])


def above(k):
    """The marks over a lowercase letter that marks.py does not have."""
    pick, x = k.pick, 4.5
    w = pick(.88, 1.14)
    upright = seat(k.m.comma(x), LOW + .12)
    turned = seat(rot180(upright), LOW + .12)
    return {
        "\u0305": bar(LOW + .75, 0., 9., pick(.9, 1.16)),
        "\u030d": stem(x, LOW + .1, LOW + 2.6, w),
        "\u030e": stem(x - 1.05, LOW + .1, LOW + 2.6, w) + stem(x + 1.05, LOW + .1, LOW + 2.6, w),
        "\u030f": mirror(k.m.double(x, LOW)),
        "\u0310": k.m.breve(x, LOW) + blob(x, LOW + 2.62, pick(1.4, 1.62)),
        "\u0311": flipy(k.m.breve(x, LOW), LOW + 1.15),
        "\u0312": turned,
        "\u0313": upright,
        "\u0314": mirror(upright),
        "\u0315": move(upright, 2.9),
        "\u031a": bar(LOW + 2.15, 4.7, 7.6, w) + stem(7.6 - w / 2, LOW + .5, LOW + 2.15 + w / 2, w),
    }


def under(k):
    """The marks below a letter, drawn round the middle of the cell."""
    pick, x, y = k.pick, 4.5, -2.05
    w = pick(.82, 1.05)
    d = pick(1.85, 1.95)
    tack = bar(y, x - d, x + .6, w) + stem(x + .6, y - 1.25, y + 1.25, w)
    up = bar(y - .85, x - d, x + d, w) + stem(x, y - .9, y + 1.1, w)
    ring = k.roundel(x - 1.35, y - 1.2, x + 1.35, y + 1.2, pick(.76, .94), pick(.74, .9), .6, .62)
    hook = pen.stroke((x, .1, "d"), (x, -1.3, "d"), (.7, .66), (x + 1.35, -2.75, "r"), (x + 1.65, -2.75, "r"),
                      weights=(w, w))
    return {
        "\u0316": small(k, GRAVE, x - 1.3, -3.1, x + 1.3, -.95),
        "\u0317": small(k, ACUTE, x - 1.3, -3.1, x + 1.3, -.95),
        "\u0318": tack,
        "\u0319": mirror(tack),
        "\u031c": move(cut(ring, pen.box(x + .1, y - 2, x + 3, y + 2)), .65),
        "\u031d": up,
        "\u031e": flipy(up, y),
        "\u031f": bar(y, x - 1.6, x + 1.6, w) + stem(x, y - 1.3, y + 1.3, w),
        "\u0320": bar(y, x - d, x + d, w),
        "\u0321": hook,
        "\u0322": mirror(hook),
        BELOW: k.m.below(x),
        "\u0324": blob(x - 1.45, y, pick(1.42, 1.66)) + blob(x + 1.45, y, pick(1.42, 1.66)),
        "\u0325": ring,
        COMMA: k.m.comma(x),
        CEDILLA: k.cedilla(x - .15),
        OGONEK: k.m.ogonek(x),
    }


# Marks that small() can draw into any box at full weight. The rest are only narrowed.
STEADY = {ACUTE, GRAVE, CIRC, CARON, BREVE, TILDE, HOOK, MACRON, DOTS}


def draw(k):
    glyph, x = k.glyph, 4.5
    others = above(k)
    lower = {c: k.mark[c](x, LOW) if c in k.mark else others[c] for c in ABOVE}
    for c in ABOVE:
        shape = lower[c]
        glyph(name(c))(lambda shape=shape: shape)
        a, b, right, top = bounds(shape)
        height = top - b
        if c in k.mark:
            high = k.mark[c](x, HIGH, True)
        else:
            foot = HIGH + (b - LOW)
            high = fit(shape, a, foot, right, min(CEILING, foot + height))
        left, foot, edge, tip = bounds(high)
        if foot < 11.05:
            high = fit(high, left, 11.05, edge, min(CEILING, tip + 11.05 - foot))
        glyph(name(c, "cap"))(lambda high=high: high)
        half = min((right - a) / 2 * .92, 2.35)
        middle = x if c != "\u0315" else 7.2
        rise = min(height, 1.95)

        def form(tag, box, w):
            if c == TILDE and tag == "quarter":
                w *= .66                                # its two bends have no more room
            made = small(k, c, *box, w) if c in STEADY else fit(shape, *box)
            glyph(name(c, tag))(lambda: made)

        form("short", (middle - half, 8.4, middle + half, 8.4 + rise), k.pick(.8, .98))
        low, tip = max(foot, 11.05), min(tip, 12.98)
        for tag, (at, limit) in ROWS.items():
            half = min((right - a) / 2, limit)
            form(tag, (at - half, low, at + half, tip), k.pick(.73, .86) if tag == "side" else k.pick(.62, .74))
    for c, shape in under(k).items():
        glyph(name(c))(lambda shape=shape: shape)
        a, b, right, top = bounds(shape)
        half = min((right - a) / 2, 1.6)
        pair = fit(shape, 2.5 - half, b, 2.5 + half, top)
        glyph(name(c, "pair"))(lambda pair=pair: pair)
        if c in NARROW:
            # On a short return there is less room than under a plain bowl.
            slim = fit(shape, x - 1.15, b, x + 1.15, top)
            glyph(name(c, "narrow"))(lambda slim=slim: slim)
    glyph(name(HORN))(lambda: k.m.horn(k.pick(6.75, 6.75), k.pick(6., 5.95)))
    glyph(name(BELOW, "small"))(lambda: blob(x, -2.62, k.pick(1.35, 1.55), k.pick(1.25, 1.4)))
    glyph(name(BELOW, "tail"))(lambda: blob(x, -2.14, k.pick(1.52, 1.66), k.pick(1.44, 1.55)))
    # The j has no bowl to carry an ogonek. Continue its short return
    # around to the left, with the open tip just below the end of the j.
    glyph(name(OGONEK, "tail"))(lambda: fit(k.m.ogonek(x), x - 2.82, -3.44, x + .34, -1.88))
