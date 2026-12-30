"""Arrows, keys, and the shapes of status lines."""
import math

import numpy as np

import pen
from pen import blob, clip, flipy, line, mirror, move, outline, poly, rev, rot180


def draw(k):
    arrows(k)
    keys(k)
    shapes(k)
    stars(k)


def inset(points, w):
    """The polygon that runs w inside another one."""
    p = [np.array(q, float) for q in points]
    if sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(p, p[1:] + p[:1])) < 0:
        p.reverse()
    lines = []
    for a, b in zip(p, p[1:] + p[:1]):
        d = (b - a) / np.linalg.norm(b - a)
        lines.append((a + np.array([-d[1], d[0]]) * w, d))
    out = []
    for (a, d), (b, e) in zip(lines[-1:] + lines[:-1], lines):
        t = ((b[0] - a[0]) * e[1] - (b[1] - a[1]) * e[0]) / (d[0] * e[1] - d[1] * e[0])
        out.append(a + d * t)
    return out


def hollow(points, w):
    return poly(*points) + [rev(poly(*inset(points, w))[0])]


def arrows(k):
    pick, bar, stem, zig, glyph, g = k.pick, k.bar, k.stem, k.zig, k.glyph, k.g
    AX = k.AX
    # The second head, bend or rail adds ink to an already short shaft.
    H, V = pick((.87, .93), (1.15, 1.26))
    w = pick(.88, 1.16)

    @glyph("↔")
    def _():
        tip = pick(8.12, 8.02)
        head = zig((tip - 2.12, AX + 2.68), (tip, AX), (tip - 2.12, AX - 2.68), w=pick(.82, 1.04))
        return bar(AX, 9.2 - tip, tip - .2, pick(.81, 1.04)) + head + mirror(head)

    @glyph("↕")
    def _():
        y = 4.85
        head = zig((1.75, y + 2.35), (4.5, y + 4.95), (7.25, y + 2.35), w=w)
        return stem(4.5, .3, 9.4, V) + head + flipy(head, y)

    @glyph("↗")
    def _():
        d = 3.05
        x, y = 4.5 + d, AX + d
        return (line(4.5 - d, AX - d, x - .45, y - .45, pick(.91, 1.23))
                + bar(y - H / 2, x - 4.1, x, H) + stem(x - V / 2, y - 4.1, y, V))

    @glyph("↖")
    def _(): return mirror(g("↗"))

    @glyph("↘")
    def _(): return flipy(g("↗"), AX)

    @glyph("↙")
    def _(): return rot180(g("↗"), 4.5, AX)

    @glyph("↵")
    def _():
        y = 2.75
        return (bar(y, 1.35, 7.35 + V / 2, H) + stem(7.35, y, 8.6, V)
                + zig((3.95, y + 2.85), (1.15, y), (3.95, y - 2.85), w=w))

    @glyph("↩")
    def _():
        y, top = 2.35, 6.95
        hook = k.stroke((1.4, y, "r"), (5.1, y, "r"), (.74, .72), (7.42, (y + top) / 2, "u"), (.72, .74),
                        (5.1, top, "l"), (3.6, top, "l"), weights=(V, H))
        return hook + zig((3.65, y + 2.55), (1.15, y), (3.65, y - 2.55), w=w)

    @glyph("↪")
    def _(): return mirror(g("↩"))

    @glyph("⇥")
    def _():
        return (bar(AX, .45, 5.7, H) + zig((3.4, AX + 2.65), (5.86, AX), (3.4, AX - 2.65), w=w)
                + stem(8.1, AX - 3.4, AX + 3.4, V))

    @glyph("⇒")
    def _():
        d, b = pick((1.2, .79), (1.34, 1.01))
        tip = pick(8.08, 7.96)
        head = zig((tip - 3.5, AX + 3.45), (tip, AX), (tip - 3.5, AX - 3.45), w=w)
        end = tip - d * 1.014                 # under the head, on its middle line
        return head + bar(AX + d, .75, end, b) + bar(AX - d, .75, end, b)

    @glyph("⇐")
    def _(): return mirror(g("⇒"))

    @glyph("⇔")
    def _():
        d, b = pick((1.05, .76), (1.17, .96))
        tip = pick(8.1, 8.)
        head = zig((tip - 2.47, AX + 3.), (tip, AX), (tip - 2.47, AX - 3.), w=pick(.79, 1.02))
        end = tip - d * 2.47 / 3.
        return head + mirror(head) + bar(AX + d, 9 - end, end, b) + bar(AX - d, 9 - end, end, b)

    def shift(base, top):
        return [(4.5, top), (8.6, top - 4.4), (6.45, top - 4.4), (6.45, base), (2.55, base), (2.55, top - 4.4),
                (.4, top - 4.4)]

    line_weight = pick(.88, 1.14)

    @glyph("⇧")
    def _(): return hollow(shift(.55, 9.6), line_weight)

    @glyph("⇪")
    def _(): return hollow(shift(2.35, 9.9), line_weight) + bar(.55 + line_weight / 2, 2.55, 6.45, line_weight)


def keys(k):
    pick, bar, stem, zig, glyph, g = k.pick, k.bar, k.stem, k.zig, k.glyph, k.g
    AX, H = k.AX, k.H
    w = pick(.9, 1.2)

    @glyph("⌃")
    def _(): return zig((1.05, AX - 1.75), (4.5, AX + 2.05), (7.95, AX - 1.75), w=pick(1., 1.39))

    @glyph("⌘")
    def _():
        a, c, e = pick((1.42, 2.55, 3.55), (1.36, 2.55, 3.6))
        v, h = pick((.82, .8), (1.06, 1.02))
        loop = pen.stroke((a, -.1, "u"), (a, c, "u"), (.6, .6), ((a + e) / 2, e, "r"), (.6, .6),
                          (e, (a + e) / 2, "d"), (.6, .6), (c, a, "l"), (-.1, a, "l"), weights=(v, h))
        right = loop + flipy(loop, 0.)
        return move(right + mirror(right, 0.), 4.5, AX)

    @glyph("⌥")
    def _():
        y = 3.05
        return (zig((.55, AX + y), (2.95, AX + y), (6.15, AX - y), (8.45, AX - y), w=pick(1., 1.36))
                + bar(AX + y, 5.35, 8.45, pick(1., 1.36)))

    @glyph("⌫")
    def _():
        d = pick(1.12, 1.2)
        frame = [(.2, AX), (2.95, AX + 3.4), (8.7, AX + 3.4), (8.7, AX - 3.4), (2.95, AX - 3.4)]
        half = line(5.3 - d, AX + d, 5.3 + d, AX - d, pick(.82, 1.08))
        return hollow(frame, w) + half + mirror(half, 5.3)

    @glyph("⎋")
    def _():
        # A ring that opens towards the arrow which leaves it.
        x, y, r = 4.75, 4.3, pick(3.75, 3.8)
        ring = k.roundel(x - r, y - r, x + r, y + r, w, w, .58, .58)
        corner = clip(ring, x1=x - .1, y0=y + .1)
        rest = clip(ring, y1=y + .1) + clip(ring, x0=x - .1)
        a, b = .5, 9.4
        return (rest + line(x + .55, y - .55, a + .75, b - .75, w) + bar(b - w / 2, a, a + 3.35, w)
                + stem(a + w / 2, b - 3.35, b, w))

    @glyph("⏎")
    def _():
        y = 3.3
        half = pick(2.24, 2.)                           # so wide that the white leaves the head cleanly
        frame = [(.25, y), (3.45, y + 3.75), (3.45, y + half), (5.05, y + half), (5.05, 9.6), (8.65, 9.6),
                 (8.65, y - half), (3.45, y - half), (3.45, y - 3.75)]
        return hollow(frame, pick(.88, 1.02))

    @glyph("⏏")
    def _(): return poly((.95, 2.45), (4.5, 8.3), (8.05, 2.45)) + bar(.35 + w / 2, .95, 8.05, w)

    @glyph("␣")
    def _():
        return (bar(H / 2, .85, 8.15) + stem(.85 + k.V / 2, 0, 3.1) + stem(8.15 - k.V / 2, 0, 3.1))


def shapes(k):
    pick, zig, glyph, g = k.pick, k.zig, k.glyph, k.g
    AX = k.AX
    r = 3.36
    w = pick(.92, 1.18)
    round_ = .6

    glyph("●")(lambda: blob(4.5, AX, 2 * r, t=round_))
    glyph("○")(lambda: k.roundel(4.5 - r, AX - r, 4.5 + r, AX + r, w, w, round_))
    glyph("◉")(lambda: k.roundel(4.5 - r, AX - r, 4.5 + r, AX + r, w * .84, w * .84, round_)
               + blob(4.5, AX, pick(3.6, 3.35), t=round_))

    def square(q): return [(4.5 - q, AX - q), (4.5 + q, AX - q), (4.5 + q, AX + q), (4.5 - q, AX + q)]

    glyph("■")(lambda: poly(*square(3.1)))
    glyph("□")(lambda: hollow(square(3.1), w))
    glyph("▪")(lambda: poly(*square(1.7)))
    glyph("▫")(lambda: hollow(square(1.7), pick(.7, .84)))

    def rhomb(q): return [(4.5 - q, AX), (4.5, AX - q), (4.5 + q, AX), (4.5, AX + q)]

    glyph("◆")(lambda: poly(*rhomb(3.85)))
    glyph("◇")(lambda: hollow(rhomb(3.85), w))

    q = 3.6
    up = [(-q, -q * .84), (q, -q * .84), (0., q * .96)]
    turns = {"▲△": lambda x, y: (x, y), "▼▽": lambda x, y: (-x, -y), "▶▷": lambda x, y: (y, -x),
             "◀◁": lambda x, y: (-y, x)}
    for (full, empty), turn in turns.items():
        points = [(4.5 + a, AX + b) for a, b in (turn(*p) for p in up)]
        glyph(full)(lambda points=points: poly(*points))
        glyph(empty)(lambda points=points: hollow(points, w))

    @glyph("❯")
    def _():
        return zig((3., AX + 3.75), (6.05, AX), (3., AX - 3.75), w=pick(1.2, 1.62), cap="hh")

    @glyph("❮")
    def _(): return mirror(g("❯"))

    @glyph("✕")
    def _():
        d = 3.
        half = line(4.5 - d, AX + d, 4.5 + d, AX - d, pick(1.12, 1.6))
        return half + mirror(half)

    @glyph("✗")
    def _():
        w = pick(1.08, 1.55)
        return line(1.55, 8.35, 7.15, 1.35, w) + line(7.95, 8.95, 1.35, 1.05, w)


def stars(k):
    pick, glyph = k.pick, k.glyph
    AX = k.AX

    def star(outer, inner):
        return [(4.5 + (inner if i % 2 else outer) * math.sin(i * math.pi / 5),
                 AX - .1 + (inner if i % 2 else outer) * math.cos(i * math.pi / 5)) for i in range(10)][::-1]

    glyph("★")(lambda: poly(*star(4.15, 1.85)))
    glyph("☆")(lambda: hollow(star(4.3, 2.0), pick(.74, .92)))

    @glyph("♥")
    def _():
        y = AX - 3.55
        half = outline((4.5, y), (3.55, y + 1.1, .75, y + 2.85, .75, y + 5.05), (.75, y + 6.35, 1.55, y + 7.05, 2.65, y + 7.05),
                       (3.5, y + 7.05, 4.15, y + 6.6, 4.5, y + 5.8))
        return half + mirror(half)
