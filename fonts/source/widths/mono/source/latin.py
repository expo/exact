"""Letters with crossbars, new bowls and compact digraphs."""
from pen import Shape
from letters import G, glyph, dot, bowl_right, Q, K, J, Z
from signs import comma_at


@glyph('Ð')
def eth(p):
    w = p.w
    # Take room for the cross stroke out of the counter, away from the stem.
    a, H = w(81, 70), w(76, 106)
    b = a+p.CS
    s = Shape().M(a, 0).L(a, 722, w(221, 228), 722)
    s.hv(w(472, 486), 378, .6, .58).vh(w(209, 217), 0, .58, .6)
    s.M(b, H).L(w(209, 217), H).hv(w(381, 360), w(372, 370), .59, .57)
    s.vh(w(220, 226), 722-H, .57, .59).L(b, 722-H)
    return s.join(Shape().box(w(14, 6), w(334, 318), w(284, 286), w(406, 410)))


G['Đ'] = eth


@glyph('ð')
def small_eth(p):
    w = p.w
    s = Shape().M(w(107, 88), w(731, 732)).L(w(144, 136), w(799, 822))
    s.C(p.o1, w(287, 289), (1, -.52), 'v', .6, .57).vh(241, -p.O, *K)
    s.hv(p.o0, 248, *J).vh(244, w(522, 530), *K).frh(w(346, 320), w(477, 506), .45, .64, .5)
    s.B(w(305, 279), w(586, 595), w(224, 205), 669, w(107, 88), w(731, 732))
    x, y = w(362, 343), w(369, 368)
    s.M(x, y).toh(w(251, 255), w(447, 429), .45, .5, .68)
    s.hv(p.o0+p.R, 248, *K).vh(238, p.T-p.O, *J)
    s.hv(p.o1-p.R, 284, *K).C(x, y, 'v', (-.21, 1), .5)
    cross = Shape().poly(w(126, 125), w(606, 616), 346, 817, w(389, 400), w(772, 760),
                         w(169, 179), w(561, 559))
    return s.join(cross)


@glyph('þ')
def thorn(p):
    a, b = p.x0, p.x0+p.S
    s = Shape().M(a, -210).L(a, p.A-8, b, p.A, b, p.w(450, 460))
    s.toh(p.w(286, 288), p.XO, *Q).hv(p.o1, p.w(294, 296), *J)
    s.vh(258, -p.O, *K).frh(b, p.w(66, 62), *Z).L(b, -210)
    return bowl_right(p, s)


@glyph('Þ')
def cap_thorn(p):
    w = p.w
    a, lo, hi = w(74, 55), w(133, 116), w(598, 612)
    b, h = a+p.CS, w(77, 106)
    s = Shape().M(a, 0).L(a, 722, b, 722, b, hi, 246, hi)
    s.hv(w(466, 479), w(380, 376), .6, .58).vh(w(240, 244), lo, .58, .6)
    s.L(b, lo, b, 0)
    s.M(b, lo+h).L(240, lo+h).hv(w(376, 355), w(374, 368), .59, .57)
    return s.vh(244, hi-h, .57, .59).L(b, hi-h)


@glyph('ẞ')
def sharp_s(p):
    w = p.w
    a = w(38, 24)
    s = Shape().M(a, 0).L(a, 464).vh(259, 722+p.O, .59, .58)
    s.frh(w(456, 470), w(590, 594), .37, .66, .56).L(w(303, 344), w(391, 405))
    s.C(w(478, 492), 188, (1, -.3), 'v', .62, .6).vh(w(292, 298), -p.O, .57, .58)
    s.frh(w(169, 181), w(23, 21), .45, .7, .5).L(w(196, 211), w(99, 122))
    s.toh(w(286, 292), w(67, 93), .45, .5, .66).hv(w(386, 364), w(182, 186), .58, .57)
    s.C(w(212, 210), w(337, 315), 'v', (-1, .24), .61, .56)
    s.L(w(212, 210), w(407, 409), w(353, 334), w(602, 590))
    s.toh(256, w(656, 630), .4, .5, .63)
    return s.hv(a+p.CS, 466, .59, .58).L(a+p.CS, 0)


def sweep(s, p, x, y):
    """j's turn under the broad bodies of n and N."""
    w = p.w
    s.vh(266, -224, .6, .56).frh(w(136, 124), w(-184, -182), .45, .72, .5)
    s.L(w(162, 162), w(-111, -87)).toh(w(259, 253), w(-146, -124), .45, .5, .72)
    return s.hv(x, y, .58, .56)


@glyph('ŋ')
def eng(p):
    w = p.w
    a, b, c, d = p.x0, p.x0+p.S, p.x1-p.S, p.x1
    s = Shape().M(a, 0).L(a, p.X-6, b-w(10, 14), p.X+w(4, 6), b-w(5, 8), w(446, 456))
    s.toh(w(292, 298), p.XO, .37, .5, .74).hv(d, w(350, 352), .6, .58).L(d, 10)
    sweep(s, p, c, 7).L(c, 338)
    return s.vh(w(268, 262), p.XO-p.T, .6, .62).frh(b, w(338, 336), .36, .74, .5).L(b, 0)


@glyph('Ŋ')
def cap_eng(p):
    w = p.w
    a, b, c, y = w(58, 44), w(134, 146), w(148, 164), w(152, 218)
    s = Shape().M(a, 0).L(a, 722, c, 722, 500-b, y, 500-b, 722, 500-a, 722, 500-a, 10)
    return sweep(s, p, 500-c, 0).L(b, 722-y, b, 0)


@glyph('ĳ')
def ij(p):
    w = p.w
    a, b, c, d = w(103, 81), w(177, 182), w(345, 334), w(419, 435)
    e, H, X, r = w(22, 10), w(68, 92), p.X, w(54, 68)
    s = Shape().poly(e, 0, e, H, a, H, a, X-H, e, X-H-4,
                     e, X-8, b, X+4, b, H, 248, H, 248, 0)
    s.M(273, X-H-4).L(273, X-8, d, X+4, d, 0).vh(246, -224, .6, .56)
    s.frh(w(115, 100), -184, .45, .72, .5).L(w(140, 134), w(-115, -90))
    s.toh(239, w(-150, -124), .45, .5, .72).hv(c, 0, .58, .56).L(c, X-H)
    return s + dot((a+b)/2, 724, r) + dot((c+d)/2, 724, r)


@glyph('Ĳ')
def cap_ij(p):
    w = p.w
    a, b, H = w(25, 14), w(174, 190), w(68, 94)
    k = w(75, 104)
    x = (a+b-k)/2
    s = Shape().poly(a, 0, a, H, x, H, x, 722-H, a, 722-H, a, 722,
                     b, 722, b, 722-H, x+k, 722-H, x+k, H, b, H, b, 0)
    d = w(449, 465)
    s.M(265, 722-H).L(265, 722, d, 722, d, 210).vh(322, -p.O, .61, .57)
    s.frh(w(226, 212), w(48, 51), .42, .68, .52).L(w(264, 265), w(106, 132))
    s.toh(320, w(65, 90), .45, .5, .72)
    return s.hv(d-k, 208, .6, .57).L(d-k, 722-H)


@glyph('ĸ')
def kra(p):
    return G['k'](p).map(lambda x, y: (x, y-p.A+p.X+4 if y > 700 else y))


@glyph('ſ')
def longs(p):
    return G['f'](p).cut(Shape().box(p.w(248, 262), 400, 500, 560)).move(22)


G['đ'] = lambda p: G['d'](p).move(-16).join(Shape().box(p.w(226, 208), 615, p.w(482, 490), p.w(684, 707)))


@glyph('ħ')
def hbar(p):
    return G['h'](p).move(16).join(Shape().box(p.w(18, 10), 615, p.w(274, 292), p.w(684, 707)))


@glyph('Ħ')
def cap_hbar(p):
    w = p.w
    a, b = w(78, 66), w(158, 176)
    s = Shape().box(a, 0, b, 722).box(500-b, 0, 500-a, 722)
    return (s.join(Shape().box(140, w(317, 288), 360, w(393, 390)))
            .join(Shape().box(w(12, 7), w(533, 516), w(488, 493), w(603, 610))))


G['Ŧ'] = lambda p: G['T'](p).join(Shape().box(p.w(84, 68), p.w(319, 292), p.w(416, 432), p.w(395, 396)))
G['ŧ'] = lambda p: G['t'](p).join(Shape().box(p.w(39, 26), p.w(258, 246), p.w(390, 402), p.w(331, 340)))


@glyph('Ł')
def Lslash(p):
    w = p.w
    a, b = w(11, 5), w(338, 346)
    cross = Shape().poly(a, w(254, 231), a, w(338, 347), b, w(536, 552), b, w(452, 436))
    return G['L'](p).move(11).join(cross)


@glyph('ł')
def lslash(p):
    w = p.w
    a, b = w(48, 31), w(377, 390)
    return G['l'](p).join(Shape().poly(a, w(249, 221), a, w(332, 337),
                                      b, w(538, 559), b, w(455, 443)))


G['Ŀ'] = lambda p: G['L'](p) + G['·'](p).move(124)
G['ŀ'] = lambda p: G['l'](p) + dot(403, 310, p.w(64, 73))


@glyph('ŉ')
def n_apostrophe(p):
    w = p.w
    a, b, c, d = w(150, 148), w(226, 247), w(401, 388), w(477, 487)
    s = Shape().M(a, 0).L(a, p.X-6, b-w(10, 14), p.X+4, b-w(5, 8), w(446, 456))
    s.toh(w(351, 360), p.XO, .37, .5, .74).hv(d, w(350, 352), .6, .58)
    s.L(d, 0, c, 0, c, 338).vh(w(330, 326), p.XO-p.T, .6, .62)
    s.frh(b, w(338, 336), .36, .74, .5).L(b, 0)
    return s + comma_at(w(94, 104), 677, w(.69, .77))
