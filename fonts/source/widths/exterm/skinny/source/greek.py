"""Modern Greek. What it shares with Latin is the Latin glyph."""
from math import hypot, radians, tan

from accents import DOTS
from ink import cut, dot, flip, join, path, poly, shift
from pen import both, clip, line

SHARED = dict(zip("ΑΒΕΖΗΙΚΜΝΟΡΤΥΧοκεΪΫ\u037e\u0387\u2126", "ABEZHIKMNOPTYXoĸɛÏ\u0178;·Ω"))


def draw(k, f):
    capitals(k, f)
    rounds(k, f)
    arms(k, f)
    tails(k, f)
    tonos(k, f)


def triangle(f, a, tip, base, weight, low, top=714):
    """An outline of even weight between two slanting sides and a level base."""
    dx = 215 - tip - a
    wide = weight * hypot(dx, top) / top
    left = a + wide + dx * low / top
    return cut(poly((a, 0), (215 - tip, top), (215 + tip, top), (430 - a, 0), r=0),
               poly((left, low), (215, (215 - a - wide) * top / dx), (430 - left, low), r=0))


def capitals(k, f):
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    v, h, T = f.v, f.h, f.T
    x = w(52, 40) + v / 2
    k["Γ"] = join(stem(x, 0, 714), bar(f.SCAP, x, w(402, 412)))
    k["Π"] = join(stem(f.L, 0, 714), stem(f.R, 0, 714), bar(f.SCAP, f.L, f.R))
    k["Θ"] = join(k["O"], bar(362, 60, 370, w(54, 70)))
    # The roof of A without its beam. The walls lean in sooner, or it would be an arch.
    lean, u, y = w(71, 72), w(158, 154), w(548, 524)
    end = 262
    half = stroke((f.L, 0, "u"), (f.L, 36, "u"), (.5, .5), (u, y, lean, w(60, 88)),
                  (end, y + (end - u) * tan(radians(lean)), lean, w(60, 88)), cap="hb")
    k["Λ"] = clip(both(half), y1=714)
    k["Δ"] = triangle(f, w(24, 10), w(29, 41), 0, w(59, 86), w(58, 80))
    k["Ξ"] = join(bar(f.SCAP, w(36, 24), w(394, 406)), bar(364, w(82, 74), w(348, 356), w(56, 74)),
                  bar(f.SBOT, w(34, 22), w(396, 408)))
    a, z = w(40, 28), w(392, 404)
    k["Σ"] = poly((a, 0), (a, w(60, 84)), (w(226, 200), 368), (w(46, 34), w(654, 630)), (w(46, 34), 714),
                  (w(384, 396), 714),
                  (w(384, 396), 714 - h), (w(120, 142), 714 - h), (w(300, 304), w(380, 386)),
                  (w(300, 304), w(356, 350)),
                  (w(114, 134), h), (z, h), (z, 0), r=0)
    s, t = w(58, 84), w(54, 70)
    k["Φ"] = join(f.ring(w(26, 12), 92, w(404, 418), 622, s, t, .76, .72), stem(215, 0, 714, w(58, 82)))
    a = w(34, 22) + s / 2
    k["Ψ"] = join(stroke((a, 714, "d", s), (a, 440, "d", s), (.74, .74), (215, w(252, 250), "r", t), (.74, .74),
                         (430 - a, 440, "u", s),
                         (430 - a, 714, "u", s)), stem(215, 0, 714, w(58, 82)))
    x = w(148, 146)
    half = stroke((x, 20, "u"), (x, w(66, 92), "u"), (.45, .42), (f.X + v / 2 + w(2, 0), 420, "u"), (.8, .77),
                  (215, f.CAP, "r"))
    foot = bar(f.SBOT, w(28, 16), x + v / 2)
    k["Ω"] = join(half, flip(half), foot, flip(foot))


def rounds(k, f):
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    v, h, l, r, T = f.v, f.h, f.l, f.r, f.T
    side = 430 - f.X - v / 2
    thin = w(42, 50)

    x = w(318, 306)
    spine = stroke((w(358, 354), 500, 259, w(58, 86)), (x, 216, 263, w(58, 86)), (.6, .6),
                   (w(402, 408), f.SBOT - 2, "r", w(54, 74)), cap="hb")
    k["α"] = join(flip(f.belly(430 - w(302, 290), 430 - w(32, 22))), spine)
    mid = w(400, 396)
    t = w(54, 72)
    k["β"] = join(stroke((f.L, -200, "u"), (f.L, 545, "u"), T, (w(203, 203), f.CAP, "r"), T,
                         (w(330, 320), w(562, 562), "d", w(60, 88)),
                         (.7, .7), (w(206, 202), mid, "l", t), (w(150, 150), mid, "l", t)),
                  stroke((w(150, 150), mid, "r", t), (w(212, 208), mid, "r", t), (.72, .7), (side, 206, "d"),
                         (.75, .74), (w(226, 222), f.BOT, "l"),
                         (.56, .55), (l + v - 22, 124, 126, thin)))
    top = w(452, 456) - h / 2
    k["δ"] = stroke((w(350, 352), w(604, 588), "u", w(60, 84)), (.6, .74), (w(226, 228), f.CAP, "l"), (.72, .64),
                    (w(116, 120), w(596, 590), "d", w(60, 88)), (.38, .44), (side, 238, "d"), (.75, .74),
                    (215, f.BOT, "l"), (.74, .75),
                    (f.X + v / 2, 218, "u"), (.75, .74), (w(206, 206), top, "r"), (.55, .5),
                    (w(322, 312), w(342, 326), -56, thin))
    x = w(50, 34)
    k["θ"] = join(f.ring(x, -6, 430 - x, 720, k=.68, ky=.8), bar(362, x + v / 2, 430 - x - v / 2, w(54, 70)))
    k["ρ"] = stroke((f.L, -200, "u"), (f.L, 250, "u"), (.75, .74), (w(218, 218), f.TOP, "r"), (.74, .75),
                    (side, 250, "d"), (.75, .74),
                    (w(222, 220), f.BOT, "l"), (.56, .55), (l + v - 22, 124, 126, thin))
    x = w(332, 322)
    m = (f.X + v / 2 + x) / 2
    k["σ"] = join(f.ring(f.X, -6, x + v / 2, 500, ky=.76), bar(f.STOP, m, w(410, 418)))
    s, t = w(54, 74), w(52, 66)
    a = w(24, 12) + s / 2
    k["φ"] = stroke((w(134, 134), w(470, 460), 205, t), (.6, .62), (a, 236, "d", s), (.74, .74),
                    (215, t / 2 - 6, "r", t), (.74, .74),
                    (430 - a, 262, "u", s), (.75, .72), (w(300, 298), 506 - t / 2, "l", t), (.74, .72),
                    (215, 340, "d", s), (215, -200, "d", s))
    a = w(24, 12) + s / 2
    foot = (a + 215) / 2
    half = stroke((w(122, 122), w(482, 474), 212, t), (.55, .62), (a, 212, "d", s), (.75, .74),
                  (foot, t / 2 - 6, "r", t), (.74, .74),
                  (215, 168, "u", s), (215, 330, "u", s))
    k["ω"] = join(half, flip(half))


def arms(k, f):
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    v, h, l, r, T = f.v, f.h, f.l, f.r, f.T
    dg = w(58, 86)

    k["γ"] = join(stroke((w(20, 10), f.TOP, "r"), (w(44, 38), f.TOP, "r"), (.66, .42), (215, -50, "d"),
                         (215, -200, "d")),
                  line(w(374, 370), 500, 216, -60, dg, "hh"))
    k["η"] = join(stem(f.L, 0, 500), f.shoulder(l + v, r, -200))

    def foot(x, top, end):
        return stroke((x, top, "d"), (x, 165, "d"), T, (x + w(82, 82), f.BOT, "r"), (.74, .6),
                      (end, w(128, 138), "u", w(56, 78)))

    k["ι"] = foot(w(166, 158), 500, w(322, 324))
    k["τ"] = join(bar(f.STOP, w(32, 22), w(398, 408)), foot(w(200, 192), 480, w(352, 354)))
    a, b, s = w(108, 104), w(296, 292), w(58, 84)
    k["π"] = join(bar(f.STOP, w(18, 8), w(412, 422)), stem(a, 0, 480, s),
                  stroke((b, 480, "d", s), (b, 140, "d", s), (.72, .7), (w(396, 402), f.SBOT - 2, "r", w(54, 74))))
    d, s = 287, w(59, 87)
    foot_x = w(166, 160) + 530 / tan(radians(360 - d))
    long = stroke((w(26, 16), f.CAP, "r"), (w(48, 40), f.CAP, "r"), (.62, .5), (w(166, 160), 530, d, s),
                  (foot_x, 0, d, s), cap="bh")
    k["λ"] = join(long, line(w(210, 206), 396, w(66, 66), 0, dg, "hh"))
    half = clip(k["v"], x1=215)
    s = w(58, 86)
    right = stroke((w(362, 354), 500, "d", s), (w(362, 354), 452, "d", s), (.42, .4), (w(213, 210), 24, 249, s),
                   (w(200, 188), -14, 249, s))
    k["ν"] = join(half, clip(right, y0=0, x0=w(196, 190)))
    k["υ"] = stroke((f.L, 500, "d"), (f.L, 200, "d"), T, (215, f.BOT, "r"), (T[1], T[0]), (f.R, 208, "u"),
                    (f.R, 500, "u"))
    d, s = 290, w(56, 82)
    k["χ"] = join(stroke((w(20, 10), f.TOP, "r"), (w(38, 28), f.TOP, "r"), (.66, .5), (150, 328, d, s),
                         (280, 328 - 130 * tan(radians(70)), d, s),
                         (.5, .66), (w(392, 402), f.LOW, "r"), (w(410, 420), f.LOW, "r")),
                  line(w(374, 372), 500, w(56, 58), -200, w(56, 80), "hh"))
    s, t = w(56, 76), w(52, 68)
    a = w(32, 20) + s / 2
    k["ψ"] = join(stroke((a, 500, "d", s), (a, 200, "d", s), (.74, .74), (215, t / 2 - 6, "r", t), (.74, .74),
                         (430 - a, 200, "u", s),
                         (430 - a, 500, "u", s)), stem(215, -200, 500, w(56, 78)))


def tails(k, f):
    """ζ, ξ and ς end in the same tail."""
    w, bar, stroke = f.w, f.bar, f.stroke
    v, h, T = f.v, f.h, f.T
    y = w(44, 56)                       # the level stretch before the tail
    end = ((w(262, 262), y - 1, "r"), (.66, .68), (w(346, 344), w(-52, -50), "d", w(58, 84)), (.64, .5),
           (w(256, 252), w(-182, -178), 212, w(52, 70)))
    left = f.X + v / 2 + 2
    k["ζ"] = join(bar(f.SCAP, w(74, 64), w(370, 380)),
                  stroke((w(338, 326), f.SCAP, 233, w(56, 80)), (.42, .5), (left, 250, "d"), (.75, .74),
                         (w(218, 218), y, "r"), *end))
    s, t = w(59, 86), w(53, 70)
    mid = w(392, 390)
    k["ξ"] = join(bar(f.SCAP, w(66, 54), w(360, 370)),
                  stroke((w(316, 300), f.SCAP, 190, t), (.6, .64), (w(96, 100), 524, "d", s), (.66, .7),
                         (w(226, 226), mid, "r", t),
                         (w(318, 326), mid, "r", t)),
                  stroke((w(318, 326), mid, "l", t), (w(226, 226), mid, "l", t), (.72, .66), (left, 212, "d"),
                         (.7, .74), (w(218, 218), y, "r"),
                         *end))
    k["ς"] = stroke((w(356, 358), w(372, 366), "u", w(58, 82)), (.62, .74), (w(224, 226), f.TOP, "l"), (.74, .75),
                    (left - 2, 262, "d"), (.75, .74),
                    (w(218, 218), y, "r"), *end)


def tonos(k, f):
    w = f.w

    def accent(x, low, high):
        """Steeper than an acute, and heavier at the top."""
        a, b, lean = w(27, 37), w(37, 50), w(52, 48)
        return path((x - lean / 2 - a, low), (x + lean / 2 - b, high), (x + lean / 2 + b, high),
                    (x - lean / 2 + a, low))

    k["΄"] = accent(215, 580, 764)
    k["tonos.cap"] = accent(w(58, 54), 772, 942)
    r = w(42, 49)

    def twin(d):
        return join(dot(215 - d, 640, r), dot(215 + d, 640, r), accent(215, 618, 806))

    k["΅"] = twin(w(146, 148))
    k["dialytikatonos.iota"] = shift(twin(w(132, 134)), -24)
    # Over a capital the tonos stands at its left shoulder.
    for ch, base in zip("ΆΈΉΊΌΎΏ", "AEHIOYΩ"):
        k.compose(ch, base, "tonos.cap")
    middle = {"α": w(-14, -14), "ι": w(-44, -48), "ɛ": w(10, 10)}
    for ch, base in zip("άέήίόύώ", "αɛηιoυω"):
        k.compose(ch, base, ("΄", middle.get(base, 0)))
    k.compose("ΐ", "ι", ("dialytikatonos.iota", w(-6, -8)))
    k.compose("ΰ", "υ", "΅")
    k.compose("ϊ", "ι", (DOTS, w(-36, -38)))
    k.compose("ϋ", "υ", DOTS)
