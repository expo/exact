"""Cyrillic for Russian and its neighbours. What it shares with Latin or Greek is that glyph."""
import math

from pen import both, clip, line, mirror, move, poly, scale
from marks import ACUTE, BREVE, DOTS, GRAVE, HIGH, LOW, MACRON

SHARED = dict(zip("АВЕКМНОРСТХІЈЅГПФҮӘӨаеікорсухјѕһәћ", "ABEKMHOPCTXIJSΓΠΦYƏΘaeiĸopcyxjshəħ"))


def draw(k):
    for cap in (True, False):
        stems(k, cap)
        bowls(k, cap)
        slopes(k, cap)
        serbian(k, cap)
    singles(k)
    tailed(k)
    accented(k)


def case(letter, cap):
    return letter if cap else letter.lower()


def measures(k, cap):
    """Height, and the weights of stem and bar."""
    return (k.CH, k.V, k.H) if cap else (k.XH, k.V, k.pick(.94, 1.3))


def stems(k, cap):
    pick, bar, stem, stroke, L, R = k.pick, k.bar, k.stem, k.stroke, k.L, k.R
    top, v, h = measures(k, cap)

    def glyph(letter): return k.glyph(case(letter, cap))

    if not cap:
        @glyph("Г")
        def _():
            x = pick(2.05, 2.05)
            return stem(x, 0, top) + bar(top - h / 2, x, pick(7.85, 7.95), h)

        @glyph("П")
        def _(): return stem(L, 0, top) + stem(R, 0, top) + bar(top - h / 2, L, R, h)

        @glyph("Т")
        def _(): return stem(4.5, 0, top) + bar(top - h / 2, pick(1.15, .85), pick(7.85, 8.15), h)

        @glyph("Н")
        def _(): return stem(L, 0, top) + stem(R, 0, top) + bar(pick(3.57, 3.5), L, R, pick(.92, 1.2))

        @glyph("М")
        def _():
            w = pick(.97, 1.42)
            x = pick(.95, .56) + w / 2
            half = clip(k.slant(*pick((.62, 6.86, 4.1, 1.32), (.18, 6.86, 3.78, 1.02)), pick(.91, 1.26)), x0=x)
            return stem(x, 0, top, w) + stem(9 - x, 0, top, w) + both(half)

    @glyph("И")
    def _():
        if cap:
            return mirror(k.g("N"))
        w = pick(.95, 1.34)
        return stem(L, 0, top) + stem(R, 0, top) + line(L, pick(1.05, 1.2), R, top - pick(1.05, 1.2), w, "vv")

    w, b = pick((.98, .92), (1.38, 1.22))       # three stems in a cell

    @glyph("Ш")
    def _():
        a = pick(.85, .42) + w / 2
        return stem(a, 0, top, w) + stem(4.5, 0, top, pick(w, 1.08)) + stem(9 - a, 0, top, w) + bar(b / 2, a, 9 - a, b)

    def tail(x, b, w):
        """The tail right of a last stem, down from the foot."""
        return stem(x - w / 2, -2.05, b, w)

    @glyph("Щ")
    def _():
        a, d, w = pick((.55, 7.62, .95), (.2, 7.82, 1.29))
        a, z = a + w / 2, d - w / 2
        end = pick(8.72, 8.9)
        return (stem(a, 0, top, w) + stem((a + z) / 2, 0, top, pick(w, 1.06)) + stem(z, 0, top, w)
                + bar(b / 2, a, end, b) + tail(end, b, pick(.95, 1.18)))

    @glyph("Ц")
    def _():
        a, z, end = pick((1.4, 6.95, 8.6), (1.3, 6.85, 8.8))
        return stem(a, 0, top) + stem(z, 0, top) + bar(h / 2, a, end, h) + tail(end, h, pick(1., 1.32))

    @glyph("Џ")
    def _(): return stem(L, 0, top) + stem(R, 0, top) + bar(h / 2, L, R, h) + stem(4.5, -2.05, h / 2, pick(1.03, 1.56))

    @glyph("Ч")
    def _(): return stem(R, 0, top) + cheek(k, cap, L, R)


def cheek(k, cap, a, b):
    """The cup of Ч, joined to its stem as the cup of u is."""
    pick = k.pick
    top = k.CH if cap else k.XH
    y = pick(4.05, 3.95) if cap else pick(2.62, 2.55)
    turn = y + (2.55 if cap else 2.2)
    return k.stroke((a, top, "d"), (a, turn, "d"), (pick(.74, .66), k.T), ((a + b) / 2 - .1, y, "r"),
                    k.JT[::-1], (b - k.JX, y + pick(1.05, 1.3), pick(38, 42), k.THIN))


def bowls(k, cap):
    pick, bar, stem, stroke, L, R = k.pick, k.bar, k.stem, k.stroke, k.L, k.R
    top, v, h = measures(k, cap)
    side = pick((.75, .74), (.68, .67))

    def glyph(letter): return k.glyph(case(letter, cap))

    def bowl(a, reach, high, h=h, v=v, flat=None):
        """A low bowl on the stem at a. high is the middle of its upper side."""
        m = flat if flat is not None else a + (reach - a) * .54
        return stroke((a, high, "r", h), (m, high, "r", h), side, (reach, (high + h / 2) / 2, "d", v), side[::-1],
                      (m, h / 2, "l", h), (a, h / 2, "l", h))

    high = pick(5.5, 5.48) if cap else pick(3.6, 3.5)

    @glyph("Ь")
    def _(): return stem(L + .1, 0, top) + bowl(L + .1, R + .02, high)

    @glyph("Ъ")
    def _():
        x = pick(2.75, 2.85)
        return stem(x, 0, top) + bar(top - h / 2, pick(.45, .25), x, h) + bowl(x, R + pick(.32, .28), high)

    @glyph("Ы")
    def _():
        a, r, z, w = pick((1.22, 5.35, 7.78, .98), (1.08, 5.22, 7.92, 1.4))
        return stem(a, 0, top, w) + stem(z, 0, top, w) + bowl(a, r, high, pick(.92, 1.22), w)

    if cap:
        @glyph("Б")
        def _(): return stem(L, 0, top) + bar(top - h / 2, L, pick(7.5, 7.6), h) + bowl(L, R + .02, high)

    y = 5.45 if cap else pick(3.55, 3.5)
    thin = pick(.92, 1.2)

    @glyph("Э")
    def _(): return mirror(k.g(case("C", cap))) + bar(y, pick(3.1, 3.1), R - .02, thin)

    @glyph("Є")
    def _(): return k.g(case("C", cap)) + bar(y, L + .02, pick(5.9, 5.9), thin)

    @glyph("Ю")
    def _():
        w, b = pick((.98, .92), (1.38, 1.2))
        a = pick(.62, .3) + w / 2
        # Thin the left wall of the bowl, keeping its outside stroke
        # as dark as the stem on the far side of the connecting bar.
        inner = pick(w, 1.09)
        left, right = pick(3.42, 3.48) + inner / 2, pick(8.45, 8.72) - w / 2
        t = pick(.74, .66), pick(.8, .74) if cap else pick(.74, .66)
        mid = (left + right) / 2
        ring = stroke((mid, top + k.O - b / 2, "r", b), t, (right, top / 2, "d", w), t[::-1],
                      (mid, b / 2 - k.O, "l", b), t, (left, top / 2, "u", inner), t[::-1], close=True)
        return stem(a, 0, top, w) + bar(y, a, left, b) + ring

    if not cap:
        @glyph("В")
        def _():
            m, r, b = pick(3.6, 3.55), pick(.66, .63), pick(.9, 1.2)
            x = pick(6.95, 6.85)
            return (stem(L, 0, top)
                    + stroke((L, top - h / 2, "r", h), (4.6, top - h / 2, "r", h), r,
                             (x, (top + m) / 2 + .02, "d", pick(1., 1.5)), r, (4.6, m, "l", b), (L, m, "l", b))
                    + stroke((4.5, m, "r", b), (4.85, m, "r", b), r, (R, (m + h / 2) / 2 - .02, "d", v), r,
                             (4.75, h / 2, "l", h), (L, h / 2, "l", h)))

        @glyph("Я")
        def _():
            m, x = pick(2.98, 2.92), L + pick(.12, .1)
            b = pick(.9, 1.2)
            return (stem(R, 0, top)
                    + stroke((R, top - h / 2, "l", h), (4.35, top - h / 2, "l", h), side,
                             (x, (top - h / 2 + m) / 2, "d", v), side[::-1], (4.35, m, "r", b), (R, m, "r", b))
                    + line(pick(4.62, 4.55), m, pick(1.72, 1.72), 0, k.DG, "hh"))

        @glyph("Ө")
        def _(): return k.g("o") + bar(3.5, L, R, thin)


def slopes(k, cap):
    """Д and Л: a flat roof over a left leg that swings out."""
    pick, bar, stem, stroke, L, R = k.pick, k.bar, k.stem, k.stroke, k.L, k.R
    top, v, h = measures(k, cap)

    def glyph(letter): return k.glyph(case(letter, cap))

    @glyph("Л")
    def _():
        x = pick(2.85, 2.8)
        roof = top - h / 2
        return (stem(R, 0, top) + bar(roof, x - v / 2, R, h)
                + stroke((x, top, "d"), (x, top * .5 + .4, "d"), (.62, .72),
                         (pick(.72, .5), k.BOT + .02, "l", pick(.95, 1.3))))

    @glyph("Д")
    def _():
        x, z = pick((2.95, 6.95), (2.95, 6.85))
        a, w = pick((.42, 1.), (.12, 1.4))
        leg = stroke((x, top, "d"), (x, top * .58 + .35, "d"), (.5, .5), (pick(1.72, 1.82), 0, 246, pick(1., 1.5)))
        return (stem(z, 0, top) + bar(top - h / 2, x - v / 2, z, h) + clip(leg, y0=0.)
                + bar(h / 2, a, 9 - a, h) + stem(a + w / 2, -2.05, h, w) + stem(9 - a - w / 2, -2.05, h, w))


def wings(k, x, top, crotch, y, reach, w):
    """The arms of k on a stem at x; see fork() in glyphs.py."""
    def arm(end):
        dx, dy = reach - crotch, end - y
        cut = w * math.hypot(dx, dy) / abs(dy)
        return (reach - cut, end), (x, y + (x - crotch + cut) * dy / dx)
    nick = 1 - k.pick(.14, .18) / (top - y)
    (a, b), (c, d) = arm(top), arm(0.)
    return poly((crotch, y), (reach, y + (top - y) * nick), (reach, top), a, b, d, c, (reach, 0.), (reach, y * (1 - nick)))


def zhe(k, cap, a, z):
    """Ж between the outer corners a and z."""
    pick = k.pick
    top = k.CH if cap else k.XH
    x = (a + z) / 2
    y = pick(5.2, 5.2) if cap else pick(3.55, 3.55)
    w = pick(.88, 1.07)
    # The thinner centre needs a shallower join: let the inside corners
    # bite into the stem just enough to keep the waist from filling in.
    crotch = w * math.hypot(z - x - 1, top - y) / (top - y) + pick(-.12, .08)
    arms = wings(k, x + pick(0., .44), top, x + crotch, y, z, w)
    return k.stem(x, 0, top, pick(1., 1.13)) + arms + mirror(arms, x)


def serbian(k, cap):
    pick, bar, stem, stroke, L, R = k.pick, k.bar, k.stem, k.stroke, k.L, k.R
    top, v, h = measures(k, cap)
    w, b = pick((.95, .9), (1.32, 1.18))
    m, r = pick((4.42, 8.12), (4.32, 8.2))
    high = pick(5.45, 5.42) if cap else pick(3.6, 3.5)

    def glyph(letter): return k.glyph(case(letter, cap))

    def low_bowl():
        turn = pick((.7, .7), (.62, .62))
        return stroke((m, high, "r", b), (6.1, high, "r", b), turn, (r, (high + b / 2) / 2, "d", w), turn[::-1],
                      (6.1, b / 2, "l", b), (m, b / 2, "l", b))

    @glyph("Љ")
    def _():
        x = pick(1.82, 1.8)
        return (stem(m, 0, top, w) + bar(top - b / 2, x - w / 2, m, b) + low_bowl()
                + stroke((x, top, "d", w), (x, top * .5 + .4, "d", w), (.6, .7),
                         (pick(.22, .12), b / 2 - .05, "l", pick(.88, 1.16))))

    @glyph("Њ")
    def _():
        a = pick(.62, .32) + w / 2
        return stem(a, 0, top, w) + stem(m, 0, top, w) + bar(high, a, m, b) + low_bowl()

    if not cap:
        return
    x, y = pick((2.35, 5.9), (2.4, 5.85))
    z = pick(7.72, 7.6)

    def arch(low):
        return (stem(x, 0, top) + bar(top - h / 2, pick(.35, .12), pick(6.7, 6.85))
                + stroke((x + k.JX, y - pick(1.3, 1.6), pick(52, 54), k.THIN), k.JT, ((x + z) / 2 + .15, y, "r"),
                         (k.T, .74), (z, y - pick(2.4, 2.6), "d"), (z, low, "d")))

    @glyph("Ћ")
    def _(): return arch(0.)

    @glyph("Ђ")
    def _():
        return arch(2.7) + stroke((z, 2.8, "d"), (z, 2.45, "d"), (.72, k.T), (5.6, k.BOT, "l"), (4.35, k.BOT, "l"))


def singles(k):
    pick, bar, stem, stroke, L, R, H, V, T = k.pick, k.bar, k.stem, k.stroke, k.L, k.R, k.H, k.V, k.T
    glyph, g, CH, XH, BOT = k.glyph, k.g, k.CH, k.XH, k.BOT

    @glyph("Я")
    def _(): return mirror(g("R"))

    @glyph("З")
    def _(): return mirror(g("Ɛ"))

    @glyph("з")
    def _(): return mirror(g("ɛ"))

    @glyph("Ж")
    def _(): return zhe(k, True, *pick((.42, 8.58), (.12, 8.88)))

    @glyph("ж")
    def _(): return zhe(k, False, *pick((.42, 8.58), (.12, 8.88)))

    @glyph("У")
    def _():
        w = k.DG
        d = pick(242, 243)
        long = stroke((pick(7.5, 7.48), CH, "d", V), (pick(7.5, 7.48), pick(9.4, 9.5), "d", V), (.4, .3),
                      (pick(5.6, 5.55), pick(5.25, 5.2), d, w), (pick(4.35, 4.42), pick(2.75, 2.95), d, w), (.42, .5),
                      (pick(1.75, 1.75), BOT, "l"), (pick(1.15, 1.), BOT, "l"))
        short = stroke((L, CH, "d", V), (L, pick(9.4, 9.5), "d", V), (.4, .3), (pick(3.2, 3.25), pick(6.2, 6.3), 301, w),
                       (pick(4.72, 4.75), pick(3.67, 3.83), 301, w))
        return long + short

    @glyph("б")
    def _():
        y = pick(6.32, 6.4) - H / 2
        return stroke((pick(7.55, 7.6), pick(10.02, 9.85), 207, pick(.95, 1.28)), (.4, .5),
                      (4.95, pick(8.95, 8.88), 188, pick(.95, 1.32)), (.56, .62), (L, 5.2, "d"), (L, 3.17, "d"), T,
                      (4.5, BOT, "r"), T, (R + .02, 3.16, "u"), T, (4.55, y, "l"), k.JT[::-1],
                      (L + k.JX, y - k.JY, 180 + k.JA, k.THIN))

    @glyph("ф")
    def _():
        v, h = pick((1., .92), (1.42, 1.2))
        return (k.ring(pick(.6, .28), -k.O, pick(8.4, 8.72), XH + k.O, pick(.72, .64), pick(.74, .68), v, h)
                + stem(4.5, k.DS, CH, pick(1.03, 1.5)))

    @glyph("ђ")
    def _():
        x = R
        return (stem(L, 0, CH) + bar(8.52, pick(.25, .08), 4.5, pick(.9, 1.2)) + stroke(
            (L + k.JX, k.TOP - k.JY, k.JA, k.THIN), k.JT, ((L + R) / 2, k.TOP, "r"), (T, pick(.74, .63)),
            (x, k.TOP - pick(2.5, 2.78), "d"), (x, -.32, "d"), (.72, T), (5.35, k.DB, "l"), (4.2, k.DB, "l")))

    @glyph("Һ")
    def _():
        y = pick(6.05, 5.95)
        return stem(L, 0, CH) + stroke((L + k.JX, y - k.JY, k.JA, k.THIN), k.JT, (4.5, y, "r"),
                                       (T, pick(.74, .63)), (R, y - pick(2.5, 2.78), "d"), (R, 0, "d"))

    @glyph("ү")
    def _():
        return g("v") + stem(4.5, k.DS, pick(1.1, 1.5))


def tailed(k):
    """Letters of the Turkic and Tajik alphabets with a tail or a bar."""
    pick, bar, stem, stroke, L, R, H, V = k.pick, k.bar, k.stem, k.stroke, k.L, k.R, k.H, k.V
    glyph, g, CH, XH = k.glyph, k.g, k.CH, k.XH
    thin = pick(.9, 1.2)

    def tail(x, end=None):
        """From the foot of the last stroke at x, right and down."""
        end = end or pick(8.62, 8.82)
        w = pick(1., 1.32)
        return bar(H / 2, x, end) + stem(end - w / 2, -2.05, H, w)

    def ghe(ch): return g("Γ") if ch.isupper() else g("г")

    @glyph("Ґ")
    def _(): return ghe("Г") + stem(9.05 - k.inset - V / 2, CH - H, pick(11.75, 11.8))

    @glyph("ґ")
    def _(): return ghe("г") + stem(pick(7.85, 7.95) - V / 2, XH - H / 2, pick(8.7, 8.75))

    @glyph("Ғ")
    def _(): return ghe("Г") + bar(5., pick(.2, .02), pick(5.6, 5.8), thin)

    @glyph("ғ")
    def _(): return ghe("г") + bar(pick(3.5, 3.4), pick(.65, .5), pick(5.6, 5.8), thin)

    @glyph("Ң")
    def _(): return stem(L, 0, CH) + stem(pick(6.95, 6.85), 0, CH) + bar(5.48, L, 6.9) + tail(pick(6.95, 6.85))

    @glyph("ң")
    def _():
        return (stem(L, 0, XH) + stem(pick(6.95, 6.85), 0, XH) + bar(pick(3.57, 3.5), L, 6.9, pick(.92, 1.2))
                + tail(pick(6.95, 6.85)))

    @glyph("Ҷ")
    def _():
        x = pick(6.95, 6.85)
        return stem(x, 0, CH) + cheek(k, True, pick(1.4, 1.42), x) + tail(x)

    @glyph("ҷ")
    def _():
        x = pick(6.95, 6.85)
        return stem(x, 0, XH) + cheek(k, False, pick(1.4, 1.42), x) + tail(x)

    @glyph("Қ")
    def _():
        a = pick(1.42, 1.42)
        z = pick(7.55, 7.6)
        arms = wings(k, a, CH, a + pick(1.2, 1.72), pick(5.32, 5.3), z, pick(.97, 1.44))
        return stem(a, 0, CH) + arms + tail(z - pick(1.15, 1.5))

    @glyph("қ")
    def _():
        a = pick(1.42, 1.42)
        z = pick(7.45, 7.5)
        arms = wings(k, a, XH, a + pick(1.28, 1.78), pick(3.56, 3.55), z, pick(.94, 1.38))
        return stem(a, 0, XH) + arms + tail(z - pick(1.42, 2.))

    @glyph("Җ")
    def _():
        z = pick(7.8, 7.9)
        return zhe(k, True, pick(.3, .02), z) + tail(z - pick(.8, 1.1), pick(8.75, 8.95))

    @glyph("җ")
    def _():
        z = pick(7.8, 7.9)
        return zhe(k, False, pick(.3, .02), z) + tail(z - pick(1.03, 1.4), pick(8.75, 8.95))

    @glyph("Ҳ")
    def _():
        body = move(scale(g("X"), pick(.92, .93), 1.), pick(-.42, -.45))
        return body + tail(pick(6.7, 6.8))

    @glyph("ҳ")
    def _():
        body = move(scale(g("x"), pick(.94, .95), 1.), pick(-.42, -.45))
        return body + tail(pick(6.3, 6.))

    @glyph("Ұ")
    def _(): return g("Y") + bar(2.75, pick(1.6, 1.5), pick(7.4, 7.5), thin)

    @glyph("ұ")
    def _(): return g("ү") + bar(pick(-.35, -.3), pick(1.6, 1.5), pick(7.4, 7.5), thin)


def accented(k):
    glyph, g, pick = k.glyph, k.g, k.pick
    middle = {"г": 4.9, "Γ": 4.6, "y": 4.39, "У": 4.6}
    dotless = {"i": "ı"}

    def put(ch, base, mark, cap):
        glyph(ch)(lambda: g(dotless.get(base, base)) + k.mark[mark](middle.get(base, 4.5), HIGH if cap else LOW, cap))

    for ch, base, mark in (("Ѐ", "E", GRAVE), ("Ё", "E", DOTS), ("Ѓ", "Γ", ACUTE), ("Ї", "I", DOTS), ("Ќ", "K", ACUTE),
                           ("Ѝ", "И", GRAVE), ("Ў", "У", BREVE), ("Й", "И", BREVE), ("Ӣ", "И", MACRON),
                           ("Ӯ", "У", MACRON)):
        put(ch, base, mark, True)
    for ch, base, mark in (("ѐ", "e", GRAVE), ("ё", "e", DOTS), ("ѓ", "г", ACUTE), ("ї", "i", DOTS), ("ќ", "ĸ", ACUTE),
                           ("ѝ", "и", GRAVE), ("ў", "y", BREVE), ("й", "и", BREVE), ("ӣ", "и", MACRON),
                           ("ӯ", "y", MACRON)):
        put(ch, base, mark, False)
