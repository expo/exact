"""Optical sizes for ordinals, superscripts and the very small fraction figures."""
from letters import G, glyph
from pen import Shape, assemble, glyph_pair


def one(p, small=False):
    w = p.w
    if small:
        a, b, c, d = w(11, 6), w(68, 58), w(128, 136), w(175, 181)
        top, flag, ht, bar = 372, w(284, 270), w(127, 114), w(59, 78)
    else:
        a, b, c, d = w(125, 111), w(225, 213), w(294, 305), w(377, 389)
        top, flag, ht, bar = 414, w(316, 295), w(225, 207), w(62, 86)
    s = Shape().M(a, 0).L(a, bar, b, bar, b, flag)
    s.C(a+14, flag-ht*.21, (-1.2, -1), (-2.1, -1), .54)
    s.L(a-6, flag-ht*.21+bar*.90)
    return s.C(b+12, top, (2.1, 1), (1, 1), .52).L(c, top, c, bar, d, bar, d, 0)


def denominator_two(p):
    w = p.w
    l, r = w(300, 294), w(492, 496)
    h = w(60, 75)
    s = Shape().M(l, 0).L(l, h-5)
    s.B(l+46, h+75, w(424, 412), w(199, 205), w(424, 412), w(269, 265))
    s.vh(w(389, 383), w(317, 304), .58, .6).frh(w(327, 337), w(277, 264), .47, .64, .49)
    s.L(w(297, 288), w(320, 319)).toh(w(396, 394), 379, .46, .52, .64)
    s.hv(r-5, 272, .59, .57).C(w(423, 428), w(121, 127), 'v', (-.74, -1), .64, .52)
    return s.L(w(376, 387), h, r, h, r, 0)


def two(p):
    w = p.w
    l, r, x, h = w(119, 104), w(381, 396), 250, 412
    bar, side = w(62, 86), w(70, 94)
    k = r-l
    s = Shape().M(l+3, 0).L(l+3, bar-4)
    s.B(l+.18*k, h*.27, l+.31*k, h*.34, x-12, h*.45)
    s.C(r-side-6, h*.74, (.93, 1), 'v', .57, .68)
    s.vh(x-9, h+10-bar, .6, .58).frh(l+bar*.57, h*.61, .41, .68, .5)
    s.L(l-2, h*.61+bar*.80).toh(x+2, h+10, .43, .5, .67)
    s.hv(r-6, h*.74, .6, .57).C(x+side*.42, h*.36, 'v', (-.98, -1), .62, .54)
    s.B(x+side*.42-17, h*.36-17, l+side*1.36+12, bar+14, l+side*1.36, bar)
    return s.L(r, bar, r, 0)


def three(p, small=False):
    w = p.w
    if small:
        l, r, x, h = w(9, 5), w(205, 214), 103, 368
        bar, side, mid = w(56, 70), w(60, 76), w(51, 63)
    else:
        l, r, x, h = w(116, 102), w(384, 398), 248, 412
        bar, side, mid = w(61, 79), w(69, 92), w(56, 78)
    a, y = l+(r-l)*.29, h*.514
    s = Shape().M(l+bar*.57, bar*1.44).toh(x-4, bar-10, .45, .5, .7)
    s.hv(r-side, h*.28, .58, .57).vh(x-12, y-mid/2, .57, .6)
    s.L(a, y-mid/2, a, y+mid/2-3, x-17, y+mid/2)
    s.C(r-side-10, h*.74, (12, 1), 'v', .59, .57).vh(x-8, h+10-bar, .57, .58)
    s.frh(l+bar*.66, h-bar*1.47, .45, .7, .5).L(l+8, h-bar*.66)
    s.toh(x+2, h+10, .45, .5, .7).hv(r-12, h*.76, .6, .57)
    s.C(r-w(77, 70) if not small else r-w(60, 54), y+3, 'v', (-2.7, -1), .68, .52)
    return (s.C(r, h*.27, (4, -1), 'v', .53, .65).vh(x, -10, .57, .58)
            .frh(l, bar*.61, .45, .72, .5))


def four(p):
    w = p.w
    a, b, c, d = w(241, 231), w(395, 381), w(453, 459), w(495, 497)
    h, y = w(56, 71), w(79, 66)
    return Shape().poly(a, y, a, y+h, w(345, 336), 379, w(404, 409), 353,
                        w(312, 321), y+h, b, y+h, b, 229, c, 235, c, y+h, d, y+h,
                        d, y, c, y, c, 0, b, 0, b, y)


G['¹'] = lambda p: one(p).move(0, 343)
G['²'] = lambda p: two(p).move(0, 343)
G['³'] = lambda p: three(p).move(0, 343)


@glyph('⁄')
def fraction(p):
    a, b = p.w(36, 23), p.w(108, 127)
    return Shape().poly(a, -8, 500-b, 730, 500-a, 730, b, -8)


def stacked(top, bottom):
    def draw(p):
        a, b = p.w(39, 24), p.w(103, 112)
        slash = Shape().poly(a, -76, 500-b, 854, 500-a, 854, b, -76)
        return top(p, True).move(0, 478) + slash + bottom(p).move(0, -71)
    return draw


G['¼'] = stacked(one, four)
G['½'] = stacked(one, denominator_two)
G['¾'] = stacked(three, four)


def rule(p):
    return Shape().box(p.w(106, 93), p.w(229, 212), p.w(394, 407), p.w(289, 294))


@glyph('ª')
def ordfeminine(p):
    w = p.w
    a, b, c = w(104, 90), w(319, 311), w(382, 401)
    s = Shape().M(w(124, 113), 712).toh(247, w(757, 763), .45, .5, .72)
    s.hv(c, 615, .6, .56).L(c, 472).C(c+9, 374, 'v', (-.2, 1), .5)
    s.L(b+11, 374, b+5, 422).toh(210, 364, .4, .5, .66)
    s.hv(a, 479, .57, .56).vh(249, w(610, 618), .56, .57)
    s.frh(b, w(592, 604), .45, .72, .5).L(b, w(616, 615))
    s.vh(242, w(699, 680), .58, .56).frh(w(150, 151), w(662, 642), .45, .72, .5)
    s.M(b, w(547, 534)).toh(252, w(558, 543), .45, .5, .72)
    s.hv(a+w(65, 92), 483, .57, .56).vh(222, w(418, 438), .56, .57)
    return s.frh(b, w(486, 498), .4, .64, .5) + rule(p)


@glyph('º')
def ordmasculine(p):
    w = p.w
    a, b, lo, hi = w(108, 91), w(175, 186), w(352, 350), w(736, 744)
    t = w(61, 84)
    s = Shape().oval(a, lo, 500-a, hi, 8, 12, .575, .585)
    return s.oval(b, lo+t, 500-b, hi-t, 9, 15, .575, .585, hole=True) + rule(p)


def permille(p):
    w = p.w

    def eye(x, y, rx, ry):
        tx, ty = w(43, 55), w(53, 68)
        shape = Shape().oval(x-rx, y-ry, x+rx, y+ry, 14, 24, .56)
        return shape.oval(x-rx+tx, y-ry+ty, x+rx-tx, y+ry-ty, 9, 17, .56, hole=True)

    upper = eye(90, 622, w(81, 86), w(134, 142))
    lower = eye(223, 123, w(72, 79), w(132, 139))
    a, b, run = w(8, 1), w(62, 74), 264
    slash = Shape().poly(a, -4, a+run, 750, b+run, 750, b, -4)
    return upper + slash, lower


def build_permille(pairs, weights):
    # Draw the lower ring only once, so the two eyes interpolate identically.
    stem, eye = zip(*(permille(p) for p in weights))
    pairs['perthousand.stem'] = glyph_pair(*stem)
    pairs['perthousand.eye'] = glyph_pair(*eye)
    return assemble(pairs, ('perthousand.stem', 0, 0), ('perthousand.eye', 0, 0),
                    ('perthousand.eye', 193, 0))


@glyph('™')
def trademark(p):
    w = p.w
    top, base = 722, 343
    a, b, k, h = w(11, 5), 177, w(26, 35), w(55, 73)
    s = Shape().poly(a, top-h, a, top, b, top, b, top-h, 92+k, top-h,
                     92+k, base, 92-k, base, 92-k, top-h)
    m, f, u, v = 353, w(138, 145), w(67, 57), w(19, 26)
    return s.poly(m-f, base, m-f+12, top, m-u, top, m, w(528, 550),
                  m+u, top, m+f-12, top, m+f, base,
                  m+w(91, 81), base, m+w(85, 79), w(624, 586),
                  m+v, w(441, 427), m-v, w(441, 427), m-w(85, 79), w(624, 586),
                  m-w(91, 81), base)
