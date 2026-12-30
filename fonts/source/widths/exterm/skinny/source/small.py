"""Small figures: raised, lowered and in fractions, all from one set of drawings."""
from ink import join, turn
from pen import bar, clip, line, stem, stroke


class Small:
    """Draws a figure into the box x0, y0, x1, y1 with an upright weight v and a level one h."""

    def __init__(self, f, x0, y0, x1, y1, v, h):
        self.f, self.box, self.v, self.h = f, (x0, y0, x1, y1), v, h
        self.a, self.b = x0 + v / 2, x1 - v / 2             # the middles of the outer uprights
        self.low, self.high = y0 + h / 2, y1 - h / 2
        self.m = (x0 + x1) / 2

    def y(self, part):
        return self.box[1] + (self.box[3] - self.box[1]) * part

    def stroke(self, *nodes, **more):
        return stroke(*nodes, v=self.v, h=self.h, **more)

    def draw(self, digit):
        return getattr(self, "d" + digit)()

    def d0(self):
        x0, y0, x1, y1 = self.box
        s = self.v * .08
        return self.f.ring(x0 + s, y0, x1 - s, y1, self.v, self.h, .6, .68)

    def d1(self, foot=True):
        x0, y0, x1, y1 = self.box
        x = self.m + self.v * (.2 if foot else .55)
        flag = clip(line(x + self.v * .5, y1 + self.v * .28, x0 + self.v * .3, self.y(.7), self.v * .92), x1=x, y1=y1)
        parts = [stem(x, y0, y1, self.v), flag]
        return join(*parts, bar(self.low, x0, x1, self.h)) if foot else join(*parts)

    def d2(self):
        x0, y0, x1, y1 = self.box
        return join(self.stroke((self.a, self.y(.74), "u"), (.62, .7), (self.m, self.high, "r"), (.72, .66),
                                (self.b, self.y(.72), "d"),
                                (.5, .4), (self.a + self.v * .42, self.low + 4, 238, self.v * .96)),
                    bar(self.low, x0, x1, self.h))

    def d3(self):
        x0, y0, x1, y1 = self.box
        mid = self.y(.585)
        neck = self.m - self.v * .42                        # the bowl and the slope share an upright edge
        run = clip(line(x1 - self.v * .42, y1 - self.h * .5, neck, mid - self.h * .2, self.v * .92), x0=neck,
                   y0=mid - self.h / 2, x1=x1)
        return join(bar(self.high, x0 + 4, x1 - 3, self.h), run,
                    self.stroke((neck, mid, "r"), (self.m, mid, "r"), (.7, .68), (self.b, self.y(.29), "d"),
                                (.68, .72),
                                (self.m - 4, self.low, "l"), (x0 + 4, self.low, "l")))

    def d4(self):
        x0, y0, x1, y1 = self.box
        x, beam = x1 - self.v * 1.02, self.y(.25)
        leg = clip(line(x, y1 + self.v * .1, x0 + self.v * .3, beam, self.v * .92), x0=x0, y0=beam - self.h / 2,
                   y1=y1)
        return join(stem(x, y0, y1, self.v), bar(beam, x0, x1, self.h), leg)

    def d5(self):
        x0, y0, x1, y1 = self.box
        top, x = self.y(.64), self.a + 4
        return join(bar(self.high, x - self.v / 2, x1 - 6, self.h), stem(x, top - self.h * .5, y1, self.v),
                    self.stroke((x, top, "r"), (self.m, top, "r"), (.72, .7), (self.b, self.y(.33), "d"), (.68, .74),
                                (self.m - 4, self.low, "l"), (x0 + 4, self.low, "l")))

    def d6(self):
        x0, y0, x1, y1 = self.box
        top = self.y(.6)
        return self.stroke((x1 - self.v * .3, self.high, "l"), (self.m + self.v * .2, self.high, "l"), (.7, .72),
                           (self.a, self.y(.55), "d"),
                           (self.a, self.y(.3), "d"), (.68, .74), (self.m, self.low, "r"), (.74, .68),
                           (self.b, self.y(.3), "u"),
                           (.68, .74), (self.m, top, "l"), (self.a, top, "l"))

    def d7(self):
        x0, y0, x1, y1 = self.box
        s = self.v * .98
        return join(bar(self.high, x0, x1, self.h), clip(line(x1 - s * .3, y1 + 6, self.m - s * .35, y0, s, "hh"),
                                                         x1=x1, y1=y1))

    def d8(self):
        x0, y0, x1, y1 = self.box
        mid, h = self.y(.55), self.h * .94
        return join(self.f.ring(x0 + 8, mid - h / 2, x1 - 8, y1, self.v * .96, h, .62, .64),
                    self.f.ring(x0, y0, x1, mid + h / 2, self.v, h, .62, .64))

    def d9(self):
        x0, y0, x1, y1 = self.box
        return self.d6().transform(-1, 0, 0, -1, x0 + x1, y0 + y1)


RAISED = dict(zip("0123456789", "⁰¹²³⁴⁵⁶⁷⁸⁹"))
FRACTIONS = {"¼": "14", "½": "12", "¾": "34", "⅓": "13", "⅔": "23", "⅛": "18", "⅜": "38", "⅝": "58", "⅞": "78"}


def draw(k, f):
    w = f.w
    v, h = w(52, 74), w(48, 62)
    a, b = w(98, 88), w(332, 342)
    high, low, tall = 314, -168, 408

    for digit, ch in RAISED.items():
        k[ch] = Small(f, a, high, b, high + tall, v, h).draw(digit)
        k.compose(chr(0x2080 + int(digit)), (ch, 0, low - high))

    s, t = w(44, 56), w(41, 49)
    wide, height = w(172, 180), 352

    def part(digit, x, y):
        figure = Small(f, x, y, x + wide, y + height, s, t)
        return figure.d1(False) if digit == "1" else figure.draw(digit)

    for digit in "12357":
        k["over." + digit] = part(digit, w(8, 2), 436)
    for digit in "2348":
        k["under." + digit] = part(digit, 430 - w(8, 2) - wide, -78)
    k["⁄"] = line(w(362, 364), 796, w(68, 66), -82, w(43, 52), "hh")
    for ch, (over, under) in FRACTIONS.items():
        k.compose(ch, "over." + over, "⁄", "under." + under)

    m = high + tall / 2
    k["⁺"] = join(bar(m, a, b, h), stem(215, m - 122, m + 122, v))
    k["⁻"] = bar(m, a, b, h)
    k["⁽"] = stroke((w(274, 280), m + 262, 236, v), (.42, .5), (w(166, 162), m, "d", v), (.5, .42),
                    (w(274, 280), m - 262, 304, v), v=v, h=h)
    k["⁾"] = turn(k["⁽"], m)
    top = 676
    x, z = a + v / 2, b - v / 2
    k["ⁿ"] = join(stem(x, high, top, v), stroke((x + v * .2, top - 104, 62, v * .6), (.56, .8),
                                                (w(220, 220), top + 4 - h / 2, "r"), (.74, .74),
                                               (z, top - 142, "d"), (z, high, "d"), v=v, h=h))
    # The ordinals stand on a line, with their figure's height.
    foot, crown, under = 408, 724, w(312, 306)
    rule = bar(under, a + 4, b - 4, h)
    k["º"] = join(f.ring(a, foot, b, crown, v, h, .7, .72), rule)
    mid = foot + (crown - foot) * .54
    k["ª"] = join(stroke((x + 6, crown - h * .62, 8, h), (.5, .6), (w(212, 210), crown - h / 2, "r"), (.74, .7),
                         (z, 612, "d"), (z, foot, "d"), v=v, h=h),
                  stroke((z, mid, "l", h * .94), (w(208, 206), mid, "l", h * .94), (.72, .68),
                         (x, (mid + foot + h / 2) / 2, "d"), (.68, .72),
                         (w(202, 198), foot + h / 2, "r"), (.6, .5), (z - v * .2, foot + h + w(16, 20), 52, v * .62),
                         v=v, h=h), rule)
