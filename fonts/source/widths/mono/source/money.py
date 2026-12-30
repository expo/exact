"""Currency and publishing signs, sharing lining figures' height and weight."""
from letters import G
from pen import Shape
from signs import enclosure, ring


def hryvnia(p):
    # A lighter, steeper spine than in S, with white on both sides of it.
    w = p.w
    a, d, r, t = w(52, 40), w(444, 460), w(84, 116), w(76, 106)
    x, y = w(56, 42), w(652, 648)
    u, v = w(102, 100), w(584, 550)
    px, py, qx, qy = w(337, 345), w(385, 376), w(195, 193), w(283, 266)
    out, back, low = (-1, -.72), (1, .72), 722-552
    s = Shape().M(x, y).toh(246, 722+p.O, .45, .5, .66).hv(d, 552, .59, .57)
    s.C(px, py, 'v', out, .62, .5).L(qx, qy).C(a+r, low-2, None, 'v', .5, .62)
    s.vh(250, t-p.O, .57, .58).frh(496-u, 722-v, .45, .7, .5).L(496-x+w(0, 4), 722-y)
    s.toh(250, -p.O, .45, .5, .66).hv(a, low, .59, .57)
    s.C(a+d-px, 722-py, 'v', back, .62, .5).L(a+d-qx, 722-qy)
    s.C(d-r, 554, None, 'v', .5, .62).vh(246, 722+p.O-t, .57, .58)
    return s.frh(u, v, .45, .7, .5)


def crossed(g, p):
    w = p.w
    # The rules end within the figures' own margins: ₴5 and ₩9 stay apart.
    edge, t = w(29, 18), w(26, 34)
    # Shorten the central arms to keep both cuts legible through W.
    a, b, c, d = w(29, 18), w(99, 112), w(144, 149), w(218, 211)
    y, v, e, k = w(98, 139), w(405, 397), w(112, 89), w(177, 182)
    won = Shape().poly(a, 722, b, 722, c, y, d, 539, 500-d, 539, 500-c, y,
                       500-b, 722, 500-a, 722, 500-e, 0, 500-k, 0,
                       250, v, k, 0, e, 0)
    a, b, c, y = w(79, 68), w(150, 159), w(162, 170), w(164, 181)
    naira = Shape().poly(a, 0, a, 722, c, 722, 500-b, y, 500-b, 722, 500-a, 722,
                         500-a, 0, 500-c, 0, b, 722-y, b, 0)
    for key, body, lift in [('₩', won, 0), ('₦', naira, 0), ('₴', hryvnia(p), w(8, 14))]:
        for y in (441+lift, 281-lift):
            body = body.join(Shape().box(edge, y-t, 500-edge, y+t))
        g[key] = body

    # Split the uprights through B and G, just as on the dollar.
    t = w(32, 43)
    g['₲'] = G['G'](p).join(Shape().box(263-t, 683, 263+t, 821)
                            .box(263-t, -98, 263+t, 34))
    g['₵'] = G['C'](p).join(Shape().box(282-t, -98, 282+t, 821))
    # Two lighter strokes, further from the heavy side of the C.
    a, b, t = w(162, 168), w(322, 328), w(44, 55)
    slash = Shape().poly(a, -58, b, 783, b+t, 783, a+t, -58)
    g['₡'] = G['C'](p).join(slash).join(slash.move(w(100, 98)))
    t = w(56, 76)
    bitcoin = G['B'](p)
    for x in (w(147, 133), w(275, 267)):
        bitcoin = bitcoin.join(Shape().box(x, 679, x+t, 829).box(x, -107, x+t, 34))
    g['₿'] = bitcoin
    g['₫'] = G['đ'](p) + Shape().box(30, -166, 456, -166+w(66, 90))
    h = w(77, 102)
    t = p.CS/2
    g['₸'] = (Shape().box(24, 722-h, 476, 722)
              .box(24, 546-h, 476, 546).box(250-t, 0, 250+t, 505))
    # Follow the exact edge of the P counter on the first bar.
    ruble = G['P'](p).move(w(13, 10))
    g['₽'] = ruble.join(Shape().box(edge, w(270, 256), 153, w(347, 360))
                       .box(edge, w(114, 91), w(394, 407), 187))

    # The Philippine peso has a deeper bowl than P. Both rules need
    # breathing room inside, even when the two outside walls are heavy.
    a, b, d, h = w(78, 62), w(158, 170), w(451, 471), w(226, 203)
    peso = (Shape().M(a, 0).L(a, 722, 249, 722)
            .hv(d, 485, .6, .58).vh(242, h, .58, .6).L(b, h, b, 0))
    peso.M(b, 297).L(241, 297).hv(d-w(81, 112), 481, .59, .57)
    peso.vh(246, w(651, 631), .57, .59).L(b, w(651, 631))
    t = w(23, 29)
    g['₱'] = peso.join(Shape().box(w(18, 10), 535-t, w(482, 490), 535+t)
                       .box(w(18, 10), 403-t, w(482, 490), 403+t))


def shekel(p):
    w = p.w
    a, b, c, d = w(23, 12), w(92, 98), w(276, 274), w(345, 360)
    top, end = w(578, 556), w(209, 223)
    arch = (Shape().M(a, 0).L(a, 649, 212, 649).hv(d, 480, .61, .59)
            .L(d, end, c, end, c, 474).vh(206, top, .61, .6).L(b, top, b, 0))
    return arch + arch.turn(500, 649)


def rupee(p):
    w = p.w
    a, b, y = w(55, 36), w(460, 474), w(655, 633)
    top, base = w(557, 550), w(492, 461)
    x, z = w(356, 379), w(272, 257)
    s = Shape().M(a, 722).L(b, 722, b, y, w(296, 324), y)
    s.B(w(331, 352), y-24, x-8, top+39, x-4, top)
    s.L(b-7, top, b-7, base, x, base)
    s.B(x-7, base-97, w(281, 299), w(314, 297), w(159, 209), w(308, 279))
    s.L(w(432, 453), 0, w(313, 287), 0, a+3, w(304, 295), a+3, w(375, 382),
        127, w(375, 382))
    s.B(212, w(375, 382), z-10, base-75, z, base)
    s.L(a, base, a, top, z-4, top)
    return s.B(z-14, top+61, 209, y, 134, y).L(a, y)


def lira(p):
    w = p.w
    a, b, t = w(97, 79), w(183, 199), w(69, 91)
    slash = Shape().poly(12, 301, 12, 301+t, 360, 484+t, 360, 484)
    base = (Shape().M(a, 722).L(b, 722, b, w(83, 114))
            .C(w(397, 371), 372, (1, .06), (.04, 1), .59, .57)
            .L(w(483, 491), 372).C(146, 0, (-.03, -1), 'h', .59, .57).L(a, 0))
    return base.join(slash).join(slash.move(0, 145))


def lari(p):
    w = p.w
    a, d = w(41, 27), w(456, 473)
    h, t = w(78, 104), w(54, 60)
    s = Shape().M(a, 0).L(a, 365).vh(259, 688, .61, .59).hv(d, 422, .58, .59)
    s.C(w(394, 416), 168, 'v', (-.57, -1), .56)
    s.L(w(321, 311), w(202, 211)).C(d-p.R, 418, (.55, 1), 'v', .53)
    s.vh(259, 688-h, .61, .59).hv(a+p.CS, 362, .6, .59)
    s.L(a+p.CS, h, w(474, 485), h, w(474, 485), 0)
    # The two strokes cross the arch and show their ends inside it.
    x, X, y = w(156, 164), w(283, 274), w(552, 516)
    return s.join(Shape().box(x, y, x+t, 802).box(X, y, X+t, 802))


def publishing(g, p):
    w = p.w
    a, b, d, y = w(14, 6), w(74, 87), w(276, 285), w(189, 266)
    n = Shape().poly(a, 0, a, 722, b+10, 722, d-b+a, y, d-b+a, 722,
                     d, 722, d, 0, d-b+a-10, 0, b, 722-y, b, 0)
    eye = ring(400, 458, w(86, 95), 153, w(48, 62), w(57, 73))
    g['№'] = n + eye + Shape().box(308, 163, 492, 163+w(60, 80))

    a, b, d = w(166, 150), w(215, 217), w(353, 364)
    lo, hi, bar = w(213, 208), w(509, 514), w(45, 60)
    y = w(315, 301)
    letter = (Shape().M(a, lo).L(a, hi, 255, hi).hv(d, 414, .6, .58)
              .vh(252, y, .58, .59).L(b, y, b, lo))
    letter.M(b, y+bar).L(252, y+bar).hv(d-(b-a)-2, 413, .59, .56)
    letter.vh(254, hi-bar, .56, .59).L(b, hi-bar)
    g['℗'] = enclosure(p) + letter

    # Take the M directly from the matching trademark.
    m = Shape()
    m.c = G['™'](p).c[1:]
    a, d, t = w(13, 5), w(179, 181), w(48, 65)
    s = Shape().M(a+21, 422).toh(94, 336+t, .4, .5, .7).hv(d-t, 444, .58, .56)
    s.C(85, 500, 'v', (-1, .62), .69, .48)
    s.C(a, 620, None, 'v', .48, .7).vh(102, 730, .56, .59)
    s.frh(d-4, 701, .42, .7, .5).L(d-25, 701-t)
    s.toh(104, 730-t, .42, .5, .7).hv(a+t, 625, .57, .56)
    s.C(111, 563, 'v', (1, -.62), .7, .48).C(d, 448, None, 'v', .47, .68)
    g['℠'] = s.vh(94, 336, .58, .61).frh(a-3, 371, .43, .72, .5) + m
    g['Ω'] = ('Ω',)


def draw(p):
    g = {}
    crossed(g, p)
    g['₪'], g['₹'] = shekel(p), rupee(p)
    g['₺'], g['₾'] = lira(p), lari(p)
    publishing(g, p)
    return g
