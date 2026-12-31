"""Punctuation, operators, brackets and money. Paired measures are w(regular, bold)."""
import math
from pen import Shape
from letters import glyph, dot, c as small_c
from capitals import S as cap_S

MID = 310   # the height of the middle of every operator

def ring(cx, cy, rx, ry, sx, sy, hole=True):
    k = (.5523, .5523)
    s = Shape().oval(cx - rx, cy - ry, cx + rx, cy + ry, k=k)
    return s + Shape().oval(cx - rx + sx, cy - ry + sy, cx + rx - sx, cy + ry - sy, k=k, hole=True) if hole else s

# ---------------------------------------------------------------- points

def r_(p): return p.w(67, 86)

@glyph('.')
def period(p): return dot(250, r_(p) - 9, r_(p))

def comma_at(cx, cy, k):
    """A round head and a tail that swings down to the left."""
    pt = lambda x, y: (cx + x * k, cy + y * k)
    s = Shape().M(*pt(-116, -176)).C(*pt(-24, -58), (1, .85), (.22, 1), .55, .5).C(*pt(-76, 6), (-4, 1), 'v', .55, .55).vh(*pt(2, 78)).hv(*pt(82, -12), .58, .56)
    return s.C(*pt(-73, -227), 'v', (-1, -.66), .62, .5)

@glyph(',')
def comma(p): return comma_at(p.w(246, 248), r_(p) - p.w(5, 10), p.w(.9, 1.12))

@glyph(':')
def colon(p): return period(p) + dot(250, p.X + 11 - r_(p), r_(p))

@glyph(';')
def semicolon(p): return comma(p) + dot(p.w(248, 250), p.X + 11 - r_(p), r_(p))

@glyph('…')
def ellipsis(p):
    r = p.w(50, 62)
    return dot(84, r-5, r) + dot(250, r-5, r) + dot(416, r-5, r)

@glyph('·')
def middot(p): return dot(250, MID, r_(p))

@glyph('•')
def bullet(p): return dot(250, MID, p.w(124, 153))

@glyph('!')
def exclam(p):
    w = p.w; a, b = w(49, 69), w(34, 45); y = w(226, 250)
    return Shape().poly(250 - a, 722, 250 + a, 722, 250 + b, y, 250 - b, y) + period(p)

@glyph('?')
def question(p):
    w = p.w; H = w(80, 110)
    s = Shape().M(w(62, 52), w(640, 632)).toh(w(254, 254), 735 + w(0, 1), .45, .5, .72).hv(w(434, 450), w(556, 548), .58, .57).C(w(332, 344), w(362, 352), 'v', (1.3, 1), .72, .5)
    s.C(w(282, 304), w(250, 266), None, 'v', .55, .5).L(w(282, 304), w(228, 250), w(205, 192), w(228, 250), w(205, 192), w(258, 280)).C(w(281, 266), w(422, 438), 'v', (1.3, 1), .5, .55)
    s.C(w(344, 330), w(548, 542), None, 'v', .5, .72).vh(w(246, 242), 735 - H, .57, .58).frh(w(106, 118), w(577, 548), .45, .72, .5)
    return s + dot(w(244, 248), r_(p) - 9, r_(p))

@glyph('¡')
def exclamdown(p): return exclam(p).turn(500, 548)

@glyph('¿')
def questiondown(p): return question(p).turn(500, 548)

@glyph("'")
def quotesingle(p):
    w = p.w; a, b = w(47, 62), w(34, 45)
    return Shape().poly(250 - a, 762, 250 + a, 762, 250 + b, w(488, 476), 250 - b, w(488, 476))

@glyph('"')
def quotedbl(p):
    w = p.w
    a, b, y = w(43, 56), w(31, 40), w(486, 476)
    def stroke(c):
        return Shape().poly(c - a, 762, c + a, 762, c + b, y, c - b, y)
    x = w(160, 151)
    return stroke(x) + stroke(500 - x)

@glyph('`')
def grave(p):
    w = p.w
    return Shape().poly(w(124, 98), 772, w(226, 242), 772, w(368, 396), 562, w(294, 282), 562)

@glyph('’')
def quoteright(p): return comma_at(256, p.w(684, 673), p.w(.82, 1.07))

@glyph('‘')
def quoteleft(p): return quoteright(p).turn(500, p.w(1244, 1186))

@glyph('”')
def quotedblright(p):
    y, k = p.w(684, 675), p.w(.82, 1.03)
    return comma_at(p.w(160, 148), y, k) + comma_at(p.w(352, 364), y, k)

@glyph('“')
def quotedblleft(p): return quotedblright(p).turn(500, p.w(1244, 1196))

def chevrons(p, a):
    w = p.w
    x, b = w(132, 127), w(184, 195)
    return Shape().poly(a, w(262, 256), a, w(286, 292), a+x, w(478, 490),
                        a+b, w(440, 437), a+w(72, 97), 274, a+b, w(108, 111),
                        a+x, w(70, 58))

@glyph('«')
def guillemotleft(p): return chevrons(p, p.w(46, 36)) + chevrons(p, 256)

@glyph('»')
def guillemotright(p): return guillemotleft(p).flip(500)

# ---------------------------------------------------------------- lines

@glyph('-')
def hyphen(p):
    h, a = p.w(41, 54), p.w(74, 64)
    return Shape().box(a, MID - h, 500 - a, MID + h)

@glyph('–')
def endash(p):
    a = p.w(28, 20)
    return Shape().box(a, p.w(238, 224), 500-a, p.w(309, 328))

@glyph('—')
def emdash(p): return Shape().box(0, p.w(238, 224), 500, p.w(309, 328))

@glyph('_')
def underscore(p): return Shape().box(0, p.w(-145, -158), 500, p.w(-75, -58))

@glyph('|')
def bar(p):
    a = p.w(216, 201)
    return Shape().box(a, -142, 500 - a, 782)

@glyph('/')
def slash(p):
    a, b = p.w(44, 28), p.w(115, 130)
    return Shape().poly(a, -118, 500-b, 778, 500-a, 778, b, -118)

@glyph('\\')
def backslash(p): return slash(p).flip(500)

# ---------------------------------------------------------------- operators

def cross(p, y, span):
    a, b = p.w(60, 48), p.w(210, 196)
    c, d, h = 500 - b, 500 - a, p.w(40, 53)
    return Shape().poly(a, y-h, a, y+h, b, y+h, b, y+span, c, y+span, c, y+h,
                        d, y+h, d, y-h, c, y-h, c, y-span, b, y-span, b, y-h)

@glyph('+')
def plus(p): return cross(p, MID, p.w(202, 212))

@glyph('−')
def minus(p):
    h, a = p.w(40, 53), p.w(60, 48)
    return Shape().box(a, MID - h, 500 - a, MID + h)

@glyph('=')
def equal(p):
    w = p.w; a = w(60, 50); g = w(62, 57); h = w(80, 105)
    return Shape().box(a, MID + g, 500 - a, MID + g + h) + Shape().box(a, MID - g - h, 500 - a, MID - g)

def less_at(p, y, h, a, b):
    """The sharp end points left. h is half the height."""
    w = p.w
    tip, dx, dy = w(13, 20), w(38, 54), w(65, 90)
    return Shape().poly(a, y - tip, a, y + tip, b - dx, y + h, b, y + h - dy,
                        a + w(101, 140), y, b, y - h + dy, b - dx, y - h)

@glyph('<')
def less(p): return less_at(p, MID, p.w(232, 246), p.w(58, 43), p.w(424, 440))

@glyph('>')
def greater(p): return less(p).flip(500)

@glyph('≤')
def lessequal(p):
    a = p.w(60, 48)
    return less_at(p, p.w(374, 386), p.w(206, 218), a, p.w(432, 448)) + Shape().box(a, 0, 500-a, p.w(76, 102))

@glyph('≥')
def greaterequal(p): return lessequal(p).flip(500)

@glyph('≠')
def notequal(p):
    w = p.w
    return equal(p).join(Shape().poly(w(124, 104), w(46, 30), w(304, 292), w(574, 590),
                                     w(376, 396), w(574, 590), w(196, 208), w(46, 30)))

@glyph('±')
def plusminus(p):
    a = p.w(60, 48)
    return cross(p, p.w(370, 384), p.w(206, 210)) + Shape().box(a, 0, 500-a, p.w(76, 102))

@glyph('×')
def multiply(p):
    a, b = p.w(174, 189), p.w(27, 38)
    return Shape().poly(250 - a, MID + a - 2 * b, 250 - a + 2 * b, MID + a, 250, MID + 2 * b, 250 + a - 2 * b, MID + a, 250 + a, MID + a - 2 * b, 250 + 2 * b, MID,
                        250 + a, MID - a + 2 * b, 250 + a - 2 * b, MID - a, 250, MID - 2 * b, 250 - a + 2 * b, MID - a, 250 - a, MID - a + 2 * b, 250 - 2 * b, MID)

@glyph('÷')
def divide(p):
    r, h = p.w(56, 72), p.w(190, 210)
    return minus(p) + dot(250, MID + h, r) + dot(250, MID - h, r)

def wave(p, y, h, t):
    """One swing up and one down."""
    u, v = 164, 338
    a, b, k = p.w(38, 27), p.w(464, 473), p.w(66, 88)
    s = Shape().M(a, y - 48).toh(u, y + h, .4, .5, .62).S(v, y - h + t, 'h', 'h', 66, 72).frh(b - k, y + 62, .4, .62, .5)
    return s.L(b, y + 45).toh(v, y - h, .4, .5, .62).S(u, y + h - t, (-1, 0), (-1, 0), 66, 72).frh(a + k, y - 65, .4, .62, .5)

@glyph('~')
def tilde(p): return wave(p, MID, p.w(99, 118), p.w(77, 108))

@glyph('≈')
def approx(p):
    h, t, d = p.w(84, 96), p.w(66, 92), p.w(103, 116)
    return wave(p, MID + d, h, t) + wave(p, MID - d, h, t)

@glyph('^')
def caret(p):
    a, b, k = p.w(54, 32), p.w(138, 148), p.w(24, 35)
    return Shape().poly(a, 388, 250-k, 724, 250+k, 724, 500-a, 388, 500-b, 388, 250, p.w(616, 582), b, 388)

@glyph('¬')
def logicalnot(p):
    a, b = p.w(58, 46), p.w(440, 454)
    y, t = p.w(349, 338), p.w(76, 106)
    return Shape().poly(a, y, a, y + t, b, y + t, b, 160, b - t, 160, b - t, y)

@glyph('*')
def asterisk(p):
    s = Shape()
    for i in range(6):
        a = math.radians(60 * i)
        R = p.w(200, 212) if i % 3 == 0 else p.w(206, 218)
        e, c = p.w(34, 48), p.w(23, 31)
        def f(x, y):
            return (250 + x * math.cos(a) - y * math.sin(a), MID + x * math.sin(a) + y * math.cos(a))
        s += Shape().poly(*f(-c, -8), *f(-e, R), *f(e, R), *f(c, -8))
    return s

@glyph('°')
def degree(p): return ring(250, p.w(580, 570), p.w(142, 158), p.w(154, 166), p.w(62, 85), p.w(60, 83))

# ---------------------------------------------------------------- brackets

@glyph('(')
def parenleft(p):
    w = p.w; x, t = w(169, 147), w(82, 124); e = w(372, 366); f = w(410, 418); y = w(764, 744)
    s = Shape().M(e, 800).L(f, y).C(x + t, 320, (1, w(1.2, 1.25)), 'v', .5, .62).C(f, 640 - y, 'v', (1, -w(1.2, 1.25)), .62, .5).L(e, -160)
    return s.C(x, 320, (1, -1.02), 'v', .5, .62).C(e, 800, 'v', (1, 1.02), .62, .5)

@glyph(')')
def parenright(p): return parenleft(p).flip(500)

@glyph('[')
def bracketleft(p):
    x, e, h = p.w(178, 158), p.w(402, 418), p.w(64, 90)
    b = x + p.w(75, 105)
    return Shape().poly(x, -142, x, 782, e, 782, e, 782-h, b, 782-h, b, -142+h, e, -142+h, e, -142)

@glyph(']')
def bracketright(p): return bracketleft(p).flip(500)

@glyph('{')
def braceleft(p):
    w = p.w; a, b = w(213, 191), w(288, 306); e = w(430, 438); t = w(68, 94); m, h = w(76, 60), w(25, 39); k = w(186, 206)
    s = Shape().M(e, 782).L(e, 782 - t, e - 20, 782 - t).hv(b, w(590, 580), .6, .58).L(b, w(520, 512)).C(k, 320, 'v', (3.6, 1), .66, .5)
    s.C(b, w(120, 128), (3.6, -1), 'v', .5, .66).L(b, w(50, 60)).vh(e - 20, -142 + t, .58, .6).L(e, -142 + t, e, -142, e - 38, -142).hv(a, w(50, 60), .6, .58)
    s.L(a, w(116, 124)).C(m, 320 - h, 'v', (5, -.4), .64, .5).L(m, 320 + h).C(a, w(524, 516), (5, .4), 'v', .5, .64).L(a, w(590, 580)).vh(e - 38, 782, .58, .6)
    return s

@glyph('}')
def braceright(p): return braceleft(p).flip(500)

# ---------------------------------------------------------------- & @ # $ %

@glyph('&')
def ampersand(p):
    # Separate the two crossings. The diagonal should carry through both of them.
    w = p.w
    s = Shape().M(w(375, 354), 0).L(w(336, 326), w(58, 47))
    s.toh(w(196, 184), -p.O, .42, .5, .64).hv(w(29, 16), w(178, 184), .58, .57)
    s.C(w(151, 125), w(391, 389), 'v', (1.3, 1), .6, .55)
    s.C(w(89, 70), w(562, 566), (-.85, 1), 'v', .5, .62)
    s.vh(238, 722 + p.O, .57, .58).hv(w(379, 395), w(582, 578), .58, .57)
    s.C(w(245, 266), w(384, 381), 'v', (1.6, 1), .64, .5).L(w(345, 340), w(220, 256))
    s.C(w(395, 385), w(390, 402), (.56, 1), (.24, 1), .5, .5)
    s.L(w(464, 481), w(372, 379)).C(w(388, 397), w(150, 160), (.24, 1), (.7, 1), .5, .5)
    s.L(w(477, 488), 0)
    s.M(w(186, 169), w(333, 314)).C(w(105, 124), w(186, 191), (-1.2, -1), 'v', .5, .58)
    s.vh(w(208, 211), w(58, 84), .57, .58).frh(w(303, 277), w(120, 131), .45, .7, .5)
    s.M(w(207, 210), w(446, 470)).C(w(308, 297), w(580, 577), (1.35, 1), 'v', .5, .66)
    s.vh(238, w(670, 647), .57, .58).hv(w(159, 176), w(568, 576), .58, .57)
    return s.C(w(207, 210), w(446, 470), 'v', (.7, -1), .62, .5)

@glyph('@')
def at(p):
    # The eye grows in height. Keep a channel on either side of the a, and
    # give the bottom of the return more room than the top at the shoulder.
    w = p.w
    s = Shape().M(w(398, 408), w(-68, -61)).toh(250, -116, .45, .5, .7)
    s.hv(w(21, 12), 258, .58, .58).vh(w(278, 276), w(730, 742), .58, .58)
    s.hv(w(479, 488), w(404, 402), .58, .57).vh(w(383, 373), w(102, 94), .6, .58)
    s.C(w(307, 295), w(174, 161), 'h', (-.28, 1), .5, .5)
    s.toh(w(221, 215), w(113, 104), .42, .5, .6).hv(w(127, 135), 274, .58, .57)
    s.vh(w(243, 235), w(505, 513), .57, .58)
    s.C(w(310, 300), w(450, 460), 'h', (.45, -1), .55, .5)
    s.L(w(317, 307), w(495, 504), w(366, 370), w(495, 504), w(352, 357), w(254, 264))
    s.C(w(382, 379), w(162, 175), (.056, 1), 'h', .7, .62)
    s.hv(w(425, 415), w(398, 402), .55, .57).vh(w(274, 272), w(671, 660), .57, .58)
    s.hv(w(77, 89), 258, .58, .58).vh(254, w(-55, -31), .58, .58)
    s.frh(w(379, 380), w(-13, 18), .45, .7, .5)
    s.M(w(303, 290), w(382, 376))
    s.C(w(253, 251), w(447, 433), 'v', 'h', .55, .55)
    s.hv(w(181, 204), 276, .57, .56).vh(w(232, 238), w(172, 183), .57, .58)
    return s.C(w(296, 284), w(264, 260), 'h', (.056, 1), .55, .55)

@glyph('#')
def numbersign(p):
    w = p.w
    a, b, y = w(20, 14), w(470, 475), w(197, 181)
    h, t = w(59, 84), w(59, 85)
    s = Shape().box(a, y, b, y + h) + Shape().box(w(32, 25), 722-y-h, 500-a, 722-y)
    for x in (w(82, 65), w(274, 266)):
        s += Shape().poly(x, 0, x + 92, 722, x + 92 + t, 722, x + t, 0)
    return s

@glyph('$')
def dollar(p):
    w = p.w
    s = cap_S(p).scale(.98, .92, 250, 0).move(1, 28)
    a, b = w(216, 202), w(282, 296)
    return s.join(Shape().box(a, 670, b, 794)).join(Shape().box(a, -78, b, 46))

@glyph('%')
def percent(p):
    w = p.w
    a, t = w(66, 50), w(64, 94)
    x, y = w(121, 124), w(573, 572)
    dims = w(109, 118), w(143, 149), w(57, 78), w(54, 74)
    s = ring(x, y, *dims) + ring(500 - x, 712 - y, *dims)
    return s + Shape().poly(a, 0, 500 - a - t, 712, 500 - a, 712, a + t, 0)

# ---------------------------------------------------------------- § ¶ © ® µ

@glyph('§')
def section(p):
    w = p.w
    d = (-66, 27)
    s = Shape().M(w(396, 390), w(606, 581)).toh(262, w(662, 636), .45, .5, .72)
    s.hv(w(160, 177), w(586, 581), .58, .57).C(w(279, 285), w(477, 489), 'v', d, .74, .5)
    s.C(w(438, 454), 292, None, 'v', .5, .72).C(w(356, 378), w(142, 155), 'v', (.9, 1), .95, .4)
    s.C(w(415, 432), 22, (.95, -1), 'v', .4, .95).vh(236, w(-136, -144), .57, .58)
    s.frh(w(60, 46), w(-68, -66), .45, .7, .5).L(w(94, 99), w(-6, 23))
    s.toh(236, w(-62, -39), .45, .5, .7).hv(w(342, 322), 20, .58, .57)
    s.C(w(221, 215), w(128, 115), 'v', d, .74, .5).C(w(62, 46), 311, None, 'v', .5, .72)
    s.C(w(143, 122), w(458, 445), 'v', (.9, 1), .95, .4)
    s.C(w(87, 68), 578, (-.95, 1), 'v', .4, .95).vh(264, w(735, 742), .57, .58)
    s.frh(w(430, 444), w(670, 672), .45, .7, .5)
    s.M(w(201, 205), w(421, 412)).C(w(134, 149), 317, (-1.6, -1), 'v', .5, .62)
    s.C(249, w(197, 211), 'v', (2.58, -1), .62, .5).L(w(298, 295), w(178, 193))
    s.C(w(366, 351), 286, (1.6, 1), 'v', .5, .62)
    return s.C(251, w(402, 394), 'v', (-2.63, 1), .62, .5)

@glyph('¶')
def paragraph(p):
    w = p.w
    a, b, t, h = w(206, 183), w(346, 339), w(70, 96), w(654, 629)
    s = Shape().M(a, -130).L(a, w(303, 284))
    s.hv(w(38, 18), w(512, 502), .58, .57).vh(230, 722, .57, .58)
    return s.L(w(470, 484), 722, w(470, 484), h, b+t, h, b+t, -130,
               b, -130, b, h, a+t, h, a+t, -130)

def enclosure(p):
    return ring(250, 361, p.w(238, 244), p.w(268, 284), p.w(45, 64), p.w(46, 66))

@glyph('©')
def copyright(p):
    w = p.w
    s = Shape().M(w(362, 369), w(266, 263)).toh(268, w(213, 203), .45, .5, .7)
    s.hv(w(136, 121), 358, .58, .57).vh(272, w(509, 521), .57, .58)
    s.frh(w(362, 370), w(460, 459), .45, .7, .5).L(w(333, 327), w(425, 411))
    s.toh(272, w(459, 451), .45, .5, .7).hv(w(187, 195), 360, .58, .57)
    s.vh(269, w(263, 272), .57, .58).frh(w(334, 327), w(300, 311), .45, .7, .5)
    return enclosure(p) + s

@glyph('®')
def registered(p):
    w = p.w
    a, b = w(166, 150), w(215, 217)
    lo, hi = w(213, 208), w(509, 514)
    s = Shape().M(a, lo).L(a, hi, 252, hi).hv(w(348, 355), 420, .6, .58)
    s.C(w(297, 309), w(342, 340), 'v', (2, 1), .6, .5)
    s.L(w(362, 370), lo, w(306, 292), lo, w(249, 242), w(331, 320), b, w(331, 320), b, lo)
    s.M(b, w(374, 378)).L(250, w(374, 378)).hv(w(299, 287), 419, .58, .57)
    s.vh(250, w(465, 455), .57, .58).L(b, w(465, 455))
    return enclosure(p) + s

@glyph('µ')
def mu(p):
    w = p.w
    a, d, X = w(56, 40), w(428, 444), p.X
    b, c = a+p.S, d-p.S
    s = Shape().M(a, -210).L(a, X-5, b, X+5, b, w(210, 214))
    s.vh(w(222, 230), p.T-p.O, .6, .62).frh(c, w(210, 212), .36, .74, .5)
    s.L(c, X-5, d, X+5, d, w(140, 152)).C(w(448, 468), 4, 'v', (-.4, 1), .5, .5).L(w(376, 364), -12)
    s.C(w(350, 335), w(100, 92), (-w(.28, .35), 1), (.06, -1), .5, .5).toh(w(212, 206), -p.O, .4, .5, .7)
    s.C(w(128, 141), w(34, 28), 'h', (-.9, 1), .5, .5)
    return s.C(b, -90, (w(.12, .17), -1), 'v', .5, .5).L(b, -210)

# ---------------------------------------------------------------- money

@glyph('€')
def euro(p):
    w = p.w
    s = Shape().M(w(476, 485), w(60, 64)).toh(326, -p.O, .45, .5, .72)
    s.hv(w(86, 69), 340, .58, .57).vh(338, 722 + p.O, .57, .58)
    s.frh(w(477, 486), w(670, 666), .45, .72, .5).L(w(437, 428), w(605, 576))
    s.toh(338, w(657, 628), .45, .5, .7).hv(w(175, 191), 349, .59, .58)
    s.vh(332, w(65, 94), .58, .59).frh(w(438, 432), w(126, 156), .45, .7, .5)
    a, h = w(16, 9), w(62, 85)
    lo, hi = w(310, 314), w(409, 407)
    return s.join(Shape().box(a, lo-h, w(366, 379), lo)).join(Shape().box(a, hi, w(392, 405), hi+h))

@glyph('£')
def sterling(p):
    w = p.w
    a, b, y, h = w(42, 27), w(384, 402), w(309, 294), w(377, 387)
    e, t = w(464, 478), w(77, 105)
    s = Shape().M(w(36, 24), 0).L(w(36, 24), w(74, 100))
    s.C(w(141, 126), w(242, 235), (1, .42), 'v', .55, .55)
    s.C(w(134, 120), y, 'v', (-.18, 1), .5, .5).L(a, y, a, h, w(120, 103), h)
    s.C(w(104, 88), 506, (-.2, 1), 'v', .5, .55).vh(306, 722 + p.O, .57, .58)
    s.frh(e, w(666, 662), .45, .72, .5).L(w(427, 420), w(601, 573))
    s.toh(306, w(657, 628), .45, .5, .7).hv(w(188, 206), 510, .58, .57)
    s.C(w(207, 223), h, 'v', (.2, -1), .5, .5).L(b, h, b, y, w(218, 236), y)
    s.C(w(223, 240), w(248, 242), (.12, -1), 'v', .5, .5)
    return s.C(w(150, 179), t, 'v', (-1, -.75), .55, .5).L(e, t, e, 0)

@glyph('¥')
def yen(p):
    w = p.w
    a, b, y = w(16, 7), 250-p.CS/2, w(296, 282)
    s = Shape().poly(a, 722, w(110, 138), 722, 252, w(380, 407), w(392, 366), 722,
                     500-a, 722, 500-b, y, 500-b, 0, b, 0, b, y)
    x, h = w(62, 49), w(66, 87)
    for u in (w(137, 115), w(281, 268)):
        s = s.join(Shape().box(x, u, 500-x, u+h))
    return s

@glyph('¢')
def cent(p):
    a, b = p.w(254, 241), p.w(322, 335)
    s = small_c(p).scale(.98, 1, 250, 0).move(0, 41)
    return s.join(Shape().box(a, 560, b, 716)).join(Shape().box(a, p.w(-90, -98), b, 66))

# ---------------------------------------------------------------- arrows and the tick

@glyph('←')
def arrowleft(p):
    w = p.w
    a, x, h = w(22, 13), w(152, 190), w(36, 50)
    u, v, k, m = w(216, 221), w(266, 290), w(202, 224), w(154, 157)
    return Shape().poly(a, MID, u, MID+k, v, MID+m, x, MID+h, 500-a, MID+h,
                        500-a, MID-h, x, MID-h, v, MID-m, u, MID-k)

@glyph('→')
def arrowright(p): return arrowleft(p).flip(500)

@glyph('↑')
def arrowup(p):
    w = p.w
    a, b, x = w(48, 26), w(98, 95), w(214, 202)
    h, y, z = w(590, 542), w(518, 498), w(470, 432)
    return Shape().poly(250, w(730, 733), 500-a, y, 500-b, z, 500-x, h,
                        500-x, 0, x, 0, x, h, b, z, a, y)

@glyph('↓')
def arrowdown(p): return arrowup(p).flop(722)

@glyph('✓')
def check(p):
    w = p.w
    return Shape().poly(w(18, 7), w(282, 288), w(82, 95), w(330, 354),
                        w(188, 186), w(152, 204), w(414, 393), w(650, 667),
                        w(486, 492), w(612, 616), w(204, 202), w(0, -14))
