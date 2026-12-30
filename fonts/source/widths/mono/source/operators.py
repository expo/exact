"""Punctuation, arrows and operators. The horizontal shaft is level with +."""
from pen import Shape
from letters import G, glyph, dot
from signs import MID


@glyph('¦')
def broken_bar(p):
    return G['|'](p).cut(Shape().box(150, 224, 350, 416))


@glyph('¤')
def currency(p):
    w = p.w
    a, b = w(26, 13), w(76, 81)
    # Square cuts normal to each of the rays.
    ray = Shape().poly(a, 111+b, b, 111+a, 500-a, 611-b, 500-b, 611-a)
    return dot(250, 361, w(172, 188)).join(ray).join(ray.flip(500)).cut(dot(250, 361, w(100, 91)))


@glyph('‹')
def single_left(p):
    w = p.w
    x, y, a, b, u = w(137, 121), w(12, 18), w(307, 317), w(361, 386), w(217, 228)
    return Shape().poly(x, 274-y, x, 274+y, a, w(494, 510), b, w(450, 449), u, 274,
                        b, w(98, 99), a, w(54, 38))


G['›'] = lambda p: single_left(p).flip(500)
G['‚'] = lambda p: G['’'](p).move(0, p.w(-606, -592))
G['„'] = lambda p: G['”'](p).move(0, p.w(-606, -592))


def dagger(p, double=False):
    w = p.w
    a, b, c, x = w(41, 56), w(35, 48), w(28, 40), w(74, 58)
    h = w(37, 50)
    s = Shape().M(250-a, 782).L(250+a, 782, 250+b, 497+h, 500-x, 497+h,
                               500-x, 497-h, 250+b, 497-h)
    if double:
        s.L(250+b, 153+h, 500-x, 153+h, 500-x, 153-h, 250+b, 153-h,
            250+a, -132, 250-a, -132, 250-b, 153-h, x, 153-h, x, 153+h, 250-b, 153+h)
    else:
        s.L(250+c, -132, 250-c, -132)
    return s.L(250-b, 497-h, x, 497-h, x, 497+h, 250-b, 497+h)


G['†'] = dagger
G['‡'] = lambda p: dagger(p, True)


@glyph('↔')
def left_right(p):
    # Smaller heads than on ←, as in the wide sibling, leave a visible shaft.
    w = p.w
    a, b, c, x = w(12, 6), w(119, 118), w(170, 187), w(105, 131)
    h, y, z = w(34, 46), w(174, 186), w(140, 144)
    return Shape().poly(a, MID, b, MID+y, c, MID+z, x, MID+h,
                        500-x, MID+h, 500-c, MID+z, 500-b, MID+y, 500-a, MID,
                        500-b, MID-y, 500-c, MID-z, 500-x, MID-h,
                        x, MID-h, c, MID-z, b, MID-y)


@glyph('↕')
def up_down(p):
    w = p.w
    a, b, x = w(48, 26), w(98, 95), w(214, 202)
    h, y, z = w(590, 542), w(518, 498), w(470, 432)
    tip = w(730, 733)
    return Shape().poly(250, tip, 500-a, y, 500-b, z, 500-x, h, 500-x, 722-h,
                        500-b, 722-z, 500-a, 722-y, 250, 722-tip,
                        a, 722-y, b, 722-z, x, 722-h, x, h, b, z, a, y)


@glyph('✗')
def ballot_x(p):
    w = p.w
    s = Shape().M(w(62, 46), w(626, 622)).L(w(134, 149), w(656, 668))
    s.B(219, 432, 344, 205, w(475, 490), w(54, 70)).L(w(417, 404), w(2, -9))
    s.B(w(272, 254), 167, w(155, 130), 384, w(62, 46), w(626, 622))
    t = Shape().M(w(18, 7), w(95, 89)).B(126, 307, 272, 548, w(416, 398), w(708, 721))
    t.L(w(474, 483), w(655, 642)).B(w(337, 354), 496, w(195, 209), 265, w(89, 108), w(57, 36))
    return s.join(t)


@glyph('∏')
def product(p):
    w = p.w
    a, b, h = w(18, 9), w(68, 49), w(80, 106)
    c = b+p.CS
    return Shape().poly(a, 722-h, a, 722, 500-a, 722, 500-a, 722-h, 500-b, 722-h,
                        500-b, -102, 500-c, -102, 500-c, 722-h, c, 722-h, c, -102,
                        b, -102, b, 722-h)


@glyph('∑')
def summation(p):
    w = p.w
    a, b, c, d = w(34, 20), w(138, 164), w(259, 220), w(351, 339)
    h, end = w(80, 106), w(466, 480)
    return Shape().poly(a, -102, a, w(-32, -7), c, MID, a+8, w(652, 627), a+8, 722,
                        end-10, 722, end-10, 722-h, b+7, 722-h, d, MID+8,
                        d, MID-8, b, h-102, end, h-102, end, -102)


@glyph('∫')
def integral(p):
    w = p.w
    x, y = w(195, 180), w(15, 17)
    a, b = w(27, 14), w(54, 52)
    s = Shape().M(a, w(-151, -154)).L(b, w(-80, -56))
    s.toh(128, w(-112, -83), .45, .5, .72).C(x, y, 'h', (.067, 1), .61, .55)
    s.L(w(234, 219), w(598, 590)).C(380, 807, None, 'h', .6, .6)
    s.frh(500-a, w(771, 774), .45, .72, .5).L(500-b, w(700, 676))
    s.toh(372, w(732, 703), .45, .5, .72).C(500-x, 620-y, 'h', (-.067, -1), .61, .55)
    s.L(w(266, 281), w(22, 30)).C(120, -187, None, 'h', .6, .6)
    return s.frh(a, w(-151, -154), .45, .72, .5)


@glyph('√')
def radical(p):
    w = p.w
    a, b, c, d = w(14, 7), w(148, 167), w(245, 243), w(402, 372)
    return Shape().poly(a, w(270, 257), a, w(350, 363), b, w(350, 363),
                        c, w(13, 76), d, 782, 500-a, 782, w(283, 302), -109,
                        w(202, 185), -109, w(87, 82), w(270, 257))


@glyph('∂')
def partial(p):
    w = p.w
    r, a = w(462, 478), w(41, 26)
    x, y = w(368, 345), w(324, 318)
    s = Shape().M(w(102, 90), 671).toh(262, 742, .45, .5, .72)
    s.hv(r, 432, .59, .58).vh(211, -p.O, .57, .59)
    s.hv(a, 210, .585, .575).vh(252, w(503, 513), .575)
    s.frh(w(375, 352), w(425, 466), .38, .65, .53)
    s.C(258, w(663, 636), 'v', 'h', .6, .58)
    s.frh(w(137, 140), w(606, 585), .45, .72, .5)
    s.M(x, y).toh(256, w(427, 416), .39, .5, .66)
    s.hv(a+p.R, 217, .575).vh(219, p.T-p.O, .575)
    return s.C(x, y, 'h', (.12, 1), .6, .56)


@glyph('∞')
def infinity(p):
    w = p.w
    a, h, t = w(8, 5), w(194, 203), w(61, 82)
    waist, inset = w(56, 74), w(38, 49)
    s = Shape().M(250, MID+waist)
    for direction in (1, -1):
        x = 250+direction*125
        end = 250+direction*(250-a)
        s.toh(x, MID+direction*h, .45, .5, .67).hv(end, MID, .59, .56)
        s.vh(x, MID-direction*h, .56, .59).frh(250, MID-direction*waist, .45, .67, .5)
    for direction in (1, -1):
        x = 250+direction*122
        end = 250+direction*(250-a-w(65, 85))
        s.M(250+direction*inset, MID+direction*6)
        s.toh(x, MID-direction*(h-t), .5, .5, .67).hv(end, MID, .59, .56)
        s.vh(x, MID+direction*(h-t), .56, .59)
        s.frh(250+direction*inset, MID+direction*6, .5, .67, .5)
    return s
