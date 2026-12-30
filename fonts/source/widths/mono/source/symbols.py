"""Mathematics, keyboard and pictorial signs at text weight."""
from math import sin, cos, pi

from letters import G, dot
from pen import Shape, hollow
from signs import MID, ring


def sets(g, p):
    w = p.w
    a, t = w(60, 50), w(38, 51)
    s = Shape()
    for y in (117, MID, 503):
        s.box(a, y-t, 500-a, y+t)
    g['≡'] = s
    r = w(62, 79)
    g['∴'] = dot(250, 495, r) + dot(95, 125, r) + dot(405, 125, r)
    a, b, u = w(28, 14), w(111, 132), w(42, 57)
    bottom, top = w(64, 55), w(556, 565)
    g['∧'] = Shape().poly(a, bottom, 250-u, top, 250+u, top, 500-a, bottom,
                         500-b, bottom, 250, w(463, 430), b, bottom)
    g['∨'] = g['∧'].turn(500, 2*MID)
    a, k, h = w(53, 39), w(77, 106), w(557, 569)
    b = a+k
    g['∪'] = (Shape().M(a, h).L(b, h, b, 308).vh(250, w(128, 144), .6, .58)
              .hv(500-b, 308, .58, .6).L(500-b, h, 500-a, h, 500-a, 302)
              .vh(250, 2*MID-h-12, .6, .58).hv(a, 302, .58, .6))
    g['∩'] = g['∪'].turn(500, 2*MID)
    a, b, d, y = w(32, 20), w(109, 126), w(460, 474), w(80, 63)
    g['⊂'] = (Shape().M(d, y).L(257, y).hv(a, MID, .58, .57)
              .vh(257, 2*MID-y, .57, .58)
              .L(d, 2*MID-y, d, 2*MID-y-2*t, 262, 2*MID-y-2*t)
              .hv(b, MID, .58, .57).vh(262, y+2*t, .57, .58).L(d, y+2*t))
    g['⊃'] = g['⊂'].flip(500)
    g['∈'] = g['⊂'].join(Shape().box(76, MID-t, w(426, 438), MID+t))
    a, z = w(80, 64), w(75, 101)
    g['∉'] = g['∈'].join(Shape().poly(a, -52, 500-z-a, 672, 500-a, 672, a+z, -52).move(-16))
    r, t = w(216, 231), w(73, 98)
    a, z = w(14, 6), w(82, 108)
    g['∅'] = ring(250, MID, r, r, t, t).join(
        Shape().poly(a, 20, 500-z-a, 600, 500-a, 600, a+z, 20))
    g['∀'] = G['A'](p).turn(500, 671)
    g['∃'] = G['E'](p).flip(500).move(0, -51)
    g['∆'] = (('Δ', 0, -51),)


def double_arrow(p, both):
    w = p.w
    a, t = w(22, 12), w(30, 41)
    if both:
        tip, inside = w(493, 497), w(410, 386)
        u, v, rise, h = w(338, 331), w(287, 267), w(217, 225), w(181, 180)
    else:
        tip, inside = w(486, 494), w(402, 381)
        u, v, rise, h = w(300, 291), w(248, 219), w(235, 250), w(193, 194)
    head = Shape().poly(v, MID+h, u, MID+rise, tip, MID, u, MID-rise, v, MID-h, inside, MID)
    stem = Shape()
    for y in (MID-83, MID+83):
        stem.box(w(122, 141) if both else a, y-t, w(378, 359), y+t)
    arrow = head.join(stem)
    return arrow.join(head.flip(500)) if both else arrow


def arrows(g, p):
    w = p.w
    # True 45-degree diagonals. Ease the shaft out of the inside corner
    # with the small counter-slope of the family's diagonal arrows.
    a, b, t = w(38, 18), w(91, 91), w(72, 98)
    r = w(480, 491)
    y, x = r+60, r-t-(b-a)+4
    # Place both bends on the same diagonal, reflected about y=x+60.
    diag = Shape().poly(a, b+60, x, x+b-a+60, x-82, y-t, w(129, 113), y-t,
                        w(129, 113), y, r, y, r, w(189, 173), r-t, w(189, 173),
                        r-t, x-22, x+b-a, x+60, b, a+60)
    g['↗'], g['↖'] = diag, diag.flip(500)
    g['↙'], g['↘'] = diag.turn(500, 636), diag.flop(636)

    # The far end of the shaft turns up on both hooked arrows.
    a, u, v = w(19, 8), w(197, 203), w(246, 272)
    x, k, j = w(149, 181), w(195, 216), w(147, 145)
    y, t = 262, w(36, 49)
    d = w(476, 490)
    hook = Shape().M(a, y).L(u, y+k, v, y+j, x, y+t, 310, y+t)
    hook.hv(d-2*t, 435, .59, .57).vh(289, w(572, 556), .59, .56)
    hook.L(246, w(572, 556), 246, w(646, 656), 294, w(646, 656))
    hook.hv(d, 430, .58, .57).vh(315, y-t, .57, .58)
    g['↩'] = hook.L(x, y-t, v, y-j, u, y-k)
    g['↪'] = hook.flip(500)

    y, d = 220, w(465, 478)
    g['↵'] = Shape().poly(a, y, u, y+k+18, v, y+j+21, x, y+t, d-2*t, y+t,
                          d-2*t, 719, d, 719, d, y-t, x, y-t, v, y-j-21, u, y-k-18)
    d = w(479, 493)
    mid, lo, hi = w(232, 201), w(139, 110), w(194, 187)
    g['⇥'] = (Shape().poly(a, MID-t, a, MID+t, mid, MID+t, lo, w(480, 470),
                           hi, w(521, 526), w(351, 354), MID, hi, w(99, 94),
                           lo, w(140, 150), mid, MID-t).box(d-2*t, 38, d, 582))
    g['⇒'] = double_arrow(p, False)
    g['⇐'] = g['⇒'].flip(500)
    g['⇔'] = double_arrow(p, True)


def command(p):
    # Build the four loops around a square, using the same pen on the
    # three-quarter circles, the stems and the crossbars.
    w = p.w
    a, r, t = w(121, 115), w(86, 91), w(53, 66)
    y = MID-250+a
    x, k = a+r-t, y+r-t
    s = Shape().box(x, k, x+t, 620-k).box(500-x-t, k, 500-x, 620-k)
    s = s.join(Shape().box(x, k, 500-x, k+t).box(x, 620-k-t, 500-x, 620-k))
    outer = dot(a, y, r).join(Shape().box(a, y, a+r, y+r))
    inner = dot(a, y, r-t).join(Shape().box(a, y, x, k))
    loop = outer.cut(inner)
    for piece in [loop, loop.flip(500), loop.flop(620), loop.turn(500, 620)]:
        s = s.join(piece)
    return s


def shift(p, caps):
    # The wings stop short of the cell's edge, for ⌘⇧K has no spaces.
    w = p.w
    t, a, edge = w(55, 73), w(140, 123), w(36, 27)
    y, tip, h, b = w(307, 300), w(18, 7), w(684, 704), 146 if caps else 9
    s = hollow([(250, h), (500-tip, y), (500-a, y), (500-a, b), (a, b), (a, y), (tip, y)], t)
    s = s.cut(Shape().box(-50, 0, edge, 600).box(500-edge, 0, 550, 600))
    return s.box(a, 0, 500-a, t) if caps else s


def cross(x, y, r, t):
    d = round(t*.707107)
    arm = Shape().poly(x-r, y+r-d, x-r+d, y+r, x+r, y-r+d, x+r-d, y-r)
    return arm.join(arm.flip(2*x))


def keys(g, p):
    w = p.w
    g['⌘'] = command(p)
    g['⇧'], g['⇪'] = shift(p, False), shift(p, True)
    a, b, t = w(30, 14), w(85, 90), w(239, 242)
    g['⌃'] = Shape().poly(a, t, 250, w(504, 521), 500-a, t, 500-b, w(193, 179),
                         250, w(388, 369), b, w(193, 179))
    a, b, h, t = w(17, 6), w(156, 171), w(570, 578), w(73, 99)
    g['⌥'] = (Shape().poly(a, h-t, a, h, b, h, w(379, 388), 620-h+t,
                          500-a, 620-h+t, 500-a, 620-h, w(334, 323), 620-h,
                          w(112, 106), h-t).box(265, h-t, 500-a, h))

    a, b, d, t = w(7, 2), w(156, 153), w(484, 496), w(56, 73)
    y = w(214, 225)
    frame = Shape().poly(a, MID, b, MID+y, d, MID+y, d, MID-y, b, MID-y)
    hole = Shape().poly(a+t+15, MID, b+t/2, MID+y-t, d-t, MID+y-t,
                        d-t, MID-y+t, b+t/2, MID-y+t)
    g['⌫'] = frame.cut(hole) + cross(287, MID, w(92, 96), w(49, 63))

    a, k, y = w(20, 10), w(65, 85), w(564, 580)
    circle = ring(264, 293, w(211, 224), w(211, 224), k, k)
    # Take out the whole quarter behind the arrow, clear of both its barbs.
    gap = Shape().box(0, w(302, 297), w(296, 302), 650)
    arrow = Shape().poly(a, w(348, 343), a, y, 251, y, 251, y-k, w(124, 147), y-k,
                         w(338, 356), w(285, 286), w(292, 295), w(239, 225),
                         a+k, w(446, 425), a+k, w(348, 343))
    g['⎋'] = circle.cut(gap).join(arrow)

    # The same wings as on ⇧, lying on their side.
    x, v, r = w(230, 240), w(278, 270), w(477, 488)
    t, top, lo, hi = w(56, 74), w(676, 687), w(97, 83), w(339, 353)
    arrow = hollow([(w(17, 7), 218), (x, w(474, 494)), (x, hi), (v, hi), (v, top), (r, top),
                    (r, lo), (x, lo), (x, w(-38, -58))], t)
    g['⏎'] = arrow.cut(Shape().box(0, w(450, 464), 270, 600).box(0, -200, 270, w(-14, -28)))
    t, e = w(68, 92), w(25, 18)
    g['⏏'] = Shape().poly(e, 177, 250, 559, 500-e, 177).box(e, 4, 500-e, 4+t)
    a = w(37, 26)
    g['␣'] = Shape().poly(a, 0, a, 255, a+t, 255, a+t, t, 500-a-t, t, 500-a-t, 255,
                        500-a, 255, 500-a, 0)


def star(r, inner):
    return Shape().poly(*(round(v) for i in range(10) for d in [inner if i % 2 else r]
                          for v in (250+d*sin(i*pi/5), 288+d*cos(i*pi/5))))


def draw(p):
    w = p.w
    g = {}
    sets(g, p)
    arrows(g, p)
    keys(g, p)
    g['★'] = star(w(245, 259), w(112, 134))
    g['☆'] = star(w(254, 261), w(120, 135)).cut(star(w(135, 108), w(63, 53)))
    a, y, peak, tip = w(34, 16), w(400, 411), w(536, 562), w(42, 18)
    g['♥'] = (Shape().M(250, tip).B(198, tip+66, a, y-154, a, y)
              .vh(146, peak, .57, .56).frh(250, peak-73, .42, .62, .54)
              .toh(354, peak, .42, .54, .62).hv(500-a, y, .56, .57)
              .B(500-a, y-154, 302, tip+66, 250, tip))
    g['✕'] = cross(250, MID, w(205, 221), w(80, 109))
    return g
