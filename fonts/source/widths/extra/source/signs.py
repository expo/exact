"""Signs for documents and apps: references, primes, arrows, shapes that sit with the small letters, and more keys."""
from math import cos, hypot, pi, sin

from pen import A, H, V, box, mirror, oval, shift, turn
from glyphs import CAP, X
from shared import disc, raw, scaled
from keys import T as LINE, arrow, back, quarter

SAME = {"\u00ad": "-", "\u2010": "-", "\u2011": "-", "\u2015": "—"}
LETTERS = "¦¯§¶†‡‰′″℗℠↔↕↖↗↘↙↪↵⇪⏎⏏␣■□▲▼◆○●★☆♥✓✗"
# Advances of the spaces. The figure space is as wide as a figure in a table, and the one for punctuation as a full stop.
SPACES = {"\u2002": 500, "\u2003": 1000, "\u2007": None, "\u2008": 204, "\u2009": 128, "\u200a": 64, "\u202f": 128}


def star(cx, cy, r, inner):
    points = [(r if i % 2 == 0 else r * inner, pi / 2 - i * pi / 5) for i in range(10)]
    return [(cx + length * cos(a), cy + length * sin(a)) for length, a in points]


def inset(points, t):
    """The white inside a straight-sided clockwise shape, t from its edges."""
    n, res = len(points), []
    for i in range(n):
        (ax, ay), (bx, by), (cx, cy) = points[i - 1], points[i], points[(i + 1) % n]
        u, v = (bx - ax, by - ay), (cx - bx, cy - by)
        p, q = (t / hypot(*u), t / hypot(*v))
        x1, y1, x2, y2 = bx + u[1] * p, by - u[0] * p, bx + v[1] * q, by - v[0] * q
        s = ((x2 - x1) * v[1] - (y2 - y1) * v[0]) / (u[0] * v[1] - u[1] * v[0])
        res.append((x1 + u[0] * s, y1 + u[1] * s))
    return back(res)


def arrow_both(w, reach):
    """An arrow with a head at either end, along the x axis."""
    # Open up the angles and balance the weight of the two heads.
    head = arrow(w, 0, reach, t=78)
    upper, lower = head[-3:], head[:4]               # from the shaft to the tip, and from the tip to the shaft
    return lower + [(w - x, y) for x, y in reversed(lower)] + [(w - x, y) for x, y in reversed(upper)] + upper


def references(G, M):
    G["¦"] = 212, [box(65, 400, 147, 830), box(65, -170, 147, 260)]
    G["¯"] = 306, [shift(M["macron"][0], 153)]
    half = [(314, 600), A(198, 648, None, 180, .5, .5), H(124, 584, .6, .6), A(218, 486, 270, 326, .6, .5), A(346, 318, 326, 270, .5, .6),
            A(236, 150, 270, 217, .6, .5), (180, 194), A(238, 300, None, 90, .5, .6), A(144, 398, 90, 146, .6, .5),
            A(12, 566, 146, 90, .5, .6), V(188, 728, .6, .6), A(314, 692, 0, None, .5, .5)]
    G["§"] = 402, [shift(k, 22) for k in (half, turn(half, 179, 300))]
    pilcrow = [(160, -120), (160, 314), H(0, 514, .6, .6), V(172, CAP, .6, .6), (388, CAP), (388, -120), (314, -120), (314, 640),
               (234, 640), (234, -120)]
    G["¶"] = 450, [shift(pilcrow, 22)]
    # Both daggers share the head and flared bar.
    head = [(224, 736), (218, 522), (350, 531), (350, 429), (218, 438)]
    side = head + [(212, -120)]
    G["†"] = 394, [shift(side + back([(350 - x, y) for x, y in side]), 22)]
    side = head + [(x, 616 - y) for x, y in reversed(head)]
    G["‡"] = 394, [shift(side + turn(side, 175, 308), 22)]
    w, percent = G["%"]
    G["‰"] = w + 316, percent + [shift(k, 316) for k in percent[3:5]]
    prime = [(0, 456), (70, CAP), (178, CAP), (72, 456)]
    G["′"] = 224, [shift(prime, 26)]
    G["″"] = 382, [shift(prime, 26), shift(prime, 184)]

    def small(b, k, x, y):
        return [scaled(s, k, dx=x, dy=y) for s in raw(G, b)[1]]

    G["℗"] = 720, G["©"][1][:2] + small("P", .56, 226, 158)
    G["℠"] = 574, small("S", .48, 12, 372) + small("M", .48, 240, 372)


def arrows(G):
    G["↔"] = 688, [shift(arrow_both(620, 164), 34, 336)]
    G["↕"] = 414, [shift(quarter(arrow_both(716, 168)), 207, -22)]
    t, size, leg = 84, 416, 268
    d = t * .35355                                   # half the stroke, measured along x and y
    b = size - t - 2 * d
    rising = [(0, 2 * d), (b, size - t), (size - leg, size - t), (size - leg, size), (size, size), (size, size - leg),
              (size - t, size - leg), (size - t, b), (2 * d, 0)]
    up = shift(rising, 34, 336 - size / 2)
    c = 34 + size / 2
    G["↗"], G["↙"] = (2 * c, [up]), (2 * c, [turn(up, c, 336)])
    G["↖"], G["↘"] = (2 * c, [mirror(up, c)]), (2 * c, [turn(mirror(up, c), c, 336)])


def keys(G):
    w, (hook,) = G["↩"]
    G["↪"] = w, [mirror(hook, w / 2)]
    y, h, e, q, w = 252, LINE / 2, LINE * 1.38, 172, 462
    G["↵"] = 536, [shift(k, 34) for k in (
        [(0, y), (q, y + q), (q + e, y + q), (e + h, y + h), (w - LINE, y + h), (w - LINE, 660), (w, 660), (w, y - h),
         (e + h, y - h), (q + e, y - q),
         (q, y - q)],)]
    enter = [(0, 256), (242, 520), (242, 362), (410, 362), (410, 690), (604, 690), (604, 150), (242, 150), (242, -8)]
    G["⏎"] = 678, [shift(k, 34) for k in (enter, inset(enter, LINE))]
    lock = [(0, 392), (255, 742), (510, 392), (386, 392), (386, 156), (124, 156), (124, 392)]
    G["⇪"] = 582, [shift(k, 36) for k in (lock, inset(lock, LINE), box(124, 0, 386, LINE))]
    G["⏏"] = 568, [shift(k, 34) for k in ([(0, 270), (250, 630), (500, 270)], box(0, 94, 500, 184))]
    G["␣"] = 476, [shift([(0, -70), (0, 130), (LINE, 130), (LINE, LINE - 70), (408 - LINE, LINE - 70), (408 - LINE, 130),
                          (408, 130), (408, -70)], 34)]


def shapes(G):
    """They sit with the small letters. Squares, circles and stars stay true, and are a little smaller than in the wide Extra."""
    m = X / 2
    G["■"] = 564, [box(36, 19, 528, 511)]
    G["□"] = 564, [box(36, 19, 528, 511), back(box(36 + LINE, 19 + LINE, 528 - LINE, 511 - LINE))]
    G["▲"] = 568, [[(28, 10), (284, 510), (540, 10)]]
    G["▼"] = 568, [[(28, 520), (540, 520), (284, 20)]]
    G["◆"] = 580, [[(28, m), (290, m + 280), (552, m), (290, m - 280)]]
    G["●"] = 606, [disc(303, m, 267)]
    G["○"] = 606, [disc(303, m, 267), oval(303 - 267 + LINE, m - 267 + LINE, 303 + 267 - LINE, m + 267 - LINE, .5523, hole=True)]
    G["★"] = 666, [star(333, 246, 318, .45)]
    G["☆"] = 666, [star(333, 246, 318, .45), back(star(333, 246, 160, .46))]
    G["♥"] = 588, [shift(k, 34) for k in (
        [(260, 0), A(0, 356, 142, 90, .5, .6), V(140, 536, .6, .6), A(260, 442, 0, 298, .6, .6), A(380, 536, 62, 0, .6, .6),
         H(520, 356, .6, .6),
         A(260, 0, 270, 218, .6, .5)],)]
    # strokes of the pen that end square, unlike those of x
    G["✓"] = 520, [shift([(0, 226), (82, 296), (196, 134), (398, 594), (478, 554), (240, -8), (188, -8)], 24)]
    G["✗"] = 516, [shift(k, 24) for k in ([(0, 486), (88, 566), (416, 62), (338, -8)], [(16, 38), (406, 602), (474, 542), (66, -6)])]


def add(G, M):
    references(G, M)
    arrows(G)
    keys(G)
    shapes(G)
    for c, w in SPACES.items():
        G[c] = w or G["zero.tnum"][0], []
