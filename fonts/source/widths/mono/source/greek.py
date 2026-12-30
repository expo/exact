"""Modern Greek. The mathematical quartet also belongs to the wide face."""
from letters import G, glyph, dot, K, J, Q, Z
from pen import Shape
from accents import dieresis


for ch, model in zip('ΑΒΕΖΗΙΚΜΝΟΡΤΥΧκομ', 'ABEZHIKMNOPTYXĸoµ', strict=True):
    G[ch] = G[model]


@glyph('Δ')
def delta(p):
    # The sides and point of the counter follow A down to the new base.
    w = p.w
    a, b, x = w(18, 11), w(209, 188), w(107, 134)
    top, h = w(644, 580), w(78, 105)
    z = x+(250-x)*h/top
    return (Shape().poly(a, 0, b, 722, 500-b, 722, 500-a, 0)
            .poly(z, h, 500-z, h, 250, top))


@glyph('Ω')
def omega(p):
    w = p.w
    a, b, h = w(29, 18), w(118, 139), w(78, 104)
    x, y, u = w(125, 103), w(84, 113), w(209, 218)
    s = Shape().M(a, 0).L(a, h, x, h)
    s.C(a, 384, (-.88, 1), 'v', .57, .53).vh(259, 722+p.O, .575, .575)
    s.hv(500-a, 402, .59, .58).C(500-x, h, 'v', (-.82, -1), .53, .57)
    s.L(500-a, h, 500-a, 0, 500-u, 0, 500-u, y)
    s.C(500-b, 404, (.85, 1), 'v', .57, .54).vh(261, w(656, 630), .6, .58)
    s.hv(b, 382, .575, .575).C(u, y, 'v', (.91, -1), .53, .57)
    return s.L(u, 0)


@glyph('λ')
def lamda(p):
    w = p.w
    s = Shape().M(w(55, 42), w(760, 762)).toh(139, w(786, 788), .45, .5, .67)
    s.C(w(286, 311), w(617, 616), 'h', (.326, -1), .64, .5)
    s.L(w(425, 446), w(161, 176)).C(w(488, 495), w(60, 95), None, (1, -.53), .56, .53)
    s.L(w(461, 461), -p.O).C(w(340, 330), w(136, 144), (-1, .3), (-.31, 1), .62, .48)
    s.L(w(259, 265), w(419, 373), w(110, 139), 0, w(21, 10), 0,
        w(215, 205), w(548, 541), w(194, 187), w(618, 600))
    s.C(132, w(707, 683), None, 'h', .6, .62)
    return s.frh(w(77, 70), w(689, 657), .46, .64, .5)


def cap_edge(s, p, right, h):
    """Slightly upturned entry to the head stroke of π and τ."""
    w = p.w
    return (s.M(w(13, 7), w(415, 393))
            .C(w(139, 146), p.X, (.11, 1), 'h', .67, .62)
            .L(right, p.X, right, p.X-h))


@glyph('π')
def pi(p):
    w = p.w
    h = w(75, 99)
    a, b, c, d = w(109, 85), w(188, 195), w(298, 291), w(377, 400)
    s = cap_edge(Shape(), p, w(482, 489), h)
    s.L(d, p.X-h, d, w(164, 172)).vh(435, p.T-p.O, .6, .58)
    s.frh(475, w(77, 102), .45, .66, .5).L(w(489, 493), 6)
    s.toh(423, -p.O, .45, .5, .67).hv(c, w(154, 164), .59, .57)
    s.L(c, p.X-h, b, p.X-h)
    s.B(b-2, 271, b-14, 114, w(123, 138), -p.O).L(w(46, 28), w(11, 16))
    s.B(a-14, 132, a-2, 282, a, p.X-h-5)
    return s.C(w(75, 65), w(401, 380), (-1, -.38), (-.14, -1), .56, .51)


@glyph('Γ')
def gamma(p):
    a, d, h = p.w(92, 72), p.w(464, 474), p.w(77, 106)
    return Shape().poly(a, 0, a, 722, d, 722, d, 722-h, a+p.CS, 722-h, a+p.CS, 0)


@glyph('Λ')
def cap_lamda(p):
    a, b, c = p.w(18, 11), p.w(209, 188), p.w(107, 134)
    return Shape().poly(a, 0, b, 722, 500-b, 722, 500-a, 0,
                        500-c, 0, 250, p.w(644, 580), c, 0)


@glyph('Θ')
def theta(p):
    h = p.w(38, 50)
    return G['O'](p).join(Shape().box(81, 361-h, 419, 361+h))


@glyph('Ξ')
def xi(p):
    w = p.w
    a, b = w(50, 35), w(100, 85)
    h = w(78, 106)
    return (Shape().box(a, 722-h, 500-a, 722).box(b, 368-h/2, 500-b, 368+h/2)
            .box(a-6, 0, 506-a, h))


@glyph('Π')
def cap_pi(p):
    a, b = p.w(58, 42), p.w(58, 42)+p.CS
    y = 722-p.w(77, 106)
    return Shape().poly(a, 0, a, 722, 500-a, 722, 500-a, 0, 500-b, 0, 500-b, y, b, y, b, 0)


@glyph('Σ')
def sigma(p):
    w = p.w
    a, b, c, d = w(39, 25), w(149, 184), w(243, 206), w(338, 330)
    h, end = w(77, 106), w(459, 473)
    return Shape().poly(a, 0, a, w(70, 96), c, 365, a+8, w(652, 626), a+8, 722,
                        end-9, 722, end-9, 722-h, b+9, 722-h, d, 372,
                        d, 356, b, h, end, h, end, 0)


def phi_bowl(p, top, base, height, base_y):
    w = p.w
    a, r = w(14, 8), w(72, 96)
    c, h = 250-w(37, 48), w(75, 97)
    s = Shape().oval(a, base, 500-a, top, 5, 13, K, J)
    s.oval(a+r, base+h, 500-a-r, top-h, 7, 16, K, J, hole=True)
    return s.join(Shape().box(c, base_y, 500-c, height))


@glyph('Φ')
def phi(p):
    return phi_bowl(p, 646, 76, 722, 0)


@glyph('Ψ')
def psi(p):
    w = p.w
    a, b, c = w(23, 14), w(97, 112), w(211, 199)
    hi, lo = w(279, 305), 195
    s = Shape().M(a, 722).L(b, 722, b, 462).C(c, hi, 'v', (1, -.12), .6, .58)
    s.L(c, 722, 500-c, 722, 500-c, hi).C(500-b, 462, (1, .12), 'v', .58, .6)
    s.L(500-b, 722, 500-a, 722, 500-a, 451)
    s.C(500-c, lo, 'v', (-1, -.1), .6, .58).L(500-c, 0, c, 0, c, lo)
    return s.C(a, 451, (-1, .1), 'v', .58, .6)


# Lower case

@glyph('α')
def alpha(p):
    w = p.w
    a, b, c = w(32, 20), w(316, 299), w(391, 398)
    s = Shape().M(w(367, 347), p.X).L(w(453, 463), p.X, c, w(269, 266))
    s.C(w(482, 490), w(63, 84), (.17, -1), (1, -.16), .59, .56)
    s.L(w(461, 469), -p.O).C(w(344, 355), w(117, 96), (-1, .08), (-.27, 1), .57, .53)
    s.toh(w(194, 182), -p.O, .38, .5, .7).hv(a, 252, *J)
    s.vh(w(216, 209), p.XO, *K).frh(w(341, 328), w(452, 473), .34, .7, .5)
    s.M(b, 271).C(w(221, 218), p.XO-p.T, (-.13, 1), 'h', .52, .65)
    s.hv(a+w(86, 117), 257, *K).vh(w(207, 203), p.T-p.O, *J)
    return s.C(b, 271, 'h', (.26, 1), .62, .56)


@glyph('β')
def beta(p):
    w = p.w
    a, r, H = w(62, 46), w(463, 478), p.T
    b, hi = a+p.S, w(786, 788)
    s = Shape().M(a, -210).L(a, 555).vh(256, hi, .6, .58)
    s.hv(w(435, 452), 604, .58, .57).C(w(331, 360), 421, 'v', (-2.8, -1), .68, .53)
    s.C(r, 211, (3.8, -1), 'v', .53, .67).vh(w(265, 270), -p.O, .57, .59)
    s.frh(b, w(53, 43), .39, .67, .5).L(b, -210)
    s.M(b, w(153, 164)).toh(w(249, 244), H-p.O, .39, .5, .66)
    s.hv(r-p.R, 210, .6, .57).vh(w(236, 232), w(373, 358), .58)
    s.L(w(202, 211), w(373, 358), w(202, 211), w(447, 458), 235, w(450, 460))
    s.C(w(347, 332), 598, (11, 1), 'v', .61, .58).vh(253, hi-H, .58)
    return s.hv(b, 556, .59, .58)


@glyph('γ')
def small_gamma(p):
    w = p.w
    a, b, c = w(234, 217), w(318, 333), w(279, 278)
    s = Shape().M(w(14, 5), w(478, 456))
    s.L(w(32, 23), p.XO).C(c, w(107, 156), (1, -.07), (.095, -1), .72, .59)
    s.C(w(396, 365), p.X, (.42, 1), (.15, 1), .52, .54).L(w(481, 488), p.X)
    s.C(b, -28, (-.16, -1), (-.46, -1), .56, .52).L(b, -210, a, -210, a, -22)
    return s.B(a-13, 257, w(147, 120), w(464, 449), w(14, 5), w(478, 456))


@glyph('δ')
def small_delta(p):
    w = p.w
    hi, left = w(786, 788), w(93, 74)
    s = Shape().M(w(409, 425), w(736, 728)).L(w(375, 378), w(667, 640))
    s.toh(249, hi-p.T, .45, .5, .7).hv(left+p.S, w(657, 648))
    s.C(288, w(540, 526), 'v', (1, -.66), .59, .53)
    s.C(p.o1, 292, None, 'v', .52, .7).vh(239, -p.O, *K)
    s.hv(p.o0, 252, *J).C(w(200, 176), w(510, 495), 'v', (1, .3), .58, .56)
    s.C(left, w(655, 650), (-1, .72), 'v', .58, .61).vh(251, hi, .57, .58)
    s.frh(w(409, 425), w(736, 728), .45, .72, .5)
    x, y = w(255, 247), w(457, 426)
    s.M(x, y).C(p.o0+p.R, 259, (-1, -.2), 'v', .57, .57)
    s.vh(238, p.T-p.O, *J).hv(p.o1-p.R, 284, *K)
    return s.C(x, y, 'v', (-1, .74), .66, .5)


@glyph('ε')
def epsilon(p):
    w = p.w
    a, b, t = w(54, 40), w(444, 461), w(74, 98)
    u, v = w(254, 246), w(325, 338)
    s = Shape().M(b, w(60, 65)).toh(251, -p.O, .45, .5, .7)
    s.hv(a, 145, .59, .57).C(w(164, 139), 286, 'v', (3.2, 1), .68, .53)
    s.C(a+24, 410, (-2.6, 1), 'v', .51, .65).vh(261, p.XO, .57, .58)
    s.frh(b-10, w(500, 498), .45, .7, .5).L(w(400, 401), w(436, 411))
    s.toh(261, p.XO-t, .45, .5, .7).hv(a+p.R+22, 409, .58, .57)
    s.vh(260, v, .57, .58).L(w(347, 359), v+5, w(347, 359), u+4, 252, u)
    s.C(a+p.R, 155, (-22, -1), 'v', .56, .58).vh(256, t-p.O, .57, .58)
    return s.frh(w(410, 414), w(126, 153), .45, .72, .5)


def tail(s, p):
    """The descending return of zeta, xi and final sigma, from the lower bowl."""
    w = p.w
    s.C(w(414, 429), w(-58, -52), (1, -.2), 'v', .56, .62)
    s.C(w(290, 286), -224, 'v', (-1, -.33), .64, .55).L(w(263, 252), w(-163, -147))
    s.C(w(334, 326), w(-74, -80), (1, .4), 'v', .55, .6)
    return s.C(w(235, 224), w(-14, 1), 'v', (-1, .18), .64, .53)


@glyph('ζ')
def zeta(p):
    w = p.w
    a, r, h = w(55, 41), w(431, 446), p.A-p.H
    s = Shape().M(99, h).L(99, p.A, r, p.A, r, h)
    s.C(a+p.R, 236, (-1, -.72), 'v', .53, .62)
    s.C(275, w(62, 87), 'v', (1, -.2), .64, .55)
    tail(s, p).C(a, 230, None, 'v', .58, .62)
    return s.C(w(312, 285), h, 'v', (1, .78), .61, .53)


@glyph('η')
def eta(p):
    return G['n'](p).map(lambda x, y: (x, -210 if x > 300 and y == 0 else y))


@glyph('θ')
def small_theta(p):
    w = p.w
    a, b, hi = w(47, 33), w(132, 150), w(786, 788)
    s = Shape().oval(a, -p.O, 500-a, hi, 13, 22, (.57, .62), (.59, .62))
    s.oval(b, p.T-p.O, 500-b, hi-p.T, 12, 24, (.57, .62), (.59, .62), hole=True)
    return s.join(Shape().box(104, w(351, 338), 396, w(424, 438)))


@glyph('ι')
def iota(p):
    w = p.w
    a = w(134, 112)
    s = Shape().M(a, p.X-5).L(a+p.S, p.X+5, a+p.S, w(195, 202))
    s.vh(305, w(67, 93), .58, .56).frh(w(394, 399), w(99, 123), .45, .72, .5)
    s.L(w(419, 431), w(29, 33)).toh(290, -p.O, .45, .5, .72)
    return s.hv(a, 184, .58, .56)


@glyph('ν')
def nu(p):
    w = p.w
    s = Shape().M(w(35, 17), p.X-5).L(w(123, 139), p.X+5, w(246, 243), w(86, 139))
    s.C(w(385, 364), p.X, (.59, 1), (.045, 1), .53, .53).L(w(472, 485), p.X)
    s.C(w(282, 296), 0, (-.057, -1), (-.64, -1), .54, .53)
    return s.L(w(192, 172), 0)


@glyph('ξ')
def small_xi(p):
    w = p.w
    a, t, top = w(47, 31), w(74, 97), p.A
    x, y = w(354, 368), w(339, 330)
    s = Shape().M(89, top-t).L(89, top, 417, top, 417, top-t)
    s.C(a+p.R+17, 524, (-1, -.15), 'v', .61, .57)
    s.vh(283, y+t, .57, .59).L(x, y+t, x, y, 280, y)
    s.hv(a+p.R, 205, .59, .56).C(275, w(62, 87), 'v', (1, -.2), .61, .56)
    tail(s, p).C(a, 198, None, 'v', .57, .62)
    s.C(w(181, 155), 369, 'v', (3, 1), .63, .5)
    s.C(a+19, 519, (-2.7, 1), 'v', .51, .64)
    return s.C(w(233, 198), top-t, 'v', (2, 1), .63, .5)


@glyph('ρ')
def rho(p):
    w = p.w
    a, b = p.x0, p.x0+p.S
    s = Shape().M(a, -210).L(a, 247).vh(268, p.XO, .575, .59)
    s.hv(p.o1, 296, *J).vh(258, -p.O, *K).frh(b, w(68, 62), *Z).L(b, -210)
    s.M(b, 244).L(b, w(181, 190)).toh(252, p.T-p.O, *Q)
    s.hv(p.o1-p.R, 286, *K).vh(262, p.XO-p.T, *J)
    return s.hv(b, 244, .58)


@glyph('ς')
def final_sigma(p):
    w = p.w
    a = w(53, 40)
    s = Shape().M(w(450, 461), w(507, 503)).L(w(415, 410), w(439, 412))
    s.toh(291, p.XO-w(79, 105), .45, .5, .72).hv(a+p.R, 262, .57, .56)
    s.C(275, w(62, 87), 'v', (1, -.2), .61, .55)
    tail(s, p).C(a, 256, None, 'v', .57, .61)
    s.vh(294, p.XO, .55, .56)
    return s.frh(w(450, 461), w(507, 503), .45, .72, .5)


@glyph('σ')
def small_sigma(p):
    w = p.w
    a, b, r = w(31, 19), w(431, 445), w(481, 490)
    y = p.X-p.H
    s = Shape().M(256, p.X).L(r, p.X, r, y, w(350, 361), y)
    s.C(b, 294, (1, -.74), 'v', .55, .52).vh(224, -p.O, *K)
    s.hv(a, 250, *J).vh(256, p.X, *K)
    return s.oval(a+p.R, p.T-p.O, b-p.R, y, 11, 18, K, J, hole=True)


@glyph('τ')
def tau(p):
    w = p.w
    a = w(186, 164)
    s = cap_edge(Shape(), p, w(468, 479), p.H)
    s.L(a+p.S, p.X-p.H, a+p.S, 199).vh(354, w(66, 92), .58, .56)
    s.frh(w(434, 440), w(101, 124), .45, .72, .5).L(w(456, 468), 32)
    s.toh(337, -p.O, .45, .5, .72).hv(a, 186, .58, .56)
    s.L(a, p.X-p.H, w(149, 140), p.X-p.H)
    return s.frh(w(77, 85), w(400, 381), .2, .66, .5)


@glyph('υ')
def upsilon(p):
    w = p.w
    a, b = w(58, 42), w(451, 465)
    s = Shape().M(a, p.X-5).L(a+p.S, p.X+5, a+p.S, 225)
    s.vh(235, p.T-p.O, .6, .58).hv(b-p.R, 294, .58, .57)
    s.C(w(324, 305), p.X-5, 'v', (-.32, 1), .54)
    s.L(w(408, 423), p.X+5).C(b, 300, (.32, -1), 'v', .54)
    return s.vh(230, -p.O, .58, .59).hv(a, 216, .59, .58)


@glyph('φ')
def small_phi(p):
    # The open left arm turns down to meet the stem below the right loop.
    w = p.w
    a, r, b = w(20, 11), w(77, 102), w(204, 191)
    c, hi = b+w(76, 99), p.XO
    s = Shape().M(w(96, 83), hi).L(w(158, 169), w(517, 502))
    s.C(a+r, 274, (-.55, -1), 'v', .52, .54)
    s.C(b, p.T-p.O+4, 'v', (1, -.16), .58, .55)
    s.L(b, 354).vh(334, hi, .59, .58).hv(500-a, 298, .58, .58)
    s.C(c, -p.O, 'v', (-1, -.11), .58, .6)
    s.L(c, -210, b, -210, b, -p.O)
    s.C(a, 266, (-1, .13), 'v', .61, .57).C(w(96, 83), hi, 'v', (.58, 1), .54)
    s.M(c, p.T-p.O+4).C(500-a-r, 292, (1, .16), 'v', .55, .59)
    return s.vh(w(333, 337), hi-p.T, .58, .59).hv(c, 347, .63, .58)


@glyph('χ')
def chi(p):
    w = p.w
    x, t = w(35, 15), w(91, 124)
    s = Shape().M(w(20, 8), w(489, 471)).L(w(38, 23), p.XO)
    s.C(w(177, 206), 418, (1, -.12), (.38, -1), .64, .54)
    s.L(w(394, 422), -64).C(w(481, 492), w(-147, -121), None, (1, -.15), .55, .54)
    s.L(w(462, 474), -224).C(w(322, 297), -86, (-1, .09), (-.4, 1), .64, .54)
    s.L(w(104, 77), 396).C(w(20, 8), w(489, 471), None, (-1, .14), .58, .59)
    return s.join(Shape().poly(x, -210, 500-x-t, p.X, 500-x, p.X, x+t, -210))


@glyph('ψ')
def small_psi(p):
    w = p.w
    a, b, c = w(22, 13), w(95, 108), w(212, 201)
    s = Shape().M(a, p.X-6).L(b, p.X+5, b, 273)
    s.C(c, p.T-p.O+4, 'v', (1, -.14), .61, .57)
    s.L(c, p.X-5, 500-c, p.X+5, 500-c, p.T-p.O+4)
    s.C(500-b, 280, (1, .14), 'v', .57, .61)
    s.C(w(380, 368), p.X-5, 'v', (-.19, 1), .52)
    s.L(w(452, 462), p.X+5).C(500-a, 275, (.19, -1), 'v', .52)
    s.C(500-c, -p.O, 'v', (-1, -.1), .6, .58).L(500-c, -210, c, -210, c, -p.O)
    return s.C(a, 264, (-1, .1), 'v', .58, .6)


@glyph('ω')
def small_omega(p):
    # The centre stroke stops short of the shoulders. Leave about the same
    # clear space between strokes as in a lower-case m.
    w = p.w
    a, b, c, x = w(16, 8), w(85, 99), w(215, 204), w(61, 48)
    lo, hi = w(58, 81), w(344, 356)
    s = Shape().M(x, p.XO).L(w(133, 143), p.X-3)
    s.C(b, 262, (-.34, -1), 'v', .54).vh(w(148, 150), lo, .61, .6)
    s.hv(c, 208, .62, .6).L(c, hi-5, 500-c, hi+5, 500-c, 208)
    s.vh(w(352, 350), lo, .6, .62).hv(500-b, 270, .6, .61)
    s.C(w(367, 357), p.X-3, 'v', (-.34, 1), .54)
    s.L(500-x, p.XO).C(500-a, 275, (.34, -1), 'v', .54)
    s.vh(360, -p.O, .6, .6).frh(250, w(89, 79), .34, .73, .5)
    s.toh(140, -p.O, .34, .5, .73).hv(a, 267, .6, .6)
    return s.C(x, p.XO, 'v', (.34, 1), .54)


# The tonos of a small letter is steeper than the Latin acute, with a level
# foot. On ι follow the upright, away from its foot.
def tonos(p, x):
    b, top = p.w(38, 52), p.w(821, 832)
    return Shape().poly(x-b, 630, x+20, top, x+p.w(117, 147), top, x+b, 630)


# A capital makes room for its tonos on the left, level with the caps.
# Give the letter's middle half the movement and keep its stems whole.
ROOM = {
    'Ε': (((160, 58), (378, 24)), ((176, 72), (392, 26))),
    'Η': (((144, 72), (356, 30)), ((162, 88), (338, 24))),
    'Ι': (((74, 60), (207, 42), (293, 42), (426, 42)),
          ((56, 72), (190, 48), (310, 48), (444, 38))),
    'Ο': (((122, 54), (375, 14)), ((149, 58), (348, 8))),
    'Υ': (((113, 110), (207, 58), (293, 58), (391, 12)),
          ((139, 122), (190, 58), (310, 58), (368, 2))),
    'Ω': (((148, 52), (352, 13)), ((158, 58), (342, 8))),
}


def capital_tonos(p, base):
    w = p.w
    mark = Shape().poly(w(2, -1), w(582, 574), w(22, 13), 746,
                        w(98, 102), 746, w(58, 67), w(582, 574))
    if base == 'Α':
        return G[base](p) + mark.move(w(28, 14))
    shift = w(12, 5) if base in 'ΟΩ' else 0
    return G[base](p).ease(*w(*ROOM[base])) + mark.move(shift)


def dialytika_tonos(p, x):
    # Between the dots the tonos stands higher and slimmer.
    r, y = p.w(46, 56), 698
    return (dot(x-152, y, r) + dot(x+156, y, r)
            + Shape().poly(x-p.w(50, 54), 672, x-4, 884, x+p.w(72, 92), 884,
                           x+p.w(12, 24), 672))


for base, ch in zip('ΑΕΗΙΟΥΩ', 'ΆΈΉΊΌΎΏ', strict=True):
    G[ch] = lambda p, b=base: capital_tonos(p, b)
for ch, base in zip('άέήίόύώ', 'αεηιουω', strict=True):
    x = {'ι': 185, 'α': 238, 'υ': 224}.get(base, 250)
    G[ch] = lambda p, b=base, cx=x: G[b](p) + tonos(p, cx)
for ch, base in zip('ΪΫϊϋ', 'ΙΥιυ', strict=True):
    x = {'ι': 193, 'υ': 232}.get(base, 250)
    G[ch] = lambda p, b=base, cx=x: G[b](p) + dieresis(p, cx, 778 if b.isupper() else 630, b.isupper())
G['ΐ'] = lambda p: iota(p) + dialytika_tonos(p, 211)
G['ΰ'] = lambda p: upsilon(p) + dialytika_tonos(p, 238)
G['΄'] = lambda p: tonos(p, 213)
G['΅'] = lambda p: dialytika_tonos(p, 250)
G['·'] = G['·']
G[';'] = G[';']
