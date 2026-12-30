"""Keyboard symbols, stars and a text-weight cross."""
from math import sin, cos, pi

from draw import cut, hollow, join, mirror, outline, oval, poly, rect, turn


def command(g):
    w = g.w
    r, s = w(102, 112), w(60, 77)
    a = w(148, 146)
    x = a+r-s
    y = 310-(300-a)
    t = y+r-s
    loop = join(oval(a, y, r), rect(a, y, a+r, y+r))
    hole = join(oval(a, y, r-s), rect(a, y, x, t))
    loop = cut(loop, hole)
    pair = join(loop, mirror(loop))
    g['⌘'] = join(pair, turn(pair, y=310),
                  rect(x, t, x+s, 620-t), rect(600-x-s, t, 600-x, 620-t),
                  rect(x, t, 600-x, t+s), rect(x, 620-t-s, 600-x, 620-t))


def shifts(g):
    # The wings stop short of the cell's edge, for ⌘⇧K has no spaces.
    w = g.w
    t, x, edge = w(61, 79), w(170, 154), w(44, 34)
    for ch, base in (('⇧', 10), ('⇪', 146)):
        y, tip, peak = w(327, 316), w(20, 8), w(692, 712)
        arrow = hollow([(300, peak), (600-tip, y), (600-x, y), (600-x, base),
                        (x, base), (x, y), (tip, y)], t)
        g[ch] = cut(arrow, join(rect(-50, 0, edge, 600), rect(600-edge, 0, 650, 600)))
    g['⇪'] = join(g['⇪'], rect(x, 0, 600-x, t))


def keys(g):
    w = g.w
    g['⌃'] = poly(*w((37, 241, 300, 524, 563, 241, 504, 187, 300, 407, 96, 187),
                     (15, 243, 300, 552, 585, 243, 503, 168, 300, 388, 97, 168)))
    g['⌥'] = join(poly(*w((17, 495, 17, 570, 185, 570, 454, 125, 583, 125,
                          583, 50, 411, 50, 142, 495),
                         (5, 473, 5, 581, 204, 581, 466, 147, 595, 147,
                          595, 39, 396, 39, 134, 473))),
                  rect(w(316, 311), w(495, 473), w(583, 595), w(570, 581)))
    g['⌫'] = join(w("""
        M6 310 L192 540 L581 540 L581 80 L192 80 Z
        M87 310 L222 142 L517 142 L517 478 L222 478 Z""", """
        M0 310 L183 559 L597 559 L597 61 L183 61 Z
        M106 310 L228 145 L511 145 L511 475 L228 475 Z"""),
        cross(342, 310, w(106, 109), w(51, 72)))
    r, t = w(248, 265), w(69, 93)
    ring = cut(oval(320, 293, r), oval(320, 293, r-t))
    # Take out the whole quarter behind the arrow, clear of both its barbs.
    gap = rect(0, w(283, 268), w(329, 332), 650)
    g['⎋'] = join(cut(ring, gap), w("""
        M27 331 L27 584 L280 584 L280 515 L141 515
        L390 267 L341 218 L96 465 L96 331 Z""", """
        M13 317 L13 599 L280 599 L280 507 L171 507
        L409 267 L341 199 L108 434 L108 317 Z"""))
    # The same wings as on ⇧, lying on their side.
    x, end, low, high = w(276, 288), w(574, 588), w(92, 78), w(344, 358)
    t = w(61, 79)
    arrow = hollow([(w(20, 8), 218), (x, w(484, 504)), (x, high), (w(330, 324), high),
                    (w(330, 324), w(676, 690)), (end, w(676, 690)), (end, low),
                    (x, low), (x, w(-48, -68))], t)
    g['⏎'] = cut(arrow, join(rect(0, w(460, 474), 320, 600), rect(0, -200, 320, w(-24, -38))))
    t = w(70, 95)
    g['⏏'] = join(poly(35, 177, 300, 591, 565, 177), rect(35, 4, 565, 4+t))
    g['␣'] = join(rect(43, 0, 557, t), rect(43, 0, 43+t, 255), rect(557-t, 0, 557, 255))


def cross(x, y, arm, thickness):
    d = round(thickness * .7071)
    a = poly(x-arm, y+arm-d, x-arm+d, y+arm, x+arm, y-arm+d, x+arm-d, y-arm)
    return join(a, mirror(a, x))


def star(radius, inner):
    return poly(*(round(v) for i in range(10) for r in [inner if i % 2 else radius]
                  for v in (300+r*sin(i*pi/5), 288+r*cos(i*pi/5))))


def draw(g):
    w = g.w
    command(g)
    shifts(g)
    keys(g)
    g['★'] = star(w(285, 311), w(126, 152))
    g['☆'] = cut(star(w(303, 314), w(140, 153)), star(w(164, 137), w(76, 67)))
    g['♥'] = outline(w("""
        M300 36 C245 102 47 242 47 406 C47 489 102 548 180 548
        C235 548 275 514 300 464 C325 514 365 548 420 548
        C498 548 553 489 553 406 C553 242 355 102 300 36 Z""", """
        M300 14 C237 87 21 229 21 414 C21 510 82 568 168 568
        C227 568 275 532 300 478 C325 532 373 568 432 568
        C518 568 579 510 579 414 C579 229 363 87 300 14 Z"""))
    g['✕'] = cross(300, 310, w(240, 260), w(83, 115))
