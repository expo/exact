"""Small figures: raised, lowered and in fractions, all from one set of drawings."""
from pen import bar as level, clip, line, rot180, stem as upright


class Small:
    """Draws a figure into the box x0, y0, x1, y1 with an upright weight v and a level one h."""

    def __init__(self, k, x0, y0, x1, y1, v, h):
        self.k, self.box, self.v, self.h = k, (x0, y0, x1, y1), v, h
        self.a, self.b = x0 + v / 2, x1 - v / 2             # the middle of the outer uprights
        self.low, self.high = y0 + h / 2, y1 - h / 2
        self.m = (x0 + x1) / 2
        self.tall = y1 - y0

    def y(self, part): return self.box[1] + self.tall * part

    def bar(self, y, x0, x1): return level(y, x0, x1, self.h)

    def stem(self, x, y0, y1): return upright(x, y0, y1, self.v)

    def stroke(self, *nodes, cap="bb"): return self.k.stroke(*nodes, cap=cap, weights=(self.v, self.h))

    def draw(self, digit): return getattr(self, "d" + digit)()

    def d0(self):
        x0, y0, x1, y1 = self.box
        s = self.v * .1
        return self.k.ring(x0 + s, y0, x1 - s, y1, .6, .72, self.v, self.h)

    def d1(self, foot=True):
        x0, y0, x1, y1 = self.box
        x = self.m + (self.v * .25 if foot else self.v * .5)
        w = self.v * .92
        reach = x0 + self.v * .35
        flag = clip(line(x + self.v * .5, y1 + .25, reach, self.y(.68), w), x1=x, y1=y1)
        return self.stem(x, y0, y1) + flag + (self.bar(self.low, x0, x1) if foot else [])

    def d2(self):
        x0, y0, x1, y1 = self.box
        w = self.v * .96
        return (self.stroke((self.a, self.y(.72), "u"), (.6, .68), (self.m, self.high, "r"), (.72, .62),
                            (self.b, self.y(.7), "d"), (.5, .4), (self.a + self.v * .5, self.low + .06, 222, w))
                + self.bar(self.low, x0, x1))

    def d3(self):
        x0, y0, x1, y1 = self.box
        mid = self.y(.58)
        w = self.v * .92
        neck = self.m - self.v * .45                        # the bowl and the slope share an upright edge
        run = clip(line(x1 - self.v * .35, y1 - self.h * .6, neck - .1, mid - self.h * .3, w),
                   x0=neck, y0=mid - self.h / 2, x1=x1)
        return (self.bar(self.high, x0 + .05, x1 - .05) + run
                + self.stroke((neck, mid, "r"), (self.m, mid, "r"), (.68, .66),
                              (self.b, self.y(.29), "d"), (.66, .7), (self.m - .05, self.low, "l"),
                              (x0 + .05, self.low, "l")))

    def d4(self):
        x0, y0, x1, y1 = self.box
        x = x1 - self.v * 1.05
        beam = self.y(.27)
        leg = clip(line(x, y1 + .1, x0 + self.v * .2, beam, self.v * .92), x0=x0, y1=y1)
        return self.stem(x, y0, y1) + self.bar(beam, x0, x1) + clip(leg, y0=beam - self.h / 2)

    def d5(self):
        x0, y0, x1, y1 = self.box
        top = self.y(.64)
        x = self.a + .06
        return (self.bar(self.high, x - self.v / 2, x1 - .1) + self.stem(x, top - self.h * .52, y1)
                + self.stroke((x, top - self.h * .02, "r"), (self.m, top - self.h * .02, "r"), (.7, .68),
                              (self.b, self.y(.33), "d"), (.66, .72), (self.m - .05, self.low, "l"),
                              (x0 + .05, self.low, "l")))

    def d6(self):
        x0, y0, x1, y1 = self.box
        top = self.y(.6)
        return (self.stroke((x1 - .28, self.high, "l"), (self.m + .25, self.high, "l"), (.68, .7),
                            (self.a, self.y(.5), "d"), (self.a, self.y(.3), "d"), (.66, .72), (self.m, self.low, "r"),
                            (.72, .66), (self.b, self.y(.3), "u"), (.66, .72), (self.m, top - self.h * .02, "l"),
                            (self.a, top - self.h * .02, "l")))

    def d7(self):
        x0, y0, x1, y1 = self.box
        w = self.v * .98
        return self.bar(self.high, x0, x1) + clip(
            line(x1 - w * .18, y1 + .2, self.m - w * .25, y0, w, "hh"), x1=x1, y1=y1)

    def d8(self):
        x0, y0, x1, y1 = self.box
        mid, h = self.y(.55), self.h * .94
        return (self.k.roundel(x0 + .14, mid - h / 2, x1 - .14, y1, self.v * .96, h, .6, .62)
                + self.k.roundel(x0, y0, x1, mid + h / 2, self.v, h, .6, .62))

    def d9(self):
        return rot180(self.d6(), self.m, (self.box[1] + self.box[3]) / 2)


RAISED = dict(zip("0123456789", "⁰¹²³⁴⁵⁶⁷⁸⁹"))
FRACTIONS = {"¼": "14", "½": "12", "¾": "34", "⅓": "13", "⅔": "23", "⅛": "18", "⅜": "38", "⅝": "58", "⅞": "78"}


def draw(k):
    pick, glyph, stroke = k.pick, k.glyph, k.stroke
    v, h = pick((.9, .84), (1.26, 1.08))
    wide = pick(2.28, 2.45)

    def small(digit, y):
        return Small(k, 4.5 - wide, y, 4.5 + wide, y + 5.75, v, h).draw(digit)

    for digit, ch in RAISED.items():
        glyph(ch)(lambda digit=digit: small(digit, 4.35))
        glyph(chr(0x2080 + int(digit)))(lambda digit=digit: small(digit, -2.35))

    def part(digit, x, y):
        f = Small(k, x, y, x + pick(3.42, 3.62), y + 4.95, *pick((.8, .74), (1.06, .92)))
        return f.d1(False) if digit == "1" else f.draw(digit)

    def slash(): return line(7.3, 11.1, 1.7, -1.1, pick(.74, .96), "hh")

    glyph("⁄")(slash)
    for ch, (over, under) in FRACTIONS.items():
        glyph(ch)(lambda over=over, under=under:
                  part(over, pick(.2, 0.), 6.1) + slash() + part(under, 9 - pick(.2, 0.) - pick(3.42, 3.62), -1.1))

    @glyph("⁺")
    def _(): return level(7.2, 4.5 - wide, 4.5 + wide, h) + upright(4.5, 7.2 - wide, 7.2 + wide, v)

    @glyph("⁻")
    def _(): return level(7.2, 4.5 - wide, 4.5 + wide, h)

    @glyph("⁽")
    def _():
        return stroke((pick(5.35, 5.45), 10.75, 232, v), (.42, .5), (pick(3.72, 3.72), 7.2, "d", v), (.5, .42),
                      (pick(5.35, 5.45), 3.65, 308, v))

    @glyph("⁾")
    def _(): return rot180(k.g("⁽"), 4.5, 7.2)

    @glyph("ⁿ")
    def _():
        a, b = 4.5 - wide + v / 2, 4.5 + wide - v / 2
        top = 9.4
        return (upright(a, 4.35, top, v) + stroke(
            (a + v * .2, top - 1.35, 60, v * .6), (.56, .8), (4.62, top - h / 2 + .03, "r", h), (.74, .72),
            (b, top - 1.95, "d", v), (b, 4.35, "d", v)))

    @glyph("º")
    def _():
        return (k.roundel(4.5 - wide, 5.55, 4.5 + wide, 10.07, v, h, .7, .72)
                + level(4.05, 4.5 - wide + .1, 4.5 + wide - .1, h))

    @glyph("ª")
    def _():
        a, b = 4.5 - wide + v / 2, 4.5 + wide - v / 2
        top, low, mid = 10.07 - h / 2, 5.55 + h / 2, 8.02
        return (stroke((a + .12, top - .1, 6, h), (.5, .6), (4.45, top, "r", h), (.72, .68), (b, 8.45, "d", v),
                       (b, 5.55, "d", v))
                + stroke((b, mid, "l", h * .95), (4.4, mid, "l", h * .95), (.7, .66), (a, (mid + low) / 2, "d", v),
                         (.66, .7), (4.35, low, "r", h), (.6, .5), (b - v * .2, low + pick(.85, 1.), 52, v * .62))
                + level(4.05, 4.5 - wide + .1, 4.5 + wide - .1, h))
