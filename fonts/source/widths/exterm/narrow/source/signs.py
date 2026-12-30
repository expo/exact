"""Currency, punctuation, operators and the signs of trade."""
from pen import Line, bar, box, cut, down, flip, join, poly, shift, turn
from parts import bowl, cup, dot, post, ring, rule, size, slant

SHARED = dict(zip("\u00ad\u2010\u2011\u2015‚∆", "---—,Δ"))


def draw(f):
    punctuation(f)
    operators(f)
    money(f)
    trade(f)


def punctuation(f):
    put, p, g, v, h = f.put, f.p, f.paths, f.v, f.h
    w, b = p(58, 80), p(56, 75)
    arm = bar(w, 364, 436, 441, 513)
    put("¤", join(ring(87, 159, 413, 485, w, b, .6), arm, flip(arm),
                  down(arm, 644), turn(arm, 644)))
    put("¦", join(post(250, -83, 275, w), post(250, 439, 797, w)))
    put("„", shift(g["”"], y=-612), 8)
    a = p(68, 46)
    dagger = join(post(250, -82, 738, v), rule(487, a, 500-a, h))
    put("†", dagger)
    put("‡", join(dagger, rule(164, a, 500-a, h)))
    for ch, path in (("‹", bar(w, 336, 530, 158, 322, 336, 114)),
                     ("′", poly(180, 444, 248-b/4, 751, 248+b, 751, 180+w*.84, 444))):
        put(ch, path, 8)
    put("›", flip(g["‹"]), 8)
    put("″", join(shift(g["′"], -91), shift(g["′"], 91)), 8)
    t, d = p(41, 51), p(142, 152)

    def eye(x, y):
        return ring(x-d/2, y, x+d/2, y+234, t, t, .61)

    put("‰", join(eye(100, 486), eye(233, -6), eye(409, -6),
                  slant(43, 0, 328, 714, p(47, 57))), 8)


def operators(f):
    put, p, g, h, v, x = f.put, f.p, f.paths, f.h, f.v, f.x
    a, w = p(46, 30), p(59, 83)
    put("≡", join(*(rule(322+i*p(184, 191), a, 500-a, h) for i in (-1, 0, 1))))
    put("∴", join(*(dot(x, y, p(113, 135)) for x, y in ((250, 489), (97, 181), (403, 181)))))
    put("∧", poly(a-6, 72, 250-w/2, 589, 250+w/2, 589, 506-a, 72,
                  504-a-w, 72, 250, p(475, 437), a+w-4, 72))
    put("∨", down(g["∧"], 644))
    put("∪", cup(x, 500-x, 71, 581, 275, v, h))
    put("∩", down(g["∪"], 644))
    put("⊂", Line(500-a, 556).h(262).hv(a, 322, .736)
        .vh(262, 88, .736).h(500-a).v(88+h).h(260).hv(a+v, 322, .78)
        .vh(260, 556-h, .78).h(500-a).end())
    put("⊃", flip(g["⊂"]))
    put("∈", join(g["⊂"], rule(322, a+14, 459-a, h)))
    put("∉", join(g["∈"], slant(143, -22, 357, 666, p(52, 67))))
    put("∅", join(ring(a-6, 70, 506-a, 574, v, h, .6),
                  slant(47, 18, 453, 626, p(61, 79))))
    put("∀", down(g["A"]))
    put("∃", flip(g["E"]))
    put("∏", join(post(124, -92, 714, v), post(376, -92, 714, v), box(15, 714-h, 485, 714)))
    put("√", poly(13, 391, 13, 391-h, 85, 391-h, p(194, 171), -72, p(251, 259), -72,
                  p(482, 495), 786, p(416, 396), 786, 218, p(61, 120), 144, 391))
    t, b, e = p(55, 70), p(52, 68), p(26, 12)
    j = p(43, 57)
    outer = (Line(e, 322).vh(132, 162, .68).c(185, 162, 212, 204, 250, 322-j)
             .c(288, 204, 315, 162, 368, 162).hv(500-e, 322, .68)
             .vh(368, 482, .68).c(315, 482, 288, 440, 250, 322+j)
             .c(212, 440, 185, 482, 132, 482).hv(e, 322, .68).end())
    loop = (Line(250-j+7, 322).c(184, 277, 166, 162+b, 131, 162+b)
            .hv(e+t, 322, .66).vh(131, 482-b, .66)
            .c(166, 482-b, 184, 367, 250-j+7, 322).end())
    put("∞", cut(outer, loop, flip(loop)))


def money(f):
    put, p, g, v, h = f.put, f.p, f.paths, f.v, f.h
    a, z = p(11, 4), p(489, 496)
    w, b = p(54, 72), p(42, 56)

    def two(y, d=74):
        return join(rule(y-d, a, z, b), rule(y+d, a, z, b))

    # Make room for one crossbar and let the middle of W show above it.
    inset = p(55, 46)
    won = size(g["W"], inset, -6, 500-inset, 714)
    put("₩", join(won, post(250, 355, 500, p(50, 67)),
                  rule(355, a, z, p(52, 65))), 9)
    x, t = p(80, 70), p(52, 75)
    put("₦", join(poly(x, 0, x, 714, x+t, 714, 500-x-t, 148, 500-x-t, 714, 500-x, 714,
                      500-x, 0, 500-x-t, 0, x+t, 566, x+t, 0), two(357)), 9)
    put("₴", join(flip(g["S"]), two(357, 104)), 9)
    put("₱", join(box(x, 0, x+t, 714), bowl(x, 260, 500-x, 266, 714, t, w), two(488)), 9)
    put("₽", join(box(x, 0, x+v, 714), bowl(x, 268, 461, 326, 714, v, h),
                  box(a, 326, x+v, 326+h), rule(174, a, 323, w)))
    stem = slant(158, -66, 231, 780, p(37, 49))
    put("₡", join(g["C"], stem, shift(stem, 112)), 9)
    put("₵", join(g["C"], post(256, -77, 791, w)))
    put("₲", join(g["G"], post(248, 683, 799, w), post(248, -85, 28, w)))
    put("₫", join(size(g["đ"], 38, -6, 491, 663), rule(-121, 61, 454, w)))
    put("₿", join(g["B"], *(post(x, lo, hi, w) for x in (151, 273)
                           for lo, hi in ((677, 801), (-87, 38)))), 9)
    put("₸", join(box(41, 714-h, 459, 714), rule(514, 41, 459, h), post(250, 0, 514, v)))
    x, t = p(43, 24), p(53, 66)
    half = (Line(x, 0).v(639).h(212).hv(339, 491, .74).v(218)
            .h(339-t).v(491).vh(212, 639-t, .77).h(x+t).v(0).end())
    put("₪", join(half, turn(half, 639)))
    x, z = p(69, 52), p(443, 462)
    put("₹", join(bowl(x, 197, 382, 309, 714, v, w), box(x, 714-w, z, 714),
                  rule(525, x, z, w), slant(383, 0, 148, 343, p(79, 107))))
    arm = bar(w, 43, 363, 314, 508)
    put("₺", join(arm, shift(arm, y=-139),
        Line(131, 714).v(0).h(208).hv(458, 347, .76, .79).v(367).h(458-v)
        .v(346).vh(245, h, .82).h(131+v).v(714).end()))
    l, r = f.l, f.r
    put("₾", join(post(179, 605, 788, w), post(321, 605, 788, w),
        Line(r, 253).v(323).vh(250, 667, .76, .8).hv(l, 336, .76, .8)
        .vh(253, 0, .74).h(455).v(h).h(258).hv(l+v, 336, .8)
        .vh(250, 667-h, .8, .82).hv(r-v, 323, .8, .82).v(253).end()))


def trade(f):
    put, p = f.put, f.p
    a, b, w = p(28, 14), 270, p(52, 68)
    d = p(150, 202)
    put("№", join(poly(a, 0, a, 714, a+w, 714, b-w, d, b-w, 714, b, 714,
                      b, 0, b-w, 0, a+w, 714-d, a+w, 0),
                 ring(312, 276, 488, 556, p(44, 53), p(43, 52), .66, .7),
                 rule(176, 315, 485, p(46, 57))), 8)
    t, v, h = p(43, 50), p(50, 64), p(48, 60)
    put("℗", join(ring(8, 70, 492, 644, t, t, .66, .68),
                 box(159, 184, 159+v, 530), bowl(162, 266, 362, 313, 530, v, h, .7)), 8)
    a, z, w = 256, 486, p(39, 49)
    mid = (a+z)/2
    em = poly(a, 353, a, 714, a+w, 714, mid, 565, z-w, 714, z, 714, z, 353,
              z-w, 353, z-w, 627, mid+16, 490, mid-16, 490, a+w, 627, a+w, 353)
    put("™", join(em, box(11, 714-h, 218, 714), post(114, 353, 714, v)), 6)
    ess = (Line(209, 714).h(117).hv(14, 620, .73).vh(116, 534-h/2, .69)
           .hv(218-v, 442, .74).vh(110, 353+h, .71).h(16).v(353)
           .h(111).hv(218, 444, .72).vh(116, 534+h/2, .7)
           .hv(14+v, 622, .72).vh(118, 714-h, .73).h(209).end())
    put("℠", join(em, ess), 6)
