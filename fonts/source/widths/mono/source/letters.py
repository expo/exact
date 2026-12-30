"""Exchequer Mono Skinny, the lower case. Every measure is given as w(regular, bold)."""
from pen import Shape

G = {}
def glyph(ch):
    def deco(f): G[ch] = f; return f
    return deco

class Weight:
    """The measures the letters share."""
    def __init__(p, bold):
        p.bold = bold; w = p.w
        p.W = 500
        p.S = w(84, 116)          # upright stem
        p.R = w(88, 121)          # side of a round
        p.T = w(76, 101)          # crown and foot of a round
        p.H = w(74, 100)          # flat bar
        p.x0 = w(64, 48); p.x1 = p.W - p.x0   # outsides of n
        p.o0 = w(40, 29); p.o1 = p.W - p.o0   # outsides of o
        p.X = w(548, 552); p.O = w(13, 14); p.XO = p.X + p.O
        p.C = 722; p.A = w(770, 772)
        p.CS = w(86, 120)         # capital stem
    def w(p, r, b): return b if p.bold else r

# ---------------------------------------------------------------- n h m u r

def arch(s, p, notch):
    """The arch of n and h, from the notch on the first stem to its foot again."""
    w = p.w; x0, x1, S = p.x0, p.x1, p.S
    s.toh(w(292, 298), p.XO, .37, .5, .74).hv(x1, w(350, 352), .6, .58).L(x1, 0, x1 - S, 0, x1 - S, w(338, 338))
    return s.vh(w(268, 262), p.XO - p.T, .6, .62).frh(x0 + S, w(338, 336), .36, .74, .5).L(x0 + S, 0)

@glyph('n')
def n(p):
    w = p.w; x0, S = p.x0, p.S
    s = Shape().M(x0, 0).L(x0, p.X - 6, x0 + S - w(10, 14), p.X + w(4, 6), x0 + S - w(5, 8), w(446, 456))
    return arch(s, p, None)

@glyph('h')
def h(p):
    w = p.w; x0, S = p.x0, p.S
    return arch(Shape().M(x0, 0).L(x0, p.A - 8, x0 + S, p.A, x0 + S, w(458, 468)), p, None)

@glyph('m')
def m(p):
    w = p.w; a, d = w(22, 18), w(478, 482); S = w(69, 93); M = w(68, 90); T = w(67, 90)
    b = 250 - M / 2; c = b + M; q = (.36, .5, .78)
    s = Shape().M(a, 0).L(a, p.X - 5, a + S - w(8, 10), p.X + w(4, 6), a + S - w(4, 5), w(470, 480))
    s.toh(w(182, 178), p.XO, *q).frh(c - w(7, 8), w(464, 482), .36, .74, .5)
    s.toh(w(376, 374), p.XO, *q).hv(d, w(418, 418), .62, .58).L(d, 0, d - S, 0, d - S, w(408, 402))
    s.vh(w(356, 350), p.XO - T, .6, .66).frh(c, w(394, 390), .34, .78, .5).L(c, 0, b, 0, b, w(408, 402))
    return s.vh(w(162, 156), p.XO - T, .6, .66).frh(a + S, w(394, 390), .34, .78, .5).L(a + S, 0)

@glyph('u')
def u(p):
    w = p.w; x0, x1, S, X = p.x0, p.x1, p.S, p.X
    s = Shape().M(x0, X - 5).L(x0 + S, X + 5, x0 + S, w(210, 214)).vh(w(232, 238), p.T - p.O, .6, .62)
    s.frh(x1 - S, w(210, 212), .36, .74, .5).L(x1 - S, X - 5, x1, X + 5, x1, 0, x1 - S + w(10, 14), 0, x1 - S + w(5, 8), w(102, 96))
    return s.toh(w(208, 202), -p.O, .37, .5, .74).hv(x0, w(198, 200), .6, .58)

@glyph('r')
def r(p):
    w = p.w; a = w(104, 78); S = p.S; b = a + S; X = p.X
    s = Shape().M(a, 0).L(a, X - 6, b - w(10, 14), X + w(4, 6), b - w(4, 6), w(400, 420))
    s.toh(w(364, 356), p.XO, 0.34, .5, .64).frh(w(470, 480), w(524, 520), .45, .72, .5)
    s.L(w(443, 440), w(452, 418)).toh(w(350, 338), w(484, 462), .45, .5, .72).frh(b, w(272, 296), 0.34, .64, .5).L(b, 0)
    return s

# ---------------------------------------------------------------- i j l f t

def dot(cx, cy, r, k=.56): return Shape().oval(cx - r, cy - r, cx + r, cy + r, k=.5523)

@glyph('dotlessi')
def dotlessi(p):
    w = p.w; H = w(72, 98); S = p.S; a = w(212, 196); b = a + S; X = p.X
    f0, f1 = w(84, 66), w(424, 442); h0 = w(84, 72)
    return Shape().M(f0, 0).L(f0, H, a, H, a, X - w(71, 96), h0, X - w(75, 100), h0, X - w(10, 10), b, X + 4, b, H, f1, H, f1, 0)

@glyph('i')
def i(p): return dotlessi(p) + dot(255, p.w(724, 730), p.w(63, 80))

@glyph('dotlessj')
def dotlessj(p):
    w = p.w; S = p.S; b = w(356, 370); a = b - S; X = p.X; h0 = w(88, 70)
    s = Shape().M(h0, X - w(75, 100)).L(h0, X - 11, b, X + 4, b, w(6, 0)).vh(w(176, 176), -224, .6, .56)
    s.frh(w(34, 24), w(-182, -186), .45, .72, .5).L(w(62, 66), w(-112, -92)).toh(w(170, 166), w(-146, -124), .45, .5, .72)
    return s.hv(a, w(4, -2), .58, .56).L(a, X - w(71, 96))

@glyph('j')
def j(p): return dotlessj(p) + dot(p.w(314, 312), p.w(724, 730), p.w(63, 80))

@glyph('l')
def l(p):
    w = p.w; S = p.S; a = w(168, 150); b = a + S; A = p.A; h0 = w(56, 44)
    s = Shape().M(h0, A - w(80, 106)).L(h0, A - 14, b, A, b, w(224, 226)).vh(w(344, 344), w(66, 94), .58, .56)
    s.frh(w(436, 432), w(98, 126), .45, .72, .5).L(w(460, 464), w(28, 32)).toh(w(330, 326), -p.O, .45, .5, .72)
    return s.hv(a, w(208, 206), .58, .56).L(a, A - w(76, 101))

@glyph('f')
def f(p):
    w = p.w; S = p.S; a = w(164, 146); b = a + S; X = p.X; H = w(74, 100); l0, l1 = w(40, 28), w(430, 442)
    s = Shape().M(a, 0).L(a, X - H, l0, X - H, l0, X - 7, a, X, a, w(574, 566)).vh(w(344, 340), w(786, 788), .6, .56)
    s.frh(w(466, 474), w(760, 758), .45, .72, .5).L(w(444, 446), w(690, 662)).toh(w(348, 348), w(710, 686), .45, .5, .72)
    return s.hv(b, w(578, 570), .58, .56).L(b, X, l1, X, l1, X - H, b, X - H, b, 0)

@glyph('t')
def t(p):
    w = p.w; S = p.S; a = w(146, 130); b = a + S; X = p.X; H = w(74, 100); l0, l1 = w(34, 22), w(432, 446)
    s = Shape().M(a, X - H).L(l0, X - H, l0, X - 7, a + 1, X + 1, a + w(11, 13), w(692, 700), b, w(692, 700), b, X, l1, X, l1, X - H, b, X - H, b, w(194, 200))
    s.vh(w(318, 322), w(66, 92), .58, .56).frh(w(432, 436), w(102, 124), .45, .72, .5).L(w(454, 466), w(32, 32))
    return s.toh(w(300, 296), -p.O, .45, .5, .72).hv(a, w(184, 190), .58, .56)

# ---------------------------------------------------------------- o c e

@glyph('o')
def o(p):
    w = p.w
    return Shape().oval(p.o0, -p.O, p.o1, p.XO, 12, w(17, 16), k=(.575, .575), j=(.585, .575)) \
        + Shape().oval(p.o0 + p.R, p.T - p.O, p.o1 - p.R, p.XO - p.T, w(14, 14), w(22, 22), k=(.575, .575), j=(.585, .58), hole=True)

@glyph('c')
def c(p):
    w = p.w; a = w(54, 42)
    s = Shape().M(w(452, 462), w(52, 58)).toh(w(284, 284), -p.O, .45, .5, .72).hv(a, w(256, 258), .57, .55).vh(w(294, 296), p.XO, .55, .56)
    s.frh(w(449, 460), w(506, 504), .45, .72, .5).L(w(414, 411), w(438, 412)).toh(w(292, 296), p.XO - w(80, 106), .45, .5, .72)
    s.hv(a + w(92, 126), w(264, 264), .57, .56).vh(w(286, 288), w(66, 93), .56, .57).frh(w(420, 420), w(122, 144), .45, .72, .5)
    return s

@glyph('e')
def e(p):
    w = p.w; a = w(42, 30); b = w(456, 468); i = a + w(90, 125); r = b - w(85, 115)
    s = Shape().M(w(442, 450), w(54, 60)).toh(w(266, 264), -p.O, .45, .5, .72).hv(a, w(257, 258), .58, .575).vh(w(258, 260), p.XO, .575, .575)
    s.hv(b, w(314, 312), .585, .575).C(b - w(4, 6), w(254, 236), 'v', (.12, 1), .5, .5).L(i - 2, w(235, 216))
    s.C(w(276, 282), w(66, 91), 'v', 'h', .6, .6).frh(w(412, 414), w(121, 145), .45, .72, .5)
    s.M(i, w(306, 310)).L(r, w(323, 325)).C(w(256, 256), p.XO - w(74, 98), 'v', 'h', .6, .62)
    return s.C(i, w(306, 310), 'h', (.09, 1), .6, .58)

# ---------------------------------------------------------------- a s

@glyph('a')
def a(p):
    w = p.w; S = p.S; b = w(428, 440); c = b - S; l0 = w(42, 30)
    s = Shape().M(w(72, 62), w(496, 494)).toh(w(244, 246), p.XO, .45, .5, .72).hv(b, w(358, 356), .6, .56).L(b, w(140, 148))
    s.C(b + w(13, 15), 0, 'v', (-.22, 1), .5, .5).L(c + w(21, 24), 0, c + w(9, 11), w(80, 76)).toh(w(190, 180), -p.O, 0.4, .5, .64)
    s.hv(l0, w(152, 154), .57, .56).vh(w(254, 252), w(352, 360), .56, .57).frh(c, w(322, 340), .45, .72, .5).L(c, w(352, 356))
    s.vh(w(236, 232), p.XO - w(76, 104), .58, .56).frh(w(102, 104), w(428, 408), .45, .72, .5)
    s.M(c, w(262, 258)).toh(w(260, 256), w(288, 274), .45, .5, .72).hv(l0 + w(89, 120), w(155, 166), .57, .56).vh(w(212, 216), w(60, 86), .56, .57)
    return s.frh(c, w(168, 174), 0.4, .64, .5)

@glyph('s')
def s(p):
    w = p.w; T = w(74, 100); Rl = w(88, 118)
    a, b = w(58, 48), w(444, 456); sl = (-58, w(18, 17))
    s = Shape().M(w(86, 92), w(128, 146)).toh(w(250, 252), T - p.O + 1, .45, .5, .72).hv(b - Rl, w(146, 150), .58, .56)
    s.C(w(232, 228), w(246, 230), 'v', sl, .74, .52).C(a, w(404, 400), None, 'v', .5, .74).vh(w(260, 260), p.XO, .56, .57)
    s.frh(w(428, 440), w(510, 508), .45, .72, .5).L(w(398, 398), w(442, 412)).toh(w(258, 260), p.XO - T, .45, .5, .72).hv(a + Rl, w(410, 404), .57, .56)
    s.C(w(270, 276), w(318, 334), 'v', sl, .74, .52).C(b, w(154, 158), None, 'v', .5, .74).vh(w(246, 246), -p.O, .56, .57).frh(w(54, 48), w(62, 64), .45, .72, .5)
    return s

# ---------------------------------------------------------------- b d p q g

Q = (.38, .5, .74); Z = (.38, .74, .5); K = (.575, .575); J = (.585, .575)

def bowl_right(p, s):
    """The inside of b and p."""
    w = p.w; x = p.x0 + p.S
    s.M(x, w(342, 340)).L(x, w(184, 190)).toh(w(252, 252), p.T - p.O, *Q).hv(p.o1 - p.R, w(286, 288), *K)
    return s.vh(w(262, 262), p.XO - p.T, *J).frh(x, w(342, 340), *Z)

@glyph('b')
def b(p):
    w = p.w; a, S = p.x0, p.S
    s = Shape().M(a, 0).L(a, p.A - 8, a + S, p.A, a + S, w(450, 460)).toh(w(286, 288), p.XO, *Q).hv(p.o1, w(294, 296), *J)
    return s.vh(w(258, 258), -p.O, *K).frh(a + S - w(6, 8), w(92, 84), *Z).L(a + S - w(12, 16), 0) and bowl_right(p, s)

@glyph('p')
def p_(p):
    w = p.w; a, S = p.x0, p.S
    s = Shape().M(a, -210).L(a, p.X - 6, a + S - w(10, 14), p.X + w(4, 6), a + S - w(5, 8), w(442, 454)).toh(w(286, 288), p.XO, *Q)
    s.hv(p.o1, w(294, 296), *J).vh(w(258, 258), -p.O, *K).frh(a + S, w(66, 62), *Z).L(a + S, -210)
    return bowl_right(p, s)

def bowl_left(p, s):
    """The inside of d and q."""
    w = p.w; x = p.x1 - p.S
    s.M(x, w(386, 384)).toh(w(248, 248), p.XO - p.T, *Q).hv(p.o0 + p.R, w(262, 262), *K).vh(w(236, 238), p.T - p.O, *J)
    return s.frh(x, w(206, 208), *Z)

@glyph('d')
def d(p):
    w = p.w; b, S = p.x1, p.S; c = b - S
    s = Shape().M(b, p.A).L(b, 0, c + w(12, 16), 0, c + w(6, 8), w(100, 92)).toh(w(212, 210), -p.O, *Q).hv(p.o0, w(254, 256), *J)
    return bowl_left(p, s.vh(w(242, 242), p.XO, *K).frh(c, w(484, 492), *Z).L(c, p.A - 8))

@glyph('q')
def q(p):
    w = p.w; b, S, X = p.x1, p.S, p.X; c = b - S
    s = Shape().M(c + w(11, 14), X - 5).L(b, X + 5, b, -210, c, -210, c, w(88, 86)).toh(w(212, 210), -p.O, *Q).hv(p.o0, w(254, 256), *J)
    return bowl_left(p, s.vh(w(242, 242), p.XO, *K).frh(c + w(5, 7), w(456, 466), *Z))

@glyph('g')
def g(p):
    w = p.w; b, S, X = p.x1, p.S, p.X; c = b - S; f = w(2, 6)
    s = Shape().M(c + w(11, 14), X - 5).L(b, X + 5, b, w(24, 26)).vh(w(222, 222), -224, .6, .58).frh(w(48, 38), w(-172, -172), .45, .72, .5)
    s.L(w(78, 78), w(-102, -78)).toh(w(220, 220), w(-148, -124), .45, .5, .72).hv(c, w(16, 22), .6, .58).L(c, w(106, 104))
    s.toh(w(212, 210), f, *Q).hv(p.o0, w(266, 268), *J).vh(w(242, 242), p.XO, *K).frh(c + w(5, 7), w(456, 466), *Z)
    s.M(c, w(378, 380)).toh(w(248, 248), p.XO - p.T, *Q).hv(p.o0 + p.R, w(274, 274), *K).vh(w(236, 238), f + w(76, 100), *J)
    return s.frh(c, w(214, 214), *Z)

# ---------------------------------------------------------------- k v w x y z

@glyph('k')
def k(p):
    w = p.w; a, S, X = w(68, 50), p.S, p.X; b = a + S
    return Shape().M(a, 0).L(a, p.A - 8, b, p.A, b, w(300, 312), w(346, 324), X, w(456, 470), X, w(268, 288), w(322, 324), w(482, 490), 0, w(374, 345), 0, w(208, 206), w(256, 240), b, w(186, 176), b, 0)

@glyph('v')
def v(p):
    w = p.w; X = p.X
    return Shape().poly(w(22, 10), X, w(110, 131), X, w(253, 254), w(58, 104), w(395, 376), X, w(478, 490), X, w(292, 306), 0, w(206, 192), 0)

@glyph('w')
def w_(p):
    w = p.w; X = p.X; a = w(15, 10); t = w(73, 98); f0, f1 = w(96, 82), w(171, 183); v = w(136, 140)
    k = w(32, 40); y = w(436, 432)
    return Shape().poly(a, X, a + t, X, v, w(86, 116), 250 - k, y, 250 + k, y, 500 - v, w(86, 116), 500 - a - t, X, 500 - a, X, 500 - f0, 0, 500 - f1, 0, 250, w(334, 288), f1, 0, f0, 0)

@glyph('x')
def x(p):
    w = p.w; X = p.X
    return Shape().poly(w(24, 12), 0, w(203, 180), w(282, 283), w(40, 22), X, w(132, 160), X, w(252, 253), w(348, 368), w(370, 348), X, w(460, 482), X, w(297, 322), w(284, 285), w(476, 488), 0, w(382, 356), 0, w(249, 250), w(218, 194), w(117, 140), 0)

@glyph('y')
def y(p):
    w = p.w; X = p.X; e = (w(476, 490) - w(292, 312), X - w(-36, -26)); i = (w(397, 376) - w(261, 266), X - w(66, 126))
    s = Shape().M(w(22, 8), X).L(w(110, 133), X, w(261, 266), w(66, 126), w(397, 376), X, w(476, 490), X, w(292, 312), w(-36, -26))
    s.C(w(118, 116), -224, e, 'h', .5, .66).frh(w(14, 8), w(-182, -182), .45, .7, .5).L(w(44, 50), w(-114, -92))
    return s.toh(w(118, 118), w(-150, -126), .45, .5, .6).C(w(211, 198), w(-30, -14), 'h', i, .6, .45).L(w(219, 203), w(0, 4))

@glyph('z')
def z(p):
    w = p.w; X = p.X; H = w(74, 100)
    return Shape().poly(w(54, 40), 0, w(54, 40), w(66, 90), w(336, 308), X - H, w(66, 54), X - H, w(66, 54), X, w(444, 458), X, w(444, 458), X - w(66, 90), w(162, 190), H, w(452, 464), H, w(452, 464), 0)
