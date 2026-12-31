"""Money. Through strokes on open letters, short strokes on B, and light bars across."""
from math import cos, radians, sin

from pen import A, H, V, box, oval, shift, turn
from glyphs import CAP, CL, K
from shared import put, raw
from cyrillic import hc

LETTERS = "¢¤₡₦₩₪₫₱₲₵₸₹₺₾₿"


def struck(G):
    """Cross the open counters. The bar in G stands to the left of its spur."""
    w, cs = raw(G, "c")
    put(G, "¢", w, cs + [box(205, -106, 267, 636)])
    w, cs = raw(G, "C")
    put(G, "₵", w + 24, cs + [box(254, -96, 322, 812)])

    # Thin both sides of G slightly so the vertical has air on each side.
    guarani = [(552, 391), (552, 54), A(302, -12, None, 180, .5, .5), H(31, 356, .58, .58),
               V(302, 728, .58, .58), A(529, 682, 0, None, .5, .5), (529, 573),
               A(337, 640, None, 180, .5, .5), H(144, 360, .58, .58), V(333, 76, .58, .58),
               A(440, 95, 0, None, .5, .5), (440, 305), (366, 305), (366, 391)]
    put(G, "₲", 600, [guarani, box(230, -96, 292, 812)])

    # Open the bowl and extend both terminals past the double stroke.
    colon = [(294, CAP + 12), A(518, 682, 0, None, .5, .5), (518, 571), A(330, 640, None, 180, .5, .5),
             H(144, 360, .58, .60), V(330, 76, .58, .58), A(518, 137, 0, None, .5, .5),
             (518, 41), A(294, -12, None, 180, .5, .5), H(31, 356, .58, .58), V(294, CAP + 12, .58, .58)]
    slashes = [[(x, -96), (x + 168, 812), (x + 220, 812), (x + 52, -96)] for x in (154, 288)]
    put(G, "₡", 562, [colon] + slashes)
    w, cs = raw(G, "B")
    ticks = [box(x, y, x + 62, y + 124) for x in (145, 253) for y in (-92, CAP - 32)]
    put(G, "₿", w, cs + ticks)


def barred(G):
    """Light bars across."""
    _, cs = raw(G, "P")
    put(G, "₱", 536, [shift(k, 18) for k in cs + [box(CL - 52, 522, 510, 574), box(CL - 52, 416, 510, 468)]])
    n = [(0, 0), (0, CAP), (114, CAP), (402, 226), (402, CAP), (486, CAP), (486, 0), (372, 0), (84, 474), (84, 0)]
    put(G, "₦", 600, [shift(k, 57) for k in (n, box(-46, 398, 532, 450), box(-46, 266, 532, 318))])
    # Open the valleys and lighten the diagonals under the two bars.
    w = [(0, CAP), (96, CAP), (198, 132), (308, CAP), (397, CAP), (508, 132), (610, CAP), (680, CAP),
         (546, 0), (454, 0), (342, 584), (238, 0), (148, 0)]
    put(G, "₩", 800, [shift(k, 44) for k in (w, box(-20, 406, 700, 456), box(-20, 260, 700, 310))])
    d = raw(G, "đ")
    put(G, "₫", d[0], d[1] + [box(50, -150, 414, -76)])
    put(G, "₸", 425, [box(14, CAP - 80, 411, CAP), box(14, CAP - 222, 411, CAP - 142), box(212.5 - K / 2, 0, 212.5 + K / 2, CAP - 180)])
    put(G, "₹", 408, [shift(k, 20) for k in (
        [(0, 340), (0, 400), (130, 400), H(222, 522, .6, .6), V(126, 640, .6, .6), (0, 640), (0, CAP), (378, CAP), (378, 640), (302, 640),
         A(347, 512, 310, 270, .5, .6), A(204, 324, 270, 196, .6, .5), (376, 0), (236, 0)], box(0, 486, 378, 558))])
    bar = [(0, 268), (0, 340), (312, 474), (312, 402)]
    put(G, "₺", 536, [shift(k, 18) for k in (
        [(74, 0)] + hc(74) + [(195, 90), H(340, 300, .61, .61), (340, 334), (455, 334), (455, 290), V(222, 0, .61, .61)],
        bar, shift(bar, 0, 134))])


def drawn(G):
    """The shekel, the lari and the sign for any currency."""
    hook = [(0, 0), (0, CAP), (222, CAP), H(372, 524, .61, .61), (372, 236), (288, 236), (288, 520), V(214, 630, .61, .61),
            (96, 630), (96, 0)]
    put(G, "₪", 596, [shift(k, 38) for k in (hook, turn(hook, 260, CAP / 2))])
    put(G, "₾", 564, [shift(k, 26) for k in (
        [(233, 0), H(0, 292, .61, .61), V(256, 594, .61, .61), H(512, 296, .61, .61),
         (512, 246), (400, 246), (400, 290), V(256, 506, .61, .61), H(112, 290, .61, .61),
         V(233, 86, .61, .61), (500, 86), (500, 0)],
        box(160, 358, 222, 726), box(290, 358, 352, 726))])
    c, m, arms = 184, 336, []
    for a in (50, 130, 230, 310):
        u, v = cos(radians(a)), sin(radians(a))
        arms.append([(c + u * r - v * t, m + v * r + u * t) for r, t in ((112, -34), (112, 34), (222, 34), (222, -34))])
    put(G, "¤", 2 * c, arms + [oval(c - 136, m - 156, c + 136, m + 156, .5523), oval(c - 72, m - 92, c + 72, m + 92, .5523, hole=True)])


def add(G, M):
    struck(G)
    barred(G)
    drawn(G)
