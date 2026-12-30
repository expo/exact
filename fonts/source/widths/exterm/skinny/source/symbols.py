"""Punctuation, mathematics, currency and marks of trade."""
from accents import ACUTE, CEDILLA, DOTS, MACRON
from ink import box, cut, dot, flip, join, path, poly, reflect, ring, shift, turn
from latin import bowl
from pen import line, portion, stretch, zigzag

SHARED = dict(zip("\u00ad\u2010\u2011\u2015‚∆", "---—,Δ"))
AXIS = 322                              # the height of the hyphen, plus and arrows


def draw(k, f):
    punctuation(k, f)
    logic(k, f)
    calculus(k, f)
    crossed(k, f)
    currency(k, f)
    trade(k, f)


def punctuation(k, f):
    w, bar, stem = f.w, f.bar, f.stem
    y = AXIS
    r, s = w(122, 132), w(56, 76)
    arm = line(215 + 70, y + 76, 215 + w(176, 184), y + w(196, 202), s)
    k["¤"] = join(ring(215, y, r, r + 20, w(54, 72), w(52, 66), .66, .67), arm, flip(arm), reflect(arm, y),
                  turn(arm, y))
    d = w(58, 86)
    k["¦"] = join(stem(215, -86, 276, d), stem(215, 438, 800, d))
    k.compose("¨", DOTS)
    k.compose("¯", MACRON)
    k.compose("´", ACUTE)
    k.compose("¸", (CEDILLA, 0, -20))
    k.compose("„", ("”", 0, -611))
    k["†"] = join(stem(215, -86, 736), bar(494, w(58, 46), w(372, 384)))
    k["‡"] = join(stem(215, -86, 736), bar(506, w(58, 46), w(372, 384)), bar(150, w(58, 46), w(372, 384)))
    s, t = w(40, 50), w(40, 48)
    a, tall = w(130, 134), 282

    def eye(x, y): return f.ring(x, y, x + a, y + tall, s, t, .62, .66)

    k["‰"] = join(eye(w(6, 2), 438), eye(w(148, 146), -6), eye(w(294, 294), -6),
                  line(w(300, 300), 714, w(40, 42), 0, w(42, 50), "hh"))
    half = portion(k["«"], lambda x, y, X, Y: X < 215)
    k["‹"] = shift(half, w(108, 110))
    k["›"] = flip(k["‹"])

    def prime(x):
        a, b = w(28, 40), w(39, 54)
        return path((x - 22 - a, 462), (x + 22 - b, 756), (x + 22 + b, 756), (x - 22 + a, 462))

    k["′"] = prime(215)
    k["″"] = join(prime(w(136, 128)), prime(w(294, 302)))


def logic(k, f):
    w, bar, stem, stroke, v, h, T = f.w, f.bar, f.stem, f.stroke, f.v, f.h, f.T
    y = AXIS
    a, z = w(38, 28), w(392, 402)
    s = w(59, 86)
    t = w(56, 74)
    d = w(168, 172)
    k["≡"] = join(bar(y + d, a, z, t), bar(y, a, z, t), bar(y - d, a, z, t))
    r = w(54, 67)
    k["∴"] = join(dot(215, y + 150, r), dot(w(94, 88), y - 128, r), dot(w(336, 342), y - 128, r))
    k["∧"] = zigzag((w(66, 68), y - 250), (215, y + 212), (w(364, 362), y - 250), weight=s, cap="hh")
    k["∨"] = reflect(k["∧"], y)
    k["∪"] = stroke((f.L, y + 240, "d"), (f.L, y - 40, "d"), T, (215, y - 246 + h / 2, "r"), (T[1], T[0]),
                    (f.R, y - 40, "u"), (f.R, y + 240, "u"))
    k["∩"] = reflect(k["∪"], y)
    d = 218 - h / 2
    k["⊂"] = stroke((z, y + d, "l"), (w(240, 242), y + d, "l"), (.76, .74), (f.X + v / 2, y, "d"), (.74, .76),
                    (w(240, 242), y - d, "r"), (z, y - d, "r"))
    k["⊃"] = flip(k["⊂"])
    k["∈"] = join(k["⊂"], bar(y, f.X + 20, w(374, 384)))
    k["∉"] = join(k["∈"], line(w(304, 304), 620, w(144, 144), 24, w(50, 64), "hh"))
    k["∅"] = join(f.ring(w(28, 16), y - 236, w(402, 414), y + 236, ky=.7, k=.72),
                  line(w(376, 378), y + 306, w(54, 52), y - 306, w(50, 64), "hh"))
    k["∀"] = reflect(k["A"], 357)
    k["∃"] = flip(k["E"])


def calculus(k, f):
    w, bar, stem, stroke, v, h, T = f.w, f.bar, f.stem, f.stroke, f.v, f.h, f.T
    side = 430 - f.X - v / 2
    top = w(446, 450) - h / 2
    k["∂"] = stroke((w(84, 80), w(650, 638), 26), (.5, .62), (w(202, 200), f.CAP, "r"), T, (side, 440, "d"),
                    (side, 240, "d"), (.75, .74),
                    (w(210, 210), f.BOT, "l"), (.74, .75), (f.X + v / 2, 218, "u"), (.75, .74),
                    (w(206, 206), top, "r"), (.56, .55),
                    (w(354, 346), w(312, 294), -54, w(42, 50)))
    a = w(104, 100)
    k["∏"] = join(bar(f.SCAP, w(18, 8), w(412, 422)), stem(a, -86, 714), stem(430 - a, -86, 714))
    k["∑"] = stretch(k["Σ"], 1.02, 1.12, y=714)
    s, t = w(60, 88), w(56, 76)
    k["√"] = poly(*w(
        ((8, 380), (8, 322), (82, 322), (170, -76), (224, -76), (420, 786), (358, 786), (200, 66), (130, 380)),
        ((0, 404), (0, 322), (66, 322), (150, -78), (236, -78), (430, 786), (340, 786), (194, 108), (136, 404))), r=0)
    # Two loops; the strokes thin a little where they cross.
    y, d = AXIS, w(134, 140)
    s, t, u = w(52, 74), w(50, 66), w(48, 64)
    x = w(12, 4)
    m = w(316, 318)
    right = stroke((215, y, -56, u), (.42, .5), (m, y - d + t / 2, "r", t), (.68, .7), (430 - x - s / 2, y, "u", s),
                   (.7, .68), (m, y + d - t / 2, "l", t),
                   (.5, .42), (215, y, 236, u))
    k["∞"] = join(right, turn(right, y))
    a, s = 84, w(60, 90)
    k["∫"] = stroke((w(34, 26), w(-118, -108), "r"), (w(64, 58), w(-118, -108), "r"), (.7, .64),
                    (w(196, 196), 90, a, s), (w(234, 234), 540, a, s), (.64, .7),
                    (w(366, 372), w(762, 752), "r"), (w(396, 404), w(762, 752), "r"))


def crossed(k, f):
    """Letters with a bar or two through them."""
    w, bar, stem, v, h = f.w, f.bar, f.stem, f.v, f.h
    b = w(46, 54)                       # the weight of two bars
    a, z = w(4, 0), w(426, 430)

    def rails(y, d): return join(bar(y + d, a, z, b), bar(y - d, a, z, b))

    s, x = w(56, 78), w(48, 38)
    top = 714
    diagonal = poly((x, top), (x + w(62, 86), top), (430 - x, 0), (430 - x - w(62, 86), 0), r=0)
    k["₦"] = join(stem(x + s / 2, 0, top, s), stem(430 - x - s / 2, 0, top, s), diagonal, rails(357, w(76, 82)))
    # One bar, above the low middle of W, keeps the sign open at every size.
    k["₩"] = join(k["W"], bar(w(440, 440), a, z, f.thin))
    k["₴"] = join(flip(k["S"]), rails(357, w(72, 80)))
    # A P with a deeper and narrower bowl, so that both bars show inside it and on either side.
    s, x = w(58, 82), w(58, 46)
    k["₱"] = join(stem(x + s / 2, 0, 714, s), bowl(f, x + s, w(356, 368), 714, w(238, 230), s, w(54, 70)),
                  rails(w(476, 472), w(62, 60)))
    k["₽"] = join(shift(stretch(k["P"], .93, 1), w(22, 20)), bar(w(355, 352), a, 120),
                  bar(w(192, 182), a, w(280, 288), f.thin))


def currency(k, f):
    w, bar, stem, stroke, v, h, T = f.w, f.bar, f.stem, f.stroke, f.v, f.h, f.T
    s = w(48, 60)
    one = line(w(236, 234), 786, w(136, 134), -72, w(42, 50), "hh")
    # The strokes of ₡ show above and below only, as in ₿, so that the letter stays open.
    one = cut(one, box(0, h / 2, 430, 714 - h / 2, r=0))
    k["₡"] = join(k["C"], one, shift(one, w(94, 98)))
    k["₵"] = join(k["C"], stem(223, -78, 792, s))
    k["₲"] = join(k["G"], stem(218, 690, 794, s), stem(218, -80, 24, s))
    k["₫"] = join(stretch(k["d"], 1, .9), bar(w(560, 556), w(196, 192), w(426, 430), w(50, 62)),
                  bar(-114, w(52, 40), w(378, 390), w(54, 72)))
    lean = [stem(x, *y, s) for x in w((140, 246), (136, 256)) for y in ((690, 800), (-86, 24))]
    k["₿"] = join(k["B"], *lean)
    k["₸"] = join(bar(f.SCAP, w(29, 20), w(401, 410)), bar(w(524, 514), w(29, 20), w(401, 410)),
                  stem(215, 0, w(524, 514)))
    s, t = w(50, 64), w(52, 64)
    a, b = w(28, 14) + s / 2, w(264, 267)
    half = join(stem(a, 0, 640, s), stroke((a, 640 - t / 2, "r", t), (w(152, 150), 640 - t / 2, "r", t), (.74, .74),
                                           (b, 470, "d", s), (b, 190, "d", s)))
    k["₪"] = join(half, turn(half, 320))
    a, z = w(38, 28), w(392, 402)
    top, low, t = 714 - w(27, 36), w(330, 328), w(54, 72)
    k["₹"] = join(bar(top, a, z, t), bar(w(522, 516), a, z, t),
                  stroke((a, top, "r", t), (w(160, 158), top, "r", t), (.74, .72),
                         (w(302, 298), (top + low) / 2, "d"), (.72, .74),
                         (w(160, 158), low, "l", t), (a, low, "l", t)),
                  poly((w(118, 106), low), (w(196, 212), low), (w(352, 360), 0), (w(276, 256), 0), r=0))
    x = w(128, 128)
    rail = line(w(12, 2), w(338, 338), w(292, 296), w(530, 524), w(50, 62), "vv")
    k["₺"] = join(stem(x, 0, 714), rail, shift(rail, 0, w(-140, -148)),
                  stroke((x, f.SBOT, "r"), (w(188, 186), f.SBOT, "r"), (.75, .74), (w(364, 356), 270, "u"),
                         (w(364, 356), w(344, 340), "u")))
    top = w(664, 660) - h / 2
    s = w(48, 60)
    k["₾"] = join(stem(w(164, 160), 620, 786, s), stem(w(266, 270), 620, 786, s),
                  stroke((f.R, 262, "u"), (f.R, 400, "u"), (.78, .74), (215, top, "l"), (.74, .78), (f.L, 400, "d"),
                         (f.L, 236, "d"), T,
                         (w(224, 222), f.SBOT, "r"), (w(384, 392), f.SBOT, "r")))


def trade(k, f):
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    s = w(48, 60)
    a, b = w(14, 6), w(240, 236)
    x, z = w(276, 270), w(420, 426)
    d = w(50, 64)
    k["№"] = join(stem(a + s / 2, 0, 714, s), stem(b - s / 2, 0, 714, s),
                  poly((a, 714), (a + d, 714), (b, 0), (b - d, 0), r=0),
                  f.ring(x, 290, z, 590, w(44, 54), w(42, 50), .68, .7), bar(w(184, 184), x + 3, z - 3, w(46, 56)))
    border = portion(k["©"], lambda x0, y0, x1, y1: x1 - x0 > 270)
    s, t = w(47, 58), w(43, 53)
    x = w(130, 124) + s / 2
    k["℗"] = join(border, stem(x, 199, 515, s), stroke((x, 515 - t / 2, "r", t), (w(222, 222), 515 - t / 2, "r", t),
                                                       (.72, .7),
                                                       (w(316, 320) - s / 2, w(420, 420), "d", s), (.7, .72),
                                                       (w(222, 222), w(326, 324) + t / 2, "l", t),
                                                       (x, w(326, 324) + t / 2, "l", t)))
    top, low, s, t = 714, 356, w(40, 50), w(42, 50)

    def em(a, z):
        m = (a + z) / 2
        half = join(stem(a + s / 2, low, top, s), poly((a, top), (a + s * 1.04, top), (m, w(560, 566)),
                                                       (m, w(462, 462)), (a + s, w(618, 606)), (a, w(618, 606)), r=0))
        return join(half, flip(half, m))

    right = em(*w((224, 424), (218, 428)))
    a, z = w((6, 184), (0, 180))
    m = (a + z) / 2
    k["™"] = join(bar(top - t / 2, a, z, t), stem(m, low, top, s), right)
    y = (top + low) / 2
    x = w(10, 4)
    k["℠"] = join(stroke((z - 6, top - t / 2, "l", t), (m, top - t / 2, "l", t), (.74, .68),
                         (x + s / 2, (top + y) / 2 + 2, "d", s), (.68, .72), (m, y, "r", t),
                         (.72, .68), (z - s / 2, (low + y) / 2 - 2, "d", s), (.68, .74), (m, low + t / 2, "l", t),
                         (x + 2, low + t / 2, "l", t)), right)
