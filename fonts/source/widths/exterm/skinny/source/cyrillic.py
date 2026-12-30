"""Cyrillic for Russian and its neighbours. What it shares with Latin or Greek is that glyph."""
from math import hypot

from accents import ACUTE, BREVE, GRAVE, MACRON, name
from ink import flip, join, poly, shift
from latin import bowl
from pen import both, clip, line, stretch

SHARED = dict(zip("АВЕКМНОРСТХІЈЅГПФҮӘӨЁЇаеікорсухјѕһәћёїѐЀ", "ABEKMHOPCTXIJSΓΠΦYƏΘËÏaeiĸopcyxjshəħëïèÈ"))
DROP = -146                             # how far the feet of Ц and Щ go down


def draw(k, f):
    for cap in (True, False):
        stems(k, f, cap)
        bowls(k, f, cap)
        slopes(k, f, cap)
        serbian(k, f, cap)
    singles(k, f)
    tailed(k, f)
    accented(k, f)


def case(letter, cap):
    return letter if cap else letter.lower()


def measures(f, cap):
    """The height, and the weight and the middle of a level stroke at the top."""
    h = f.h if cap else f.w(56, 78)
    return (714, h, 714 - h / 2) if cap else (500, h, 500 - h / 2)


def three(f, a, z, weight):
    """The middles of three stems of one weight between the edges a and z."""
    return a + weight / 2, (a + z) / 2, z - weight / 2


def stems(k, f, cap):
    w, bar, stem, L, R = f.w, f.bar, f.stem, f.L, f.R
    top, h, roof = measures(f, cap)

    def put(letter, *parts): k[case(letter, cap)] = join(*parts)

    if not cap:
        x = w(70, 56) + f.v / 2
        k["г"] = join(stem(x, 0, 500), bar(roof, x, w(388, 398), h))
        k["п"] = join(stem(L, 0, 500), stem(R, 0, 500), bar(roof, L, R, h))
        k["т"] = join(stem(215, 0, 500), bar(roof, w(38, 26), w(392, 404), h))
        k["н"] = join(stem(L, 0, 500), stem(R, 0, 500), bar(w(255, 250), L, R, w(56, 75)))
        # The stems and the valley of M, a little thinner.
        s, a, wide = w(54, 74), w(33, 24), w(60, 82)
        k["м"] = join(stem(a + s / 2, 0, 500, s), stem(430 - a - s / 2, 0, 500, s),
                      both(poly((a, 500), (a + wide, 500), (215, w(280, 266)), (215 + 60, w(160, 134)),
                                (w(196, 186), w(160, 134)), (a + s, w(404, 372)), (a, w(404, 372)), r=0)))
        k["ө"] = join(k["o"], bar(w(251, 250), L, R, w(56, 75)))
        s = w(56, 78)
        k["и"] = join(stem(L, 0, 500), stem(R, 0, 500), line(L, w(62, 72), R, w(438, 428), s, "vv"))
    else:
        k["И"] = flip(k["N"])

    s, t = w(53, 65), w(52, 66)                 # three stems in a cell
    a, m, z = three(f, w(29, 18), w(401, 412), s)
    put("Ш", stem(a, 0, top, s), stem(m, 0, top, s), stem(z, 0, top, s), bar(t / 2, a, z, t))
    s, tail = w(50, 60), w(46, 52)
    a, m, z = three(f, w(17, 8), w(365, 360), s)
    end = w(424, 429)
    put("Щ", stem(a, 0, top, s), stem(m, 0, top, s), stem(z, 0, top, s), bar(t / 2, a, end, t),
        stem(end - tail / 2, DROP, t, tail))
    a, z, end, tail = w(38, 26) + f.v / 2, w(352, 346) - f.v / 2, w(416, 426), w(54, 72)
    put("Ц", stem(a, 0, top), stem(z, 0, top), bar(h / 2, a, end, h), stem(end - tail / 2, DROP, h, tail))
    put("Џ", stem(L, 0, top), stem(R, 0, top), bar(h / 2, L, R, h), stem(215, DROP, h / 2, w(60, 90)))
    put("Ч", stem(R, 0, top), cheek(f, cap, f.l, f.r - f.v))


def cheek(f, cap, a, b):
    """The cup of Ч, joined to its stem as the cup of u is."""
    top, foot = (714, f.w(262, 252)) if cap else (500, f.w(162, 150))
    cup = f.cup(a, b, top - foot)
    return shift(cup, 0, foot)


def bowls(k, f, cap):
    w, bar, stem, stroke, l, v = f.w, f.bar, f.stem, f.stroke, f.l, f.v
    top, h, roof = measures(f, cap)
    high = w(421, 430) if cap else w(286, 290)
    right = w(391, 401)

    def put(letter, *parts): k[case(letter, cap)] = join(*parts)

    x = w(56, 43)
    put("Ь", stem(x + v / 2, 0, top), bowl(f, x + v, right, high, 0, h=h))
    x = w(116, 108)
    put("Ъ", stem(x + v / 2, 0, top), bar(roof, w(16, 6), x + v / 2, h),
        bowl(f, x + v, w(405, 414), high, 0, h=h, flat=.42))
    s, t = w(55, 76), w(53, 68)
    a, z = w(25, 13), w(405, 417)
    put("Ы", stem(a + s / 2, 0, top, s), stem(z - s / 2, 0, top, s),
        bowl(f, a + s, w(290, 286), high, 0, s, t, flat=.4))
    if cap:
        k["Б"] = join(stem(f.L, 0, 714), bar(roof, f.L, w(372, 380)), bowl(f, l + v, right, high, 0))

    y = w(385, 385) if cap else w(255, 252)
    thin = w(54, 70)
    see = k["C" if cap else "c"]
    put("Э", flip(see), bar(y, w(154, 150), 430 - f.X - 20, thin))
    put("Є", see, bar(y, f.X + 20, w(276, 280), thin))
    s, t = w(53, 72), w(52, 66)
    a, x, z = w(22, 11), w(150, 150), w(410, 420)
    put("Ю", stem(a + s / 2, 0, top, s), bar(y, a, x + 20, t),
        f.ring(x, -6, z, top + 6, s, t, .74, .82 if cap else .75))
    if cap:
        return

    # Two bowls on a stem, as in B; and я, whose bowl is that of R.
    m, t = w(258, 252), w(54, 70)
    k["в"] = join(stem(f.L, 0, 500), bowl(f, l + v, w(370, 378), 500, m - t / 2, h=t, flat=.52),
                  bowl(f, l + v, w(389, 399), m + t / 2, 0, h=t, flat=.52))
    low = w(204, 200)
    k["я"] = join(stem(f.R, 0, 500), flip(bowl(f, l + v, w(388, 398), 500, low, h=t)),
                  poly((w(204, 216), low + 12), (w(136, 116), low + 12), (w(26, 14), 0), (w(94, 112), 0), r=0))


def slopes(k, f, cap):
    """Д and Л: a flat roof over a left leg that swings out."""
    w, bar, stem, stroke, v, T = f.w, f.bar, f.stem, f.stroke, f.v, f.T
    top, h, roof = measures(f, cap)

    def put(letter, *parts): k[case(letter, cap)] = join(*parts)

    x = w(146, 144)
    put("Л", stem(f.R, 0, top), bar(roof, x - v / 2, f.R, h),
        stroke((x, top, "d"), (x, top * .5 + 20, "d"), (.7, .74), (w(26, 16), f.BOT, "l", w(54, 74)), h=h))
    x, z = w(138, 138), w(336, 330)
    a, t = w(14, 3), w(54, 68)
    leg = stroke((x, top, "d"), (x, top * .56 + 20, "d"), (.5, .5), (w(82, 84), 0, w(259, 259), w(59, 88)))
    put("Д", stem(z, 0, top), bar(roof, x - v / 2, z, h), clip(leg, y0=0), bar(h / 2, a, 430 - a, h),
        stem(a + t / 2, DROP, h, t), stem(430 - a - t / 2, DROP, h, t))


def zhe(k, f, cap, a, z):
    """Ж between the outer corners a and z."""
    w = f.w
    top = 714 if cap else 500
    x, y = (a + z) / 2, w(371, 371) if cap else w(256, 256)
    s, u = w(54, 70), w(52, 68)

    def arm(end):
        """From the outer corner to the stem, u thick."""
        reach = z - x - w(20, 26)
        dy = end - y
        wide = u * hypot(reach, dy) / abs(dy)
        slope = dy / (reach - w(0, 4))
        crotch = wide * .86
        # The arms leave the stem just before they would cross.
        return poly((x, y), (x + crotch, y), (z, end), (z - wide, end), (x, y + slope * (crotch - wide) * -1), r=0)

    arms = join(arm(top), arm(0))
    return join(f.stem(x, 0, top, s), arms, flip(arms, x))


def serbian(k, f, cap):
    w, bar, stem, stroke, v = f.w, f.bar, f.stem, f.stroke, f.v
    top, h, roof = measures(f, cap)
    s, t = w(52, 70), w(50, 64)
    m, right = w(202, 198), w(411, 420)
    high = w(412, 420) if cap else w(284, 286)
    round_ = bowl(f, m + s / 2, right, high, 0, s, t, flat=.42)

    def put(letter, *parts): k[case(letter, cap)] = join(*parts)

    x = w(84, 82)
    put("Љ", stem(m, 0, top, s), bar(top - t / 2, x - s / 2, m, t), round_,
        stroke((x, top, "d", s), (x, top * .5 + 20, "d", s), (.66, .72), (w(6, 0), t / 2 - 4, "l", w(48, 60))))
    a = w(20, 8)
    put("Њ", stem(a + s / 2, 0, top, s), stem(m, 0, top, s), bar(high - t / 2, a, m, t), round_)
    if not cap:
        return

    x, z = w(108, 108), w(400, 408)
    y = w(426, 430)

    def arch(low):
        return join(stem(x, 0, 714), bar(roof, w(10, 2), w(300, 308)), f.shoulder(x + v / 2, z, low, y))

    k["Ћ"] = arch(0)
    k["Ђ"] = join(arch(170), stroke((z - v / 2, 190, "d"), (z - v / 2, 160, "d"), (.74, .74),
                                    (w(256, 254), f.BOT, "l"),
                                     (w(206, 204), f.BOT, "l")))


def singles(k, f):
    w, bar, stem, stroke, v, h, T = f.w, f.bar, f.stem, f.stroke, f.v, f.h, f.T
    k["Я"] = flip(k["R"])
    k["З"] = flip(k["Ɛ"])
    k["з"] = flip(k["ɛ"])
    k["Ж"] = zhe(k, f, True, w(11, 2), w(419, 428))
    k["ж"] = zhe(k, f, False, w(11, 2), w(419, 428))
    # A long diagonal that turns level at its foot, and a short one that meets it.
    s = w(60, 90)
    x, d = w(362, 352), w(253, 254)
    long = stroke((x, 714, "d", v), (x, 700, "d", v), (.52, .4), (w(272, 266), 340, d, s),
                  (w(224, 222), w(176, 186), d, s), (.44, .56),
                  (w(100, 102), f.BOT, "l"), (w(62, 54), f.BOT, "l"))
    short = stroke((w(68, 78), 714, "d", v), (w(68, 78), 700, "d", v), (.52, .4), (w(154, 158), 420, 289, s),
                   (w(230, 228), w(420 - 221, 420 - 203), 289, s))
    k["У"] = join(long, short)
    side = 430 - f.X - v / 2
    y = w(452, 456) - h / 2
    k["б"] = stroke((w(362, 366), w(716, 704), 204, w(56, 76)), (.44, .52),
                    (w(232, 236), w(634, 630), 186, w(56, 78)), (.58, .66),
                    (f.X + v / 2, 372, "d"), (f.X + v / 2, 225, "d"), (.75, .74), (215, f.BOT, "r"), (.74, .75),
                    (side, 225, "u"), (.75, .74),
                    (w(222, 222), y, "l"), (.56, .55), (w(76, 84), w(320, 300), 234, w(42, 50)))
    s, t = w(56, 78), w(52, 68)
    k["ф"] = join(f.ring(w(20, 7), -6, w(410, 423), 506, s, t, .74, .74), stem(215, -200, 714, w(56, 78)))
    k["ђ"] = join(k["ħ"], f.shoulder(f.l + v, f.r, 20), stroke((f.R, 60, "d"), (f.R, -40, "d"), T,
                                                               (w(250, 248), f.LOW, "l"), (w(200, 198), f.LOW, "l")))
    k["Һ"] = join(stem(f.L, 0, 714), f.shoulder(f.l + v, f.r, 0, w(436, 440)))
    k["ү"] = join(k["v"], stem(215, -200, w(70, 100)))


def tailed(k, f):
    """Letters of the Turkic and Tajik alphabets with a tail or a bar."""
    w, bar, stem, v, l = f.w, f.bar, f.stem, f.v, f.l
    thin, end, side = f.thin, w(418, 427), w(54, 70)

    def tail(x, h=f.h):
        """From the foot of the last stroke at x, right and down."""
        return join(bar(h / 2, x, end, h), stem(end - side / 2, DROP, h, side))

    s = w(58, 82)
    k["Ґ"] = join(k["Γ"], stem(w(402, 412) - s / 2, 660, w(822, 826), s))
    k["ґ"] = join(k["г"], stem(w(388, 398) - s / 2, 460, w(606, 610), s))
    k["Ғ"] = join(k["Γ"], bar(362, w(2, 0), w(262, 272), thin))
    k["ғ"] = join(k["г"], bar(w(252, 246), w(14, 4), w(262, 272), thin))
    a, z = w(38, 26) + v / 2, w(356, 350) - v / 2
    for ch, top, y, t in (("Ң", 714, 385, f.h), ("ң", 500, w(255, 250), w(56, 75))):
        k[ch] = join(stem(a, 0, top), stem(z, 0, top), bar(y, a, z, t), tail(z))
    k["Ҷ"] = join(stem(z, 0, 714), cheek(f, True, a - v / 2, z - v / 2), tail(z))
    k["ҷ"] = join(stem(z, 0, 500), cheek(f, False, a - v / 2, z - v / 2), tail(z))
    x = a + v / 2
    k["Қ"] = join(stem(a, 0, 714), f.fork(x, 714, 364, w(376, 386), w(366, 368), w(78, 111), w(52, 70), w(27, 37)),
                  tail(w(330, 316)))
    k["қ"] = join(stem(a, 0, 500), f.fork(x, 500, 254, w(374, 384), w(366, 368), w(88, 122), w(54, 72), w(27, 37)),
                  tail(w(322, 308)))
    k["Җ"] = join(zhe(k, f, True, w(6, 0), w(384, 382)), tail(w(350, 340)))
    k["җ"] = join(zhe(k, f, False, w(6, 0), w(384, 382)), tail(w(344, 334)))
    k["Ҳ"] = join(shift(stretch(k["X"], w(.94, .95), 1), w(-18, -20)), tail(w(344, 330)))
    k["ҳ"] = join(shift(stretch(k["x"], w(.94, .95), 1), w(-18, -20)), tail(w(326, 308)))
    k["Ұ"] = join(k["Y"], bar(196, w(72, 62), w(358, 368), thin))
    k["ұ"] = join(k["ү"], bar(-46, w(72, 62), w(358, 368), thin))


def accented(k, f):
    w = f.w
    middle = {"Γ": w(10, 10), "г": w(14, 14), "У": w(4, 4), "ĸ": 0}
    for ch, base, mark in (("Ѓ", "Γ", ACUTE), ("Ќ", "K", ACUTE), ("Ѝ", "И", GRAVE), ("Ў", "У", BREVE),
                           ("Й", "И", BREVE),
                           ("Ӣ", "И", MACRON), ("Ӯ", "У", MACRON)):
        k.compose(ch, base, (name(mark, "cap"), middle.get(base, 0)))
    for ch, base, mark in (("ѓ", "г", ACUTE), ("ќ", "ĸ", ACUTE), ("ѝ", "и", GRAVE), ("ў", "y", BREVE),
                           ("й", "и", BREVE),
                           ("ӣ", "и", MACRON), ("ӯ", "y", MACRON)):
        k.compose(ch, base, (mark, middle.get(base, 0)))
