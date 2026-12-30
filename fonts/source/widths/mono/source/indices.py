"""Complete the two optical sizes used in ¹²³ and ¼½¾."""
from pen import Shape
from small import one, three, denominator_two


def zero(p):
    w = p.w
    a, t, h = w(111, 96), w(71, 95), w(60, 81)
    return (Shape().oval(a, -10, 500-a, 422, 6, 12, .578, .59)
            .oval(a+t, -10+h, 500-a-t, 422-h, 7, 14, .58, .6, hole=True))


def four(p):
    w = p.w
    a, b, c, d = w(91, 76), w(277, 267), w(343, 358), w(407, 421)
    h, y = w(60, 81), w(102, 87)
    return Shape().poly(a, y, a, y+h-5, w(226, 209), 421, w(287, 296), 394,
                        w(170, 184), y+h, b, y+h, b, 282, c, 288, c, y+h,
                        d, y+h, d, y, c, y, c, 0, b, 0, b, y)


def five(p, tiny=False):
    w = p.w
    if tiny:
        l, r, x, h = w(8, 4), w(205, 214), 104, 368
        t, b = w(59, 76), w(55, 70)
    else:
        l, r, x, h = w(117, 102), w(384, 398), 249, 412
        t, b = w(69, 94), w(62, 83)
    s = Shape().M(l+t*.5, b*1.55).toh(x-5, b-10, .43, .5, .69)
    s.hv(r-t, h*.32, .6, .57).vh(x-6, h*.52, .58, .59)
    s.frh(l+34, h*.47, .45, .72, .5).L(l+9, h*.51, l+23, h, r-16, h,
                                         r-16, h-b, l+17+t, h-b, l+11+t, h*.5+b)
    s.toh(x+10, h*.52+b, .43, .55, .71).hv(r, h*.32, .59, .57)
    return s.vh(x-3, -10, .57, .6).frh(l, b*.72, .45, .72, .5)


def six(p):
    w = p.w
    a, b, t = w(113, 97), w(392, 406), w(69, 93)
    left = a+t
    s = Shape().M(w(353, 369), w(364, 348))
    s.C(left+4, w(201, 221), (-1, -.15), (-.22, -1), .55, .57)
    s.toh(w(279, 293), w(258, 262), .42, .5, .65)
    s.hv(b, 130, .59, .58).vh(256, -10, .57, .58).hv(a, 171, .59, .59)
    s.C(w(342, 353), 424, 'v', (1, .13), .58, .59)
    y = w(146, 156)
    s.M(left, y).C(256, w(48, 66), (.07, -1), 'h', .6, .59)
    s.hv(b-t, 126, .57, .58).vh(260, w(203, 191), .58, .6)
    return s.frh(left, y, .41, .67, .5)


def seven(p, tiny=False):
    w = p.w
    if tiny:
        a, b, top, bar = w(8, 4), w(208, 215), 369, w(56, 73)
        x, t = 74, w(63, 79)
    else:
        a, b, top, bar = w(116, 100), w(384, 400), 412, w(62, 85)
        x, t = w(212, 208), w(73, 98)
    return (Shape().M(a, top-bar).L(a, top, b, top, b, top-bar+7)
            .C(x+t/2, 0, (-.62, -1), (-.19, -1), .49, .56).L(x-t/2, 0)
            .C(b-t, top-bar, (.18, 1), (.62, 1), .58, .54))


def eight(p, tiny=False):
    w = p.w
    if tiny:
        x, r, h = 392, w(100, 104), 369
        t, bar, gap = w(60, 73), w(54, 67), w(50, 62)
    else:
        x, r, h = 250, w(135, 151), 412
        t, bar, gap = w(67, 89), w(55, 73), w(51, 77)
    y, a, b = h/2, x-r, x+r
    neck = r*w(.43, .49)
    s = Shape().M(x-neck, y+2)
    s.C(a+14, h*.74, (-2, 1), 'v', .51, .63).vh(x+3, h+10, .57, .59)
    s.hv(b-13, h*.76, .59, .57).C(x+neck, y+6, 'v', (-2, -1), .64, .51)
    s.C(b, h*.27, (2.4, -1), 'v', .52, .65).vh(x-2, -10, .57, .6)
    s.hv(a, h*.25, .59, .57).C(x-neck, y+2, 'v', (2.4, 1), .65, .51)
    s.M(x+10, y+gap/2).C(b-t-8, h*.745, (2, 1), 'v', .54, .6)
    s.vh(x+2, h+10-bar, .57, .59).hv(a+t+8, h*.745, .59, .57)
    s.C(x+10, y+gap/2, 'v', (2.5, -1), .6, .48)
    s.M(x-10, y-gap/2).C(a+t, h*.25, (-2, -1), 'v', .51, .62)
    s.vh(x-1, bar-10, .57, .6).hv(b-t, h*.266, .6, .57)
    return s.C(x-10, y-gap/2, 'v', (-2.5, 1), .6, .51)


def fractions(g, p):
    w = p.w
    a, b = w(39, 24), w(103, 112)
    g['fraction.bar'] = Shape().poly(a, -76, 500-b, 854, 500-a, 854, b, -76)
    for n, func in (('one', one), ('three', three), ('five', five), ('seven', seven)):
        g['fraction.'+n] = func(p, True).move(0, 478)
    g['fraction.two'] = denominator_two(p).move(-288, 478)
    g['fraction.eight'] = eight(p, True).move(0, -71)
    for c, n in zip('⅛⅜⅝⅞', ('one', 'three', 'five', 'seven')):
        g[c] = ('fraction.'+n, 'fraction.bar', 'fraction.eight')
    for c, n in zip('⅓⅔', ('one', 'two')):
        g[c] = ('fraction.'+n, 'fraction.bar', ('fraction.three', w(286, 282), -549))


def draw(p):
    g = {}
    w = p.w
    for c, func in zip('⁰⁴⁵⁶⁷⁸', (zero, four, five, six, seven, eight)):
        g[c] = func(p).move(0, 343)
    g['⁹'] = g['⁶'].turn(500, 1100)
    for i, c in enumerate('⁰¹²³⁴⁵⁶⁷⁸⁹'):
        g[chr(0x2080+i)] = ((c, 0, -500),)
    h = w(31, 42)
    g['⁻'] = Shape().box(109, 549-h, 391, 549+h)
    g['⁺'] = g['⁻'] + Shape().box(250-h, 408, 250+h, 690)
    x, t = w(179, 161), w(71, 98)
    g['⁽'] = (Shape().M(w(353, 365), w(793, 776))
              .C(x+t, 549, (-1.6, -1), 'v', .57, .58)
              .C(w(353, 365), w(305, 322), 'v', (1.6, -1), .58, .57)
              .L(323, w(246, 239)).C(x, 549, (-1.7, 1), 'v', .57, .59)
              .C(323, w(852, 859), 'v', (1.7, 1), .59, .57))
    g['⁾'] = g['⁽'].flip(500)
    a, b, t = w(111, 96), w(389, 404), w(68, 93)
    g['ⁿ'] = (Shape().M(a, 343).L(a, 750, a+t-10, 757, a+t-4, w(682, 694))
              .toh(281, 765, .36, .5, .74).hv(b, 610, .6, .58)
              .L(b, 343, b-t, 343, b-t, 602).vh(262, w(702, 681), .6, .62)
              .frh(a+t, 601, .36, .74, .5).L(a+t, 343))
    g['′'] = Shape().poly(w(163, 148), 409, w(237, 219), 764, w(351, 372), 764,
                         w(230, 243), 409)
    g['″'] = (('′', -108, 0), ('′', 108, 0))
    g['―'] = ('—',)
    fractions(g, p)
    return g
