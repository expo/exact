"""Punctuation, mathematics, currency and marks of trade."""
from pen import blob, both, clip, flipy, line, mirror, move, outline, rot180, scale
from marks import LOW

SHARED = dict(zip("\u00ad\u2010\u2011\u2015‚∆", "---—,Δ"))


def draw(k):
    punctuation(k)
    logic(k)
    calculus(k)
    crossed(k)
    currency(k)
    trade(k)


def punctuation(k):
    pick, bar, stem, glyph, g = k.pick, k.bar, k.stem, k.glyph, k.g
    AX, L, R = k.AX, k.L, k.R

    @glyph("¤")
    def _():
        v, d = pick((.95, .92), (1.4, 1.34))
        arm = line(4.5 + 1.62, AX + 1.62, 4.5 + 3.3, AX + 3.3, d)
        half = arm + flipy(arm, AX)
        return k.roundel(4.5 - 2.6, AX - 2.55, 4.5 + 2.6, AX + 2.55, v, v * .94, .6, .62) + half + mirror(half)

    @glyph("¦")
    def _(): return stem(4.5, -1.16, 3.85) + stem(4.5, 6.15, 11.16)

    @glyph("¨")
    def _(): return k.dots(4.5, LOW)

    @glyph("¯")
    def _(): return k.m.macron(4.5, LOW)

    @glyph("´")
    def _(): return k.acute(4.5, LOW)

    @glyph("¸")
    def _(): return k.cedilla(4.35)

    @glyph("„")
    def _():
        a = scale(k.comma(0., k.DOT / 2), .924, pick(.861, .82), cx=0)
        return move(a, 2.95) + move(a, 6.3)

    @glyph("†")
    def _(): return stem(4.5, -1.16, k.CH + .3) + bar(6.85, pick(1.35, 1.15), pick(7.65, 7.85))

    @glyph("‡")
    def _():
        a, b = pick((1.35, 7.65), (1.15, 7.85))
        return stem(4.5, -1.16, k.CH + .3) + bar(6.95, a, b) + bar(2.2, a, b)

    @glyph("‰")
    def _():
        v, h = pick((.74, .7), (.92, .9))

        def eye(x, y): return k.roundel(x - pick(1.38, 1.42), y, x + pick(1.38, 1.42), y + 4.05, v, h, .62, .64)
        return (eye(pick(1.62, 1.5), 6.02) + eye(pick(4.38, 4.42), -k.O) + eye(pick(7.48, 7.52), -k.O)
                + line(6.15, k.CH, pick(.7, .72), 0, pick(.76, .94), "hh"))

    @glyph("‹")
    def _(): return k.zig((5.9, AX + 3.05), (2.95, AX), (5.9, AX - 3.05), w=pick(.95, 1.36))

    @glyph("›")
    def _(): return mirror(g("‹"))

    def prime(x):
        a, b = pick((.42, .62), (.6, .88))
        return outline((x - .8 - a, 6.2), (x + .45 - b, 10.6), (x + .45 + b, 10.6), (x - .8 + a, 6.2))

    @glyph("′")
    def _(): return prime(4.6)

    @glyph("″")
    def _(): return prime(3.05) + prime(6.25)


def logic(k):
    pick, bar, stem, stroke, glyph, g = k.pick, k.bar, k.stem, k.stroke, k.glyph, k.g
    AX, CH, H, V, T = k.AX, k.CH, k.H, k.V, k.T
    a = k.inset + .045
    w = pick(1., 1.45)

    @glyph("≡")
    def _():
        d = pick(2.75, 2.85)
        return bar(AX + d, a, 9 - a) + bar(AX, a, 9 - a) + bar(AX - d, a, 9 - a)

    @glyph("∴")
    def _():
        r = pick(1.75, 2.1)
        return blob(4.5, AX + 2.5, r) + blob(1.95, AX - 2.1, r) + blob(7.05, AX - 2.1, r)

    @glyph("∧")
    def _(): return k.zig((1.25, AX - 3.6), (4.5, AX + 3.75), (7.75, AX - 3.6), w=w, cap="hh")

    @glyph("∨")
    def _(): return flipy(g("∧"), AX)

    @glyph("∪")
    def _():
        return stroke((k.L, AX + 3.7, "d"), (k.L, AX - .4, "d"), (.76, T), (4.5, AX - 3.65 + H / 2, "r"), (T, .76),
                      (k.R, AX - .4, "u"), (k.R, AX + 3.7, "u"))

    @glyph("∩")
    def _(): return flipy(g("∪"), AX)

    @glyph("⊂")
    def _():
        d = 3.4 - H / 2
        return stroke((8., AX + d, "l"), (4.7, AX + d, "l"), (T, .76), (k.L - .1, AX, "d"), (.76, T),
                      (4.7, AX - d, "r"), (8., AX - d, "r"))

    @glyph("⊃")
    def _(): return mirror(g("⊂"))

    @glyph("∈")
    def _(): return g("⊂") + bar(AX, k.L - .1, pick(7.6, 7.7))

    @glyph("∉")
    def _(): return g("∈") + line(6.55, AX + 4.9, 2.95, AX - 4.9, pick(.86, 1.12), "hh")

    @glyph("∅")
    def _():
        return (k.ring(k.inset - .15, AX - 3.65, 9.15 - k.inset, AX + 3.65, .6, .6)
                + line(7.95, AX + 4.65, 1.05, AX - 4.65, pick(.86, 1.12)))

    @glyph("∀")
    def _(): return flipy(g("A"), CH / 2)

    @glyph("∃")
    def _(): return mirror(g("E"))


def calculus(k):
    pick, bar, stem, stroke, glyph, g = k.pick, k.bar, k.stem, k.stroke, k.glyph, k.g
    AX, CH, H, V, T, L, R = k.AX, k.CH, k.H, k.V, k.T, k.L, k.R

    @glyph("∂")
    def _():
        top = pick(6.2, 6.3) - H / 2
        return stroke((pick(1.75, 1.62), pick(9.1, 8.9), 24), (.5, .62), (pick(4.35, 4.3), k.CT, "r"), (.76, .7),
                      (R, 5.6, "d"), (R, 3.6, "d"), (.72, T), (4.35, k.BOT, "l"), T, (L - .02, 3.05, "u"), T,
                      (4.35, top, "r"), k.JT[::-1], (R - k.JX, top - k.JY, -k.JA, k.THIN))

    @glyph("∏")
    def _():
        a = pick(2.15, 2.1)
        return bar(CH - H / 2, .55, 8.45) + stem(a, -1.3, CH) + stem(9 - a, -1.3, CH)

    @glyph("∑")
    def _(): return scale(g("Σ"), 1.03, 1.13, cy=CH)

    @glyph("√")
    def _():
        w = pick(1., 1.46)
        return outline(*pick(
            ((.35, 5.3), (.35, 4.45), (1.88, 4.45), (3.85, -1.05), (4.75, -1.05), (8.35, 11.), (7.28, 11.),
             (4.32, .92), (2.6, 5.3)),
            ((.15, 5.65), (.15, 4.4), (1.45, 4.4), (3.32, -1.1), (4.85, -1.1), (8.7, 11.), (7.08, 11.),
             (4.18, 1.55), (2.55, 5.65))))

    @glyph("∞")
    def _():
        v, h = pick((.95, .9), (1.36, 1.24))
        x, d = pick((.62, 2.35), (.4, 2.42))
        right = stroke((4.5, AX, -52, pick(.86, 1.2)), (.42, .5), (6.45, AX - d + h / 2, "r", h), (.68, .66),
                       (9 - x - v / 2, AX, "u", v), (.66, .68), (6.45, AX + d - h / 2, "l", h), (.5, .42),
                       (4.5, AX, 232, pick(.86, 1.2)))
        return right + rot180(right, 4.5, AX)

    @glyph("∫")
    def _():
        a = 84
        return stroke((pick(1.25, 1.1), pick(-2.06, -1.9), "r"), (pick(1.75, 1.65), pick(-2.06, -1.9), "r"), (.68, .6),
                      (4.12, .9, a), (4.88, 8.2, a), (.6, .68), (pick(7.25, 7.35), pick(11.16, 11.), "r"),
                      (pick(7.75, 7.9), pick(11.16, 11.), "r"))


def crossed(k):
    """Letters with a bar or two through them."""
    pick, bar, stem, glyph, g = k.pick, k.bar, k.stem, k.glyph, k.g
    CH, H = k.CH, k.H
    b = pick(.76, .87)                   # the weight of the bars
    a, z = pick((.38, 8.62), (.28, 8.72))

    def rails(y, d=1.02): return bar(y + d, a, z, b) + bar(y - d, a, z, b)

    @glyph("₦")
    def _():
        v, d = pick((1., .93), (1.38, 1.12))
        x = pick(1.78, 1.76)
        return (stem(x, 0, CH, v) + stem(9 - x, 0, CH, v) + rails(5., 1.13)
                + clip(line(x, 9.35, 9 - x, .65, d), x - v / 2, 0., 9 - x + v / 2, CH))

    @glyph("₩")
    def _():
        # A single rail crosses the W where the diagonals are far apart.
        d = pick(.9, 1.12)
        half = line(.95, CH, 2.57, 0, d, "hh") + line(2.57, 0, 4.38, 7.75, d, "hh")
        return half + mirror(half) + bar(6.15, a, z, pick(.83, 1.))

    @glyph("₭")
    def _():
        x = pick(1.84, 1.92)
        arms = k.fork(CH, pick(2.92, 3.37), 5.18, pick(7.84, 8.14), pick(.98, 1.38))
        return stem(x, 0, CH, pick(1., 1.48)) + arms + bar(5.18, a, pick(5.8, 6.), pick(.9, 1.14))

    @glyph("₮")
    def _():
        half = line(pick(1.85, 1.67), 3.08, pick(7.15, 7.33), 5.55, pick(.85, 1.09), "vv")
        return g("T") + half + move(half, 0, pick(2.06, 2.22))

    @glyph("₴")
    def _(): return mirror(g("S")) + rails(5., 1.19)

    @glyph("₱")
    def _():
        turn = pick((.75, .74), (.7, .68))
        x, low = pick((1.75, 3.35), (1.8, 3.26))
        v, h = pick((1., .92), (1.42, 1.16))
        top = CH - h / 2
        return (stem(x, 0, CH, v) + k.stroke((x, top, "r", h), (4.7, top, "r", h), turn,
                (pick(7.05, 6.95), (top + low) / 2, "d", v), turn[::-1], (4.7, low, "l", h), (x, low, "l", h))
                + rails(6.44, 1.02))

    @glyph("₽")
    def _():
        body = move(scale(g("P"), .95, 1.), pick(.42, .45))
        edge = pick(.2, .02)
        return body + bar(5.31, edge, 2., H) + bar(pick(2.6, 2.5), edge, pick(5.9, 6.1), pick(.9, 1.16))


def currency(k):
    pick, bar, stem, stroke, glyph, g = k.pick, k.bar, k.stem, k.stroke, k.glyph, k.g
    CH, H, V, L, R, T, CT, BOT = k.CH, k.H, k.V, k.L, k.R, k.T, k.CT, k.BOT
    w = pick(.86, 1.1)

    @glyph("₡")
    def _():
        slash = line(4.65, 11.05, 2.65, -1.05, pick(.71, .84), "hh")
        return g("C") + slash + move(slash, pick(1.9, 2.))

    @glyph("₵")
    def _(): return g("C") + stem(4.65, -1.2, 11.2, w)

    @glyph("₲")
    def _(): return g("G") + stem(4.6, CH - .6, 11.2, w) + stem(4.6, -1.2, .6, w)

    @glyph("₫")
    def _():
        body = scale(g("d"), 1., .9)
        return (body + bar(pick(7.95, 7.9), 4.3, pick(8.75, 8.92), pick(.86, 1.1))
                + bar(-1.72, pick(1.3, 1.1), pick(8., 8.3), pick(.9, 1.16)))

    @glyph("₿")
    def _():
        lean = [stem(x, y0, y1, w) for x in pick((3.05, 5.1), (3.1, 5.3)) for y0, y1 in ((CH - .5, 11.3), (-1.3, .5))]
        return g("B") + sum(lean, [])

    @glyph("₸")
    def _():
        a = k.inset
        return bar(CH - H / 2, a, 9 - a) + bar(pick(7.25, 7.1), a, 9 - a) + stem(4.5, 0, 7.1)

    @glyph("₪")
    def _():
        v, h = pick((.98, .92), (1.36, 1.2))
        a, b, top = pick((1.25, 5.85, 8.95), (1.02, 5.9, 8.95))
        half = stem(a, 0, top, v) + stroke((a, top - h / 2, "r", h), (3.6, top - h / 2, "r", h), (.74, .7),
                                           (b, 6.55, "d", pick(.91, 1.1)), (b, 2.95, "d", pick(.91, 1.1)))
        return half + rot180(half, 4.5, top / 2)

    @glyph("₹")
    def _():
        h, d = pick((.88, .96), (1.12, 1.36))
        y, a, z = pick(7.35, 7.3), pick(1.1, .85), pick(7.95, 8.2)
        top, low = CH - h / 2, pick(4.62, 4.6)
        return (bar(top, a, z, h) + bar(y, a, z, h)
                + stroke((a, top, "r", h), (3.4, top, "r", h), (.72, .7), (pick(6.05, 6.), (top + low) / 2, "d"),
                         (.7, .72), (3.4, low, "l", h), (a, low, "l", h))
                + line(pick(2.35, 2.3), low, pick(6.75, 6.75), 0, d, "hh"))

    @glyph("₺")
    def _():
        d = pick(.86, 1.08)
        x = pick(2.75, 2.85)
        rail = line(pick(.75, .6), 5.05, pick(6.1, 6.2), 7.35, d, "vv")
        return (stem(x, 0, CH) + rail + move(rail, 0, -2.05)
                + stroke((x, H / 2, "r"), (4., H / 2, "r"), (T, .72), (pick(7.45, 7.4), 4.6, "u"),
                         (pick(7.45, 7.4), 5.05, "u")))

    @glyph("₾")
    def _():
        top = pick(9.3, 9.25) - H / 2
        # Carry both strokes well past the inside of the arch. Leave
        # enough of the counter to see three separate slots in Bold.
        pair = stem(3.45, 5.38, 11.18, pick(.84, 1.))
        v = pick(V, 1.56)
        a, b = k.inset + v / 2, 9 - k.inset - v / 2
        arch = stroke((b, 3.55, "u", v), (b, 4.5, "u", v), (.8, T), (4.5, top, "l"), (T, .8),
                      (a, 4.5, "d", v), (a, 3.4, "d", v), (.72, T), (4.6, H / 2, "r"), (8., H / 2, "r"))
        return arch + pair + mirror(pair)


def trade(k):
    pick, bar, stem, stroke, glyph, g = k.pick, k.bar, k.stem, k.stroke, k.glyph, k.g
    CH = k.CH

    @glyph("№")
    def _():
        v, d = pick((.92, .86), (1.24, 1.12))
        a, b = pick((.72, 4.85), (.68, 4.7))
        x0, x1 = pick((5.75, 8.78), (5.7, 8.95))
        body = stem(a, 0, CH, v) + stem(b, 0, CH, v) + line(a, pick(8.35, 8.1), b, pick(1.65, 1.9), d, "vv")
        return (body + k.roundel(x0, 3.75, x1, 8.05, pick(.84, 1.06), pick(.78, .96), .66, .68)
                + bar(2.35, x0 + .05, x1 - .05, pick(.84, 1.06)))

    def disc():
        return k.roundel(.18, .65, 8.82, 9.49, pick(.77, .95), pick(.735, .91), .613, .608)

    @glyph("℗")
    def _():
        v, h = pick((.85, .78), (1.12, 1.))
        y, low = 7.55 - h / 2, 4.75
        return (disc() + stem(3.35, 2.6, 7.55, v)
                + stroke((3.35, y, "r", h), (4.75, y, "r", h), (.7, .66), (6.1, (y + low) / 2, "d", v), (.66, .7),
                         (4.75, low, "l", h), (3.35, low, "l", h)))

    v, h = pick((.72, .74), (.94, .94))
    top, low = CH, 4.9

    def em(a, z):
        half = clip(k.slant(a + v / 2, top - .1, (a + z) / 2 - v * .5, low + 1.7, v * .96), x0=a, x1=(a + z) / 2)
        return stem(a + v / 2, low, top, v) + stem(z - v / 2, low, top, v) + both(half, (a + z) / 2)

    @glyph("™")
    def _():
        a, z = pick((.1, 3.75), (.05, 3.7))
        m = (a + z) / 2
        return bar(top - h / 2, a, z, h) + stem(m, low, top, v) + em(*pick((4.55, 8.85), (4.4, 8.92)))

    @glyph("℠")
    def _():
        a, z = pick((.18, 3.6), (.02, 3.68))
        m, mid = (a + z) / 2, (top + low) / 2
        ess = stroke((z - .08, top - h / 2, "l", h), (m, top - h / 2, "l", h), (.72, .66),
                     (a + v / 2 + .05, (top + mid) / 2 + .02, "d", v), (.66, .72), (m, mid, "r", h), (.72, .66),
                     (z - v / 2, (low + mid) / 2 - .02, "d", v), (.66, .72), (m, low + h / 2, "l", h),
                     (a + .05, low + h / 2, "l", h))
        return ess + em(*pick((4.55, 8.85), (4.4, 8.92)))
