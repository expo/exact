"""Modern Greek. What it shares with Latin is the Latin glyph."""
import math

from pen import blob, both, clip, line, mirror, outline, poly, rev
from marks import HIGH, LOW

SHARED = dict(zip("ΑΒΕΖΗΙΚΜΝΟΡΤΥΧοκε\u037e\u0387\u2126", "ABEZHIKMNOPTYXoĸɛ;·Ω"))


def draw(k):
    capitals(k)
    rounds(k)
    arms(k)
    tails(k)
    tonos(k)


def capitals(k):
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H, V, CH = k.glyph, k.g, k.L, k.R, k.H, k.V, k.CH
    edge = k.inset

    @glyph("Γ")
    def _(): return stem(L, 0, CH) + bar(CH - H / 2, L, 9.05 - edge)

    @glyph("Π")
    def _(): return stem(L, 0, CH) + stem(R, 0, CH) + bar(CH - H / 2, L, R)

    @glyph("Θ")
    def _(): return g("O") + bar(5., L, R, pick(.92, 1.22))

    @glyph("Λ")
    def _():
        # The roof of A without its beam. The walls lean in sooner, or it would be an arch.
        lean = 62
        u, v = pick((3.3, 7.76), (3.2, 7.1))
        half = stroke((L, 0, "u"), (L, .6, "u"), (.5, .5), (u, v, lean, k.DG),
                      (5.4, v + (5.4 - u) * math.tan(math.radians(lean)), lean, k.DG), cap="bh")
        return clip(both(half), y1=CH)

    @glyph("Δ")
    def _():
        # Straight sides: with the walls of A it would be a house.
        a, tip, low, high, w = pick((.62, .56, .97, 8.42, 2.12), (.3, .76, 1.3, 7.62, 2.42))
        side = poly((a, 0.), (4.5 - tip, CH), (4.5 + tip, CH), (9 - a, 0.))
        return side + [rev(poly((w, low), (9 - w, low), (4.5, high))[0])]

    @glyph("Ξ")
    def _():
        return (bar(CH - H / 2, edge + .05, 8.95 - edge) + bar(5.12, pick(1.75, 1.6), pick(7.25, 7.4), pick(.95, 1.3))
                + bar(H / 2, edge - .05, 9.05 - edge))

    @glyph("Σ")
    def _():
        return poly(*pick(
            ((1., 0.), (1., .9), (4.72, 5.16), (1.1, 9.12), (1.1, 10.), (7.75, 10.), (7.75, 9.03), (2.62, 9.03),
             (6.06, 5.32), (6.06, 5.), (2.5, .97), (7.95, .97), (7.95, 0.)),
            ((.72, 0.), (.72, 1.3), (4.15, 5.17), (.82, 8.72), (.82, 10.), (8.05, 10.), (8.05, 8.64), (3.12, 8.64),
             (6.28, 5.38), (6.28, 4.94), (3.02, 1.36), (8.28, 1.36), (8.28, 0.))))

    @glyph("Φ")
    def _():
        v, h = pick((1., .92), (1.46, 1.22))
        return (k.ring(pick(.72, .42), 1.35, pick(8.28, 8.58), 8.65, pick(.76, .68), pick(.74, .7), v, h)
                + stem(4.5, 0, CH, pick(1.03, 1.52)))

    @glyph("Ψ")
    def _():
        v = pick(1., 1.46)
        a, y = pick(1.25, 1.18), pick(3.55, 3.6)
        return (stroke((a, CH, "d", v), (a, 6.35, "d", v), (.74, k.T), (4.5, y, "r"), (k.T, .74),
                       (9 - a, 6.35, "u", v), (9 - a, CH, "u", v)) + stem(4.5, 0, CH, pick(1.03, 1.5)))

    @glyph("Ω")
    def _():
        foot = pick(3.68, 3.85)
        half = stroke((pick(3.12, 3.05), .25, 90, V), (pick(3.12, 3.05), pick(.95, 1.35), 90, V), (.4, .42),
                      (L - .06, 5.75, "u"), (.82, k.T), (4.5, k.CT, "r"))
        return half + mirror(half) + bar(H / 2, edge - .1, foot) + bar(H / 2, 9 - foot, 9.1 - edge)


def rounds(k):
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H, V, T = k.glyph, k.g, k.L, k.R, k.H, k.V, k.T
    TOP, BOT, XH, DS, JX, JY, JA, JT, THIN = k.TOP, k.BOT, k.XH, k.DS, k.JX, k.JY, k.JA, k.JT, k.THIN

    @glyph("α")
    def _():
        x = pick(6.72, 6.62)
        m = pick(4.02, 3.95)
        left = pick(1.42, 1.44)
        bowl = stroke((x + pick(.12, .02), TOP - JY, 180 - JA, THIN), JT, (m, TOP, "l"), T, (left, 3.5, "d"), T,
                      (m, BOT, "r"), JT[::-1], (x - JX, BOT + JY, JA, THIN))
        spine = stroke((pick(7.62, 7.58), XH, 259), (x, pick(3.1, 3.2), 262), (.6, .6),
                       (pick(8.3, 8.45), H / 2 - .02, "r", pick(.9, 1.22)), cap="hb")
        return bowl + spine

    @glyph("β")
    def _():
        mid, h = 5.62, pick(.92, 1.27)
        return (stroke((L, DS, "u"), (L, 7.35, "u"), (.72, T), (pick(4.2, 4.2), k.CT, "r"), (.76, .68),
                       (pick(6.95, 6.75), pick(7.95, 7.85), "d", pick(1.03, 1.56)), (.66, .66), (4.35, mid, "l", h),
                       (3.1, mid, "l", h))
                + stroke((3.1, mid, "r", h), (4.45, mid, "r", h), (.7, .68), (R, 2.92, "d"), (.72, T),
                         (4.5, BOT, "l"), JT[::-1], (L + JX, BOT + JY, 180 - JA, THIN)))

    @glyph("δ")
    def _():
        top = pick(6.25, 6.3) - H / 2
        return (stroke((pick(7.05, 7.2), pick(8.5, 8.1), "u"), k.HK, (4.75, k.CT, "l"), (.72, .64),
                       (pick(2.42, 2.55), pick(8.3, 8.22), "d", pick(1., 1.5)), (.36, .42), (R + .02, 3.3, "d"),
                       (.72, T), (4.5, BOT, "l"), T, (L - .02, 3.05, "u"), T, (4.35, top, "r"), JT[::-1],
                       (pick(6.6, 6.4), pick(4.75, 4.6), pick(-52, -52), THIN)))

    @glyph("θ")
    def _():
        a = pick(1.22, .92)
        return (k.ring(a, -k.O, 9 - a, k.CH + k.O, pick(.66, .6), pick(.8, .74))
                + bar(5., a + V / 2, 9 - a - V / 2, pick(.92, 1.22)))

    @glyph("ρ")
    def _():
        return stroke((L, DS, "u"), (L, 3.5, "u"), T, (4.55, TOP, "r"), T, (R + .03, 3.5, "d"), T,
                      (4.45, BOT, "l"), JT[::-1], (L + JX, BOT + JY, 180 - JA, THIN))

    @glyph("σ")
    def _():
        top = XH - H / 2
        x = pick(7.02, 7.)
        m = (L + x) / 2 - .05
        return (stroke((m, top, "r"), T, (x, pick(3.35, 3.3), "d"), T, (m, BOT, "l"), T, (L - .05, 3.4, "u"), T,
                       close=True) + bar(top, m, pick(8.45, 8.6)))

    @glyph("φ")
    def _():
        v, h = pick((1., .92), (1.46, 1.22))
        a = pick(1.2, 1.12)
        x = pick(4.5, 4.5)
        return stroke((pick(2.95, 2.95), pick(6.62, 6.5), 205, h), (.62, .62), (a, 3.3, "d", v), T,
                      (4.5, h / 2 - k.O, "r", h), T, (9 - a, 3.75, "u", v), (T, .72),
                      (pick(6.2, 6.25), XH + k.O - h / 2, "l", h), (.74, .72), (x, 4.75, "d", v), (x, DS, "d", v))

    @glyph("ω")
    def _():
        w, hw = pick((.955, .91), (1.4, 1.2))
        a = pick(1.22, 1.08)
        half = stroke((pick(2.72, 2.72), pick(6.72, 6.6), 208, hw), (.62, .62), (a, 2.95, "d", w), (.74, .74),
                      (pick(2.82, 2.78), hw / 2 - k.O, "r", hw), (.7, .7), (4.5, 2.35, "u", w), (4.5, 4.6, "u", w))
        return half + mirror(half)


def arms(k):
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H, V, T = k.glyph, k.g, k.L, k.R, k.H, k.V, k.T
    TOP, BOT, XH, DS, DG = k.TOP, k.BOT, k.XH, k.DS, k.DG

    @glyph("γ")
    def _():
        left = stroke((pick(.62, .5), TOP, "r"), (pick(1.05, .95), TOP, "r"), (.62, .4), (4.5, -.55, "d", V),
                      (4.5, DS, "d", V))
        return left + line(pick(7.75, 7.75), XH, pick(4.485, 4.5), -.6, DG, "hh")

    @glyph("η")
    def _():
        return stem(L, 0, XH) + stroke(
            (L + k.JX, TOP - k.JY, k.JA, k.THIN), k.JT, ((L + R) / 2, TOP, "r"), (T, pick(.74, .63)),
            (R, TOP - pick(2.5, 2.78), "d"), (R, DS, "d"))

    def foot(x, top, end):
        return stroke((x, top, "d"), (x, pick(2.5, 2.75), "d"), (.74, T), (x + pick(1.85, 1.85), BOT, "r"),
                      k.HK[::-1], (end, pick(1.95, 1.95), "u"))

    @glyph("ι")
    def _(): return foot(pick(3.2, 3.1), XH, pick(6.7, 6.8))

    @glyph("τ")
    def _(): return bar(XH - H / 2, k.inset, 9 - k.inset) + foot(pick(4.1, 4.), XH - .3, pick(7.45, 7.5))

    @glyph("π")
    def _():
        a, b = pick((2.45, 6.3), (2.35, 6.3))
        w = pick(1.03, 1.58)
        return (bar(XH - H / 2, pick(.62, .4), pick(8.38, 8.6)) + stem(a, 0, XH - .2, w)
                + stroke((b, XH - .2, "d", w), (b, pick(2., 2.2), "d", w), (.7, .7),
                         (pick(8.05, 8.2), H / 2 - .02, "r", pick(.9, 1.24))))

    @glyph("λ")
    def _():
        d = -65
        w = pick(1.02, 1.56)
        long = stroke((pick(1.02, .9), k.CT, "r"), (pick(1.45, 1.35), k.CT, "r"), (.6, .5),
                      (pick(3.62, 3.55), pick(7.35, 7.3), d, w), (pick(7.05, 7.), 0, d, w), cap="bh")
        return long + line(pick(4.42, 4.35), pick(5.55, 5.5), pick(1.62, 1.6), 0, DG, "hh")

    @glyph("ν")
    def _():
        half = clip(g("v"), x1=4.5)
        w = pick(1.03, 1.62)
        right = stroke((pick(7.55, 7.45), XH, "d", w), (pick(7.55, 7.45), 6.3, "d", w), (.42, .4),
                       (pick(4.44, 4.4), pick(.35, .5), 233, w), (pick(4.1, 3.9), pick(-.1, -.16), 233, w))
        return half + clip(right, y0=0., x0=pick(3.99, 3.69))

    @glyph("υ")
    def _():
        t = pick(.74, .63)
        return stroke((L, XH, "d"), (L, pick(2.6, 2.92), "d"), (t, T), (4.5, BOT, "r"), (T, t),
                      (R, pick(2.9, 3.), "u"), (R, XH, "u"))

    @glyph("χ")
    def _():
        d = -62
        w = pick(1., 1.52)
        curve = stroke((pick(.62, .5), TOP, "r"), (pick(.98, .9), TOP, "r"), (.62, .5), (3.15, 4.62, d, w),
                       (5.85, -.46, d, w), (.5, .62), (pick(8.02, 8.1), k.DB, "r"), (pick(8.38, 8.5), k.DB, "r"))
        return curve + line(pick(7.75, 7.8), XH, pick(1.25, 1.2), DS, pick(.96, 1.42), "hh")

    @glyph("ψ")
    def _():
        v, h = pick((1., .95), (1.46, 1.26))
        a = pick(1.25, 1.18)
        t = pick(.74, .66)
        return (stroke((a, XH, "d", v), (a, 2.7, "d", v), (t, T), (4.5, h / 2 - k.O, "r", h), (T, t),
                       (9 - a, 2.7, "u", v), (9 - a, XH, "u", v)) + stem(4.5, DS, XH, pick(1.03, 1.5)))


def tails(k):
    """ζ, ξ and ς end in the same tail."""
    pick, bar, stroke = k.pick, k.bar, k.stroke
    glyph, L, H, T, CH, TOP = k.glyph, k.L, k.H, k.T, k.CH, k.TOP
    y = pick(.62, .78)                  # the level stretch before the tail
    end = ((pick(5.35, 5.3), y - .02, "r"), (.62, .66), (pick(7.12, 7.05), pick(-.72, -.7), "d", pick(1., 1.5)),
           (.62, .5), (pick(5.45, 5.35), pick(-2.52, -2.45), 207, pick(.9, 1.22)))

    @glyph("ζ")
    def _():
        return (bar(CH - H / 2, pick(1.6, 1.4), pick(7.55, 7.7))
                + stroke((pick(6.95, 6.85), CH - H / 2, 222, pick(.96, 1.36)), (.42, .5), (L, 3.6, "d"), (.76, T),
                         (4.6, y, "r"), *end))

    @glyph("ξ")
    def _():
        w, h = pick(1.02, 1.55), pick(.92, 1.24)
        mid = 5.45
        return (bar(CH - H / 2, pick(1.5, 1.3), pick(7.3, 7.45))
                + stroke((pick(6.6, 6.4), CH - H / 2, 187, h), (.55, .6), (pick(2.05, 2.05), 7.35, "d", w), (.6, .68),
                         (4.7, mid, "r", h), (pick(6.6, 6.75), mid, "r", h))
                + stroke((pick(6.6, 6.75), mid, "l", h), (4.7, mid, "l", h), (.68, .6), (L, 3., "d"), (.62, T),
                         (4.6, y, "r"), *end))

    @glyph("ς")
    def _():
        return stroke((7.42, k.XH - pick(2., 2.25), "u"), k.HK, (4.7, TOP, "l"), T, (L - .04, 3.75, "d"), (.76, T),
                      (4.6, y, "r"), *end)


def tonos(k):
    pick, stroke, glyph, g = k.pick, k.stroke, k.glyph, k.g

    def accent(x, y0=8.4, y1=10.85, lean=1.05):
        """Steeper than an acute, and heavier at the top."""
        a, b = pick((.5, .62), (.72, .86))
        m = lean / 2
        return outline((x - m - a, y0), (x + m - b, y1), (x + m + b, y1), (x - m + a, y0))

    def capital(x):
        return accent(x, 10.95, 13.2, .95)

    @glyph("΄")
    def _(): return accent(4.5)

    @glyph("΅")
    def _(): return twin(4.5)

    def twin(x):
        w = pick(1.42, 1.66)
        d = pick(2.55, 2.68)
        return blob(x - d, 9.35, w) + blob(x + d, 9.35, w) + accent(x, 8.75, 11.6, 1.1)

    for ch, base in zip("ΆΈΉΊΌΎΏ", "AEHIOYΩ"):
        glyph(ch)(lambda base=base: g(base) + capital(pick(1.3, 1.25)))
    middle = {"α": 4.2, "ι": pick(3.2, 3.1), "ω": 4.5, "υ": 4.5, "η": 4.5, "ε": 4.6, "o": 4.5}
    for ch, base in zip("άέήίόύώ", ("α", "ɛ", "η", "ι", "o", "υ", "ω")):
        glyph(ch)(lambda base=base: g(base) + accent(middle.get(base, 4.6)))
    glyph("ΐ")(lambda: g("ι") + twin(3.7))
    glyph("ΰ")(lambda: g("υ") + twin(4.5))
    glyph("ϊ")(lambda: g("ι") + k.dots(3.5, LOW))
    glyph("ϋ")(lambda: g("υ") + k.dots(4.5, LOW))
    glyph("Ϊ")(lambda: g("I") + k.dots(4.5, HIGH, True))
    glyph("Ϋ")(lambda: g("Y") + k.dots(4.5, HIGH, True))
    k.tonos, k.high_tonos = accent, capital
