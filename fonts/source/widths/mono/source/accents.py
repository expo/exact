"""Letters with marks, and the letters made of two."""
from pen import Shape
from letters import G, glyph, dot, dotlessi
from signs import ring

def acute(p, cx, y, cap):
    w = p.w
    h = w(150, 160) if cap else w(192, 198)
    left, right = (w(66, 80), w(152, 178)) if cap else (w(62, 76), w(146, 174))
    return Shape().poly(cx - left, y, cx + w(44, 34), y + h, cx + right, y + h, cx + w(12, 28), y)

def grave(p, cx, y, cap): return acute(p, 0, y, cap).flip(0).move(cx)

def circumflex(p, cx, y, cap):
    w = p.w
    h, t = (w(146, 160), w(88, 78)) if cap else (w(178, 188), w(112, 98))
    a, b, arm = w(164, 184), w(40, 54), w(82, 110)
    return Shape().poly(cx-a, y, cx-b, y+h, cx+b, y+h, cx+a, y, cx+a-arm, y, cx, y+t, cx-a+arm, y)

def dieresis(p, cx, y, cap):
    d, r = p.w(97, 106), p.w(53, 66)
    h = y + (p.w(64, 74) if cap else p.w(86, 89))
    return dot(cx - d, h, r) + dot(cx + d, h, r)

def ring_(p, cx, y, cap):
    w = p.w
    a, b = (w(90, 102), w(92, 95)) if cap else (w(98, 112), w(106, 112))
    return ring(cx, y + (64 if cap else 96), a, b, w(50, 66), w(50, 62))

def tilde(p, cx, y, cap):
    w = p.w
    h = y + 70 - 12 * cap + w(0, 8)
    a, b, u, v = cx - w(170, 188), cx + w(170, 188), cx - 70, cx + 70
    r, k, t = w(74, 84), w(54, 74), w(4, -9)
    s = Shape().M(a, h - 42).toh(u, h + r, .4, .5, .62).S(v, h + t, 'h', 'h', 54, 58).frh(b - k, h + 66, .4, .62, .5)
    return s.L(b, h + 48).toh(v, h - r, .4, .5, .62).S(u, h - t, (-1, 0), (-1, 0), 54, 58).frh(a + k, h - 60, .4, .62, .5)

def cedilla(p, x):
    """x is the attachment point on the c."""
    w = p.w
    s = Shape().M(x - w(26, 36), 20).L(x - w(52, 64), -78, x - w(46, 56), w(-88, -99))
    s.C(x + w(34, 25), w(-128, -129), 'h', 'v', .6, .56).vh(x - 38, w(-173, -160), .57, .58)
    s.frh(x - w(106, 110), w(-158, -144), .45, .6, .5).L(x - w(117, 128), -207)
    s.toh(x - 30, w(-224, -232), .45, .5, .6).hv(x + w(104, 122), -126, .58, .57)
    return s.C(x + w(12, 20), w(-46, -39), 'v', (-1, .1), .57, .55).L(x + w(30, 42), 20)

MARKS = dict(zip('´`^¨~°', (acute, grave, circumflex, dieresis, tilde, ring_)))
CENTRE = dict(a=246, e=256, i=252, n=254, o=252, u=250, y=252, A=250, E=258, I=250, N=250, O=252, U=250, Y=250)
TABLE = {'´': 'áa ée íi óo úu ýy ÁA ÉE ÍI ÓO ÚU ÝY', '`': 'àa èe ìi òo ùu ÀA ÈE ÌI ÒO ÙU', '^': 'âa êe îi ôo ûu ÂA ÊE ÎI ÔO ÛU', '¨': 'äa ëe ïi öo üu ÿy ÄA ËE ÏI ÖO ÜU', '~': 'ãa ñn õo ÃA ÑN ÕO', '°': 'åa ÅA'}

def marked(base, mark):
    cap = base.isupper()
    def f(p):
        b = dotlessi(p) if base == 'i' else G[base](p)
        y = 778 if cap else 630
        if mark == '°' and cap: y = 790
        return b + MARKS[mark](p, CENTRE[base], y, cap)
    return f
for m, l in TABLE.items():
    for pair in l.split(): G[pair[0]] = marked(pair[1], m)

@glyph('ç')
def ccedilla(p): return G['c'](p).join(cedilla(p, 280))
@glyph('Ç')
def Ccedilla(p): return G['C'](p).join(cedilla(p, 280))
@glyph('ø')
def oslash(p):
    a, b = p.w(34, 21), p.w(102, 116)
    return G['o'](p).join(Shape().poly(a, -40, 500-b, 588, 500-a, 588, b, -40))

@glyph('Ø')
def Oslash(p):
    a, b = p.w(24, 12), p.w(92, 108)
    return G['O'](p).join(Shape().poly(a, -40, 500-b, 762, 500-a, 762, b, -40))

def eye(s, p):
    """The right half of æ and œ, from the notch at the top to the notch at the foot."""
    w = p.w
    s.toh(w(358, 360), p.XO, .4, .5, .68).hv(w(479, 488), 312, .58, .57)
    s.C(w(477, 484), w(254, 242), 'v', (.08, 1), .5, .5).L(w(284, 298), w(240, 228))
    s.C(w(376, 380), w(60, 83), (.04, -1), 'h', .6, .58).frh(w(456, 461), w(110, 131), .45, .6, .5)
    return s.L(w(479, 488), w(46, 49)).toh(364, -p.O, .42, .5, .62)

def eyehole(s, p):
    w = p.w
    x, y = w(284, 298), w(309, 315)
    s.M(x, y).L(w(413, 397), w(318, 323)).C(w(354, 351), w(492, 471), 'v', 'h', .6, .6)
    return s.C(x, y, 'h', (.12, 1), .6, .56)

@glyph('æ')
def ae(p):
    w = p.w
    b, y, u = w(215, 203), w(332, 341), w(265, 252)
    s = Shape().M(w(27, 22), w(503, 509)).toh(150, p.XO, .45, .5, .7)
    s.C(253, w(474, 482), 'h', (.35, -1), .6, .5)
    eye(s, p).C(248, w(88, 82), 'h', (-.4, 1), .6, .5)
    s.toh(w(124, 118), -p.O, .42, .5, .64).hv(w(19, 11), w(144, 146), .58, .57)
    s.vh(w(172, 174), y, .57, .58).L(b, y, b, w(362, 368))
    s.vh(142, w(488, 468), .6, .58).frh(w(53, 57), w(435, 419), .45, .7, .5)
    s.M(b, u).L(w(196, 189), u).hv(w(89, 106), w(148, 153), .58, .57)
    s.vh(w(142, 144), w(57, 78), .57, .58).C(b+5, w(160, 163), 'h', (.3, 1), .6, .5)
    s.C(b, u, (-.1, 1), 'v', .5, .5)
    return eyehole(s, p)

@glyph('œ')
def oe(p):
    w = p.w
    y = w(468, 479)
    s = Shape().M(251, y)
    eye(s, p).C(249, w(82, 74), 'h', (-.4, 1), .6, .5)
    s.toh(140, -p.O, .42, .5, .68).hv(w(18, 11), 256, .59, .57).vh(154, p.XO, .57, .59)
    s.C(251, y, 'h', (.4, -1), .6, .5)
    s.M(151, w(489, 472)).hv(w(86, 105), w(252, 258), .59, .57)
    s.vh(w(143, 146), w(59, 80), .57, .59).hv(w(216, 204), 292, .59, .57)
    s.vh(151, w(489, 472), .57, .59)
    return eyehole(s, p)

def cap_eye(s, p, r):
    w = p.w
    a, b, c = w(470, 482), w(446, 459), w(480, 490)
    h = w(72, 99)
    m, y = w(344, 322), w(74, 101)
    return s.L(a, 722, a, 722-h, r, 722-h, r, m+h, b, m+h, b, m, r, m, r, y, c, y, c, 0)

@glyph('Æ')
def AE(p):
    w = p.w
    x, m, y = w(234, 220), w(176, 135), w(248, 233)
    s = Shape().M(w(12, 4), 0).L(w(206, 188), 722)
    cap_eye(s, p, w(306, 323)).L(x, 0, x, m, w(130, 139), m, w(88, 107), 0)
    return s.poly(w(147, 156), y, x, y, x, w(612, 557))

@glyph('Œ')
def OE(p):
    w = p.w
    x, y = w(224, 217), w(74, 103)
    s = Shape().M(w(214, 211), 0).hv(w(16, 8), 340, .58, .57).vh(x, 722, .57, .58)
    cap_eye(s, p, w(296, 320))
    s.M(x, y).L(x, 722-w(73, 102)).C(w(88, 113), 348, 'h', 'v', .56, .58)
    return s.C(x, y, 'v', 'h', .58, .56)

@glyph('ß')
def germandbls(p):
    w = p.w
    a = w(58, 41)
    s = Shape().M(a, 0).L(a, 544).vh(254, w(786, 788), .59, .58).hv(w(428, 448), w(612, 608), .58, .57)
    s.C(w(351, 372), w(470, 464), 'v', (-1.05, -1), .9, .4)
    s.C(w(294, 325), w(372, 377), None, 'v', .4, .9).C(w(358, 378), w(296, 313), 'v', (1.3, -1), .9, .45)
    s.C(w(460, 477), w(148, 151), None, 'v', .45, .8).vh(w(302, 308), -p.O, .57, .58)
    s.frh(w(180, 197), w(24, 19), .45, .7, .5).L(w(204, 219), w(92, 115))
    s.toh(w(296, 299), w(62, 88), .45, .5, .66).hv(w(374, 356), w(140, 150), .58, .57)
    s.C(w(300, 295), w(236, 225), 'v', (-1.3, 1), .9, .45)
    s.C(w(210, 212), w(366, 362), None, 'v', .45, .8)
    s.C(w(284, 278), w(498, 500), 'v', (1.05, 1), .85, .4)
    s.C(w(344, 331), w(606, 604), None, 'v', .4, .85).vh(w(250, 248), w(710, 685), .57, .58)
    return s.hv(a+p.S, 548, .59, .58).L(a+p.S, 0)
