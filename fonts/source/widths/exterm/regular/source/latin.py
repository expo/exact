"""Letters of European, West African and Turkic Latin that are more than a letter and an accent."""
import math

from pen import blob, line, mirror, move, outline, rot180

SHARED = {"Ð": "Đ", "Ɖ": "Đ"}


def draw(k):
    crossed(k)
    joined(k)
    hooked(k)
    turned(k)


def tail(k, x, start, end, w=None, h=None):
    """The tail of y on a stem at x: down from start, round, and up again at end."""
    w, h = w or k.V, h or k.H
    return k.stroke((x, start, "d", w), (x, -.05, "d", w), (k.pick(.7, .66), k.pick(.76, .66)),
                    ((x + end) / 2 + .05, k.DB, "l", h), (k.pick(.73, .66), .6),
                    (end, k.pick(-1.42, -1.3), "u", w))


def crossed(k):
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H = k.glyph, k.g, k.L, k.R, k.H
    thin = pick(.9, 1.2)                # a stroke through a letter, a little lighter

    @glyph("Đ")
    def _(): return g("D") + bar(5.05, pick(.2, .02), 4.35, thin)

    @glyph("đ")
    def _(): return g("d") + bar(8.52, 4.5, pick(8.75, 8.92), thin)

    @glyph("Ħ")
    def _(): return g("H") + bar(7.8, pick(.25, .06), pick(8.75, 8.94), thin)

    @glyph("ħ")
    def _(): return g("h") + bar(8.52, pick(.25, .08), 4.5, thin)

    @glyph("Ŧ")
    def _(): return g("T") + bar(5.1, 2.15, 6.85, thin)

    @glyph("ŧ")
    def _(): return g("t") + bar(pick(3.95, 3.9), 1., 6.35, thin)

    @glyph("Ł")
    def _(): return g("L") + line(.1, 4.1, 4.4, 6.75, pick(.95, 1.3), "vv")

    @glyph("ł")
    def _(): return g("l") + line(2.2, 3.95, 6.8, 6.75, pick(.95, 1.3), "vv")

    @glyph("Þ")
    def _():
        turn = pick((.775, .75), (.72, .69))
        top, low = pick((7.72, 2.52), (7.7, 2.55))
        return stem(L, 0, k.CH) + stroke(
            (L, top, "r"), (4.94, top, "r"), turn, (R + .02, (top + low) / 2, "d"), turn[::-1],
            (4.94, low, "l"), (L, low, "l"))

    @glyph("þ")
    def _(): return stem(L, k.DS, k.CH) + k.bowl(L, R + .03)

    @glyph("ð")
    def _():
        top = pick(6.35, 6.45) - H / 2
        body = stroke((pick(2.72, 2.6), pick(9.72, 9.5), -14, pick(.95, 1.28)), (.56, .6),
                      (R + .02, 4.1, "d"), (R + .02, 3.2, "d"), k.T, (4.5, k.BOT, "l"),
                      k.T, (L - .02, 3.1, "u"), k.T, (4.4, top, "r"), k.JT[::-1],
                      (R - k.JX, top - k.JY, -k.JA, k.THIN))
        return body + line(3.1, 7.62, 7.2, 9.72, pick(.86, 1.12), "vv")

    @glyph("ĸ")
    def _():
        return stem(L, 0, k.XH) + k.fork(k.XH, pick(2.83, 3.36), pick(3.56, 3.55),
                                         pick(7.95, 8.32), pick(.94, 1.4))


def joined(k):
    """Two letters in a cell, and letters that carry a second sign beside them."""
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H, V = k.glyph, k.g, k.L, k.R, k.H, k.V
    XH, CH, DB, T = k.XH, k.CH, k.DB, k.T

    @glyph("ĳ")
    def _():
        v, h = pick((1., .92), (1.42, 1.2))
        a, b = pick((2.35, 7.1), (2.3, 7.25))
        dot = [blob(x, pick(9.36, 9.26), pick(1.75, 1.98), pick(1.58, 1.84), .71) for x in (a, b)]
        return (dot[0] + dot[1] + stem(a, 0, XH, v)
                + bar(XH - h / 2, pick(.75, .55), a, h) + bar(h / 2, pick(.55, .3), pick(4.1, 4.15), h)
                + tail(k, b, XH, pick(4.55, 4.62), v, h)
                + bar(XH - h / 2, pick(5.4, 5.45), b, h))

    @glyph("Ĳ")
    def _():
        v, h = pick((1., .92), (1.42, 1.2))
        a, b = pick((2.25, 7.3), (2.2, 7.42))
        wide = pick(1.62, 1.85)
        return (stem(a, 0, CH, v) + bar(CH - h / 2, a - wide, a + wide, h) + bar(h / 2, a - wide, a + wide, h)
                + stroke((b, CH, "d", v), (b, 2.3, "d", v), (.72, .72), (5.75, h / 2 - k.O, "l", h),
                         (4.55, h / 2 - k.O, "l", h))
                + bar(CH - h / 2, pick(5.1, 5.2), b, h))

    @glyph("Ŀ")
    def _(): return g("L") + blob(pick(6.2, 6.3), 5.1, k.DOT)

    @glyph("ŀ")
    def _(): return g("l") + blob(pick(7.55, 7.62), 5.1, pick(1.85, 2.15))

    @glyph("ŉ")
    def _():
        v = pick(1.02, 1.52)
        a, b = pick((3.4, 7.65), (3.42, 7.6))
        n = stem(a, 0, XH, v) + stroke(
            (a + k.JX - (V - v) / 2, k.TOP - k.JY, k.JA, k.THIN), k.JT, ((a + b) / 2 + .1, k.TOP, "r"),
            (.76, pick(.7, .63)), (b, k.TOP - pick(2.3, 2.5), "d", v), (b, 0, "d", v))
        return n + k.comma(pick(1.25, 1.24), pick(9.2, 9.25), True)

    @glyph("ŋ")
    def _():
        m = (L + R) / 2
        return stem(L, 0, XH) + stroke(
            (L + k.JX, k.TOP - k.JY, k.JA, k.THIN), k.JT, (m, k.TOP, "r"), (T, pick(.74, .63)),
            (R, k.TOP - pick(2.5, 2.78), "d"), (R, 1., "d")) + tail(k, R, 1., pick(3.1, 3.05))

    @glyph("Ŋ")
    def _():
        body = stem(L, 0, CH) + line(L, pick(8.75, 8.63), R, pick(1.25, 1.37), pick(.95, 1.37), "vv")
        return body + tail(k, R, CH, pick(3.1, 3.05))

    @glyph("ſ")
    def _():
        return (stroke((3.5, 0, "u"), (3.5, 7.38, "u"), (.72, T), (5.61, k.CT, "r"), k.HK[::-1],
                       (7.39, 7.8, "d")) + bar(6.35, pick(1.75, 1.5), 3.5))

    @glyph("ẞ")
    def _():
        w = pick(1.02, 1.6)
        return stroke((L, 0, "u"), (L, 6.95, "u"), (.72, T), (4.35, k.CT, "r"), (5.95, k.CT, "r"),
                      (.52, .5), (pick(6.85, 6.65), pick(8.62, 8.35), 236, w), (4.6, 5.75, 236, w),
                      (.42, .42), (5.35, pick(4.95, 5.), -8, w), (.62, .69), (R, 2.62, "d", w),
                      (.7, .74), (4.9, k.BOT, "l"), (3.55, k.BOT, "l"))


def hooked(k):
    """The hooks of Hausa, Fula and Ewe."""
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H, V = k.glyph, k.g, k.L, k.R, k.H, k.V
    XH, CH, CT, DB, T = k.XH, k.CH, k.CT, k.DB, k.T
    A = pick(2.6, 2.8)                # the stem of a capital that leaves room for its hook
    top = CH - H / 2
    fly = stroke((A, top, "l"), (pick(1.95, 1.9), top, "l"), (.72, .66), (pick(.65, .9), pick(7.55, 7.7), "d"))

    @glyph("Ɓ")
    def _():
        m, r, w, h = 5.45, pick(.66, .63), pick(1.02, 1.56), pick(.92, 1.27)
        x = pick(7.72, 7.6)
        return (fly + stem(A, 0, CH)
                + stroke((A, top, "r"), (4.9, top, "r"), r, (x - .35, 7.68, "d", w), r,
                         (4.9, m, "l", h), (A, m, "l", h))
                + stroke((4.8, m, "r", h), (5.05, m, "r", h), r, (x, 2.87, "d", w), r,
                         (4.95, H / 2, "l"), (A, H / 2, "l")))

    @glyph("Ɗ")
    def _():
        side = pick(.7, .62), pick(.79, .7)
        return fly + stem(A, 0, CH) + stroke(
            (A, top, "r"), (4.45, top, "r"), side, (pick(7.72, 7.6), 5, "d"), side[::-1],
            (4.45, H / 2, "l"), (A, H / 2, "l"))

    @glyph("Ƙ")
    def _():
        shift = A - L
        arms = k.fork(CH, pick(2.73, 3.28), pick(5.32, 5.3), pick(7.35, 7.5), pick(.97, 1.42))
        return fly + stem(A, 0, CH) + move(arms, shift - .02)

    head = (pick(7.2, 6.95), T, (4.05, CT, "r"), (pick(.6, .56), .5),
            (pick(5.35, 5.5), pick(8.78, 8.55), pick(-52, -52), pick(.86, 1.2)))

    def neck(x, foot):
        """An ascender that bends over to the right."""
        y, t, crown, turn, end = head
        return stroke((x, foot, "u"), (x, y, "u"), (.72, t), (crown[0] - L + x, *crown[1:]), turn,
                      (end[0] - L + x, *end[1:]))

    @glyph("ɓ")
    def _(): return neck(L, 0) + k.bowl(L, R + .03)

    @glyph("ƙ")
    def _():
        return neck(L, 0) + k.fork(XH, pick(2.83, 3.36), pick(3.56, 3.55), pick(7.95, 8.32), pick(.94, 1.4))

    @glyph("ɗ")
    def _():
        x = pick(6.55, 6.4)
        left = pick(1.3, 1.42)
        m = (left + x) / 2
        bowl = stroke((x - k.JX, k.TOP - k.JY, 180 - k.JA, k.THIN), k.JT, (m, k.TOP, "l"), T,
                      (left, 3.5, "d"), T, (m, k.BOT, "r"), k.JT[::-1], (x - k.JX, k.BOT + k.JY, k.JA, k.THIN))
        return bowl + stroke((x, 0, "u"), (x, 7.6, "u"), (.68, .66), (8.1, CT, "r"), (8.85, CT, "r"))

    @glyph("ɋ")
    def _():
        # A q whose descender turns back up on the outside.
        x = pick(6.12, 5.93)
        bowl = mirror(k.bowl(9 - x, pick(7.6, 7.62)))
        bend = stroke((x, XH, "d"), (x, -.95, "d"), (.66, .61), (7.18, DB, "r", pick(.92, 1.2)),
                      (.64, .65), (8.16, -1.25, "u", pick(.93, 1.13)))
        return bowl + bend

    @glyph("ɖ")
    def _():
        # Make room for the outward turn by bringing the upright in.
        x = pick(6.2, 6.08)
        bowl = mirror(k.bowl(9 - x, 7.78))
        end = pick(.96, 1.28)
        bend = stroke((x, CH, "d"), (x, -.6, "d"), (.7, .68), (7.63, DB, "r"),
                      (.55, .62), (8.53, DB + .75, 65, end))
        return bowl + bend

    @glyph("Ƒ")
    def _():
        x = pick(2.75, 2.85)
        return (bar(CH - H / 2, x, pick(8.3, 8.45)) + bar(5.47, x, pick(6.8, 7.05))
                + stroke((x, CH, "d"), (x, -.42, "d"), (.7, .72), (1.05, DB, "l"), (.25, DB, "l")))

    @glyph("ƒ")
    def _():
        a, w = 82, pick(1.03, 1.6)
        return (stroke((pick(.75, .6), DB, "r"), (1.35, DB, "r"), (.62, .6), (pick(3.27, 3.22), -.35, a, w),
                       (pick(4.3, 4.28), 7.1, a, w), (.6, .66), (6.5, CT, "r"), (pick(7.75, 7.9), CT, "r"))
                + bar(4.85, pick(1.35, 1.1), pick(7.05, 7.25)))

    @glyph("Ƴ")
    def _():
        return y_hook(10., pick(.65, .4))

    def y_hook(top, left):
        w = k.DG
        y = 4.9
        arm = stroke((4.5, y, 61, w), (pick(6.05, 6.), pick(7.95, 7.9), 61, w), (.5, .55),
                     (pick(8.05, 8.), CT, "r", pick(.95, 1.3)), (8.75, CT, "r", pick(.95, 1.3)))
        half = outline(*pick(
            ((.55, 10.), (1.68, 10.), (1.85, 8.6, 2.5, 7.75, 4.5, 5.35), (5.02, 4.8), (5.02, 0.),
             (3.98, 0.), (3.98, 4.8), (3.98, 4.95, 3.92, 5.03, 3.75, 5.24), (1.25, 7.9, .7, 8.4, .55, 10.)),
            ((.3, 10.), (2.08, 10.), (2.2, 8.7, 2.8, 7.75, 4.55, 5.75), (5.34, 4.73), (5.34, 0.),
             (3.66, 0.), (3.66, 4.73), (3.66, 4.93, 3.6, 5., 3.42, 5.2), (1.05, 7.7, .45, 8.3, .3, 10.))))
        return half + arm

    @glyph("ƴ")
    def _():
        a, b = pick((1.4, 6.35), (1.42, 6.3))
        m = (a + b) / 2
        body = stroke((a, XH, "d"), (a, pick(2.6, 2.92), "d"), (pick(.74, .63), T), (m, k.BOT, "r"),
                      k.JT[::-1], (b - k.JX, k.BOT + k.JY, k.JA, k.THIN))
        return body + stroke((pick(1.5, 1.35), DB, "r"), (4., DB, "r"), (.75, .69), (b, .13, "u"),
                             (b, 4.9, "u"), (.66, .62), (8., k.TOP, "r"), (8.75, k.TOP, "r"))


def turned(k):
    """Letters that turn or open another."""
    pick, bar, stem, stroke = k.pick, k.bar, k.stem, k.stroke
    glyph, g, L, R, H, V = k.glyph, k.g, k.L, k.R, k.H, k.V
    T, HK = k.T, k.HK

    @glyph("Ɔ")
    def _(): return mirror(g("C"))

    @glyph("ɔ")
    def _(): return mirror(g("c"))

    @glyph("ə")
    def _(): return rot180(g("e"), 4.5, 3.5)

    @glyph("Ə")
    def _():
        t, thin = pick((.84, .92), (.76, 1.22))
        return (stroke((pick(1.72, 1.6), pick(7.95, 7.9), "u"), HK, (4.42, k.CT, "r"), (T, t),
                       (R + .02, 5., "d"), (t, T), (4.5, k.BOT, "l"), (T, .76), (L - .02, 3.2, "u"),
                       (L - .02, 5.05 + thin / 2, "u")) + bar(5.05, L, R, thin))

    def three(y0, y1, mid, reach, w, h):
        """The two scoops of ɛ and Ɛ."""
        return (stroke((7.38, y1 - reach, "u", w), HK, (4.75, y1, "l", h), (.74, .62),
                       (pick(1.95, 1.9), (y1 + mid) / 2 + .05, "d", w), (.62, .68), (4.6, mid, "r", h),
                       (pick(6.1, 6.2), mid, "r", h))
                + stroke((pick(6.1, 6.2), mid, "l", h), (4.6, mid, "l", h), (.7, .62),
                         (pick(1.55, 1.56), (y0 + mid) / 2, "d", w), (.62, .76), (4.7, y0, "r", h),
                         HK[::-1], (7.5, y0 + reach, "u", w)))

    @glyph("Ɛ")
    def _(): return three(k.BOT, k.CT, 5.35, pick(1.9, 1.95), pick(1.03, 1.58), H)

    @glyph("ɛ")
    def _(): return three(k.BOT, k.TOP, 3.65, pick(1.5, 1.6), pick(1.03, 1.52), pick(.9, 1.2))

    def loop(top, reach, cross, low, half):
        """Two arms that cross and close below, in one stroke with a level start."""
        d = math.degrees(math.atan2(top - cross, reach))
        w, h = pick(.98, 1.44), pick(.92, 1.25)
        near = .82                      # leaves the crossing as a straight line
        arm = stroke((4.5 + reach, top, 180 + d, k.DG), (4.5 - reach * (1 - near), cross - (top - cross) * (1 - near),
                                                      180 + d, pick(.92, 1.3)),
                     (.42, .5), (4.5 - half, low + pick(1.42, 1.4), "d", w), (.62, .68), (4.5, low, "r", h),
                     cap="hb")
        return arm + mirror(arm)

    @glyph("Ɣ")
    def _(): return loop(10., pick(2.98, 2.93), pick(4.5, 4.7), k.BOT, pick(1.8, 1.92))

    @glyph("ɣ")
    def _(): return loop(7., pick(2.85, 2.85), pick(1.7, 1.95), k.DB, pick(1.72, 1.85))

    def vee_hook(top, slant, run):
        # An upright entry, the long diagonal of v, a rounded foot and
        # a climbing right stroke that curls back into the open counter.
        left, right = pick((1.28, 7.52), (1.31, 7.47))
        peak = top + k.O - H / 2
        return stroke((left, top, "d"), (.34, .38), (3.04, 1.52, slant, k.DG),
                      (.61, .49), (4.06, k.BOT, "r"), (.46, .53), (right, top - run, "u"),
                      (.66, .62), (5.94, peak, "l"), (.58, .52),
                      (4.54, peak - .94, 238, pick(.96, 1.34)))

    @glyph("Ʋ")
    def _(): return vee_hook(10., -71, 2.94)

    @glyph("ʋ")
    def _(): return vee_hook(7., -64, 2.33)
