"""Letters of European, West African and Turkic Latin that are more than a letter and an accent."""
from ink import cut, dot, flip, join, path, shift, turn
from pen import clip, line


SHARED = {"Ð": "Đ", "Ɖ": "Đ"}


def draw(k, f):
    crossed(k, f)
    joined(k, f)
    hooked(k, f)
    turned(k, f)
    horned(k, f)


def crossed(k, f):
    w, bar, thin, stem, stroke = f.w, f.bar, f.thin, f.stem, f.stroke
    v, h, l, r = f.v, f.h, f.l, f.r

    k["Đ"] = join(k["D"], bar(362, w(3, 0), w(222, 226), thin))
    k["đ"] = join(k["d"], bar(605, w(196, 192), w(427, 430), thin))
    k["Ħ"] = join(k["H"], bar(560, w(4, 0), w(426, 430), thin))
    k["ħ"] = join(k["h"], bar(605, w(3, 0), w(234, 238), thin))
    k["Ŧ"] = join(k["T"], bar(362, w(84, 74), w(346, 356), thin))
    k["ŧ"] = join(k["t"], bar(282, w(52, 40), w(344, 356), thin))
    slash = w(54, 72)
    k["Ł"] = join(k["L"], line(w(-2, -6), 274, w(222, 232), 452, slash, "vv"))
    k["ł"] = join(k["l"], line(w(84, 74), 272, w(322, 326), 462, slash, "vv"))
    k["Þ"] = join(stem(f.L, 0, 714), bowl(f, l + v, w(390, 400), 562, 160))
    k["þ"] = join(k["b"], k["p"])
    # The arm of ð runs over into the right side of its bowl.
    body = f.ring(f.X, -6, 430 - f.X, w(452, 456), k=.739, ky=.74)
    arm = stroke((w(120, 112), w(690, 680), -12, w(56, 76)), (.55, .62), (430 - f.X - v / 2, 330, "d"),
                 (430 - f.X - v / 2, 220, "d"))
    k["ð"] = join(body, arm, line(w(122, 114), w(548, 540), w(344, 352), w(668, 662), w(50, 66), "vv"))
    k["ĸ"] = join(stem(f.L, 0, 500), f.fork(l + v, 500, 254, w(396, 410), w(404, 416), w(88, 126), w(57, 77),
                                            w(27, 37)))


def bowl(f, a, x, high, low, v=None, h=None, flat=.5):
    """A bowl like that of P, on a stem whose right edge is a, between two outer heights."""
    v, h = v or f.v, h or f.h
    m = a + (x - a) * flat
    y = (high + low) / 2
    turn_ = 1 - (42 / (x - m))
    side = (high - y) * .27
    inner = .5 * (high - low) - h
    i = x - v
    outer = path((a - 20, low), (a - 20, high), (m, high), (m + (x - m) * turn_, high, x, high - side, x, y),
                 (x, low + side, m + (x - m) * turn_, low, m, low))
    return cut(outer, path((a, low + h), (a, high - h), (m - 5, high - h),
                           (i - 24, high - h, i, high - h - inner * .22, i, y),
                           (i, low + h + inner * .22, i - 24, low + h, m - 5, low + h)))


def joined(k, f):
    """Two letters in a cell, and letters that carry a second sign beside them."""
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    v, h, l, r, T = f.v, f.h, f.l, f.r, f.T

    s, t = w(54, 74), w(52, 66)                 # two letters share the cell
    a, b = w(104, 104), w(334, 346)
    dots = join(*(dot(x, 659, w(46, 53), w(52, 60)) for x in (a, b)))
    k["ĳ"] = join(dots, stem(a, 0, 500, s), bar(500 - t / 2, w(24, 16), a, t), bar(t / 2, w(18, 8), w(190, 192), t),
                  stroke((b, 500, "d", s), (b, -20, "d", s), T, (w(262, 268), t / 2 - 205, "l", t),
                         (w(196, 198), t / 2 - 205, "l", t)),
                  bar(500 - t / 2, w(254, 252), b, t))
    a, b = w(100, 100), w(350, 354)
    k["Ĳ"] = join(stem(a, 0, 714, s), bar(714 - t / 2, w(18, 8), w(182, 190), t),
                  bar(t / 2, w(18, 8), w(182, 190), t),
                  stroke((b, 714, "d", s), (b, 170, "d", s), T, (w(268, 270), t / 2 - 6, "l", t),
                         (w(222, 226), t / 2 - 6, "l", t)),
                  bar(714 - t / 2, w(262, 262), b, t))
    k["ŉ"] = join(stem(w(154, 158), 0, 500, w(56, 78)),
                  f.shoulder(w(182, 197), w(404, 414), v=w(56, 78)),
                  shift(k["’"], w(-147, -140), w(-20, -18)))
    k["ŋ"] = join(stem(f.L, 0, 500), f.shoulder(l + v, r, 60), f.tail(f.R, 80, w(170, 166)))
    k["Ŋ"] = join(k["N"], f.tail(430 - l - w(29, 40), 80, w(170, 166), v=w(58, 80)))
    k["ſ"] = join(f.crook(w(150, 134), w(404, 414)), bar(433 - h / 2, w(52, 42), w(170, 170)))
    # A capital ß: the roof slopes back into the bowl.
    x, e = w(388, 398), w(58, 84)
    k["ẞ"] = join(stroke((f.L, 0, "u"), (f.L, 540, "u"), T, (w(196, 196), f.CAP, "r"), (w(262, 262), f.CAP, "r"),
                         (.62, .5),
                         (w(312, 304), w(612, 600), 240, e), (w(224, 222), w(440, 436), 240, e), (.5, .4),
                         (w(256, 250), w(392, 384), -12, e), (.66, .72), (x - v / 2, 180, "d"), T,
                         (w(250, 246), f.BOT, "l"),
                         (w(182, 178), f.BOT, "l")))


def hooked(k, f):
    """The hooks of Hausa, Fula and Ewe."""
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    v, h, l, r, T = f.v, f.h, f.l, f.r, f.T
    s = w(138, 146)                             # the stem of a capital that leaves room for its hook
    u = w(58, 82)
    e = s + u / 2
    fly = stroke((s, f.SCAP, "l"), (w(118, 128), f.SCAP, "l"), (.7, .72), (w(38, 40), 560, "d", w(52, 64)))

    k["Ɓ"] = join(fly, stem(s, 0, 714, u), bowl(f, e, w(384, 392), 714, w(360, 352), u, flat=.38),
                  bowl(f, e, w(400, 408), w(418, 428), 0, u, flat=.38))
    k["Ɗ"] = join(fly, stem(s, 0, 714, u), bowl(f, e, w(400, 408), 714, 0, u, flat=.3))
    k["Ƙ"] = join(fly, stem(s, 0, 714, u), f.fork(e, 714, 364, w(404, 412), w(412, 418), w(76, 106), w(50, 66),
                                                  w(27, 36)))
    neck = f.crook(l, w(300, 308))
    k["ɓ"] = join(neck, f.belly(l + v, 430 - f.X))
    k["ƙ"] = join(neck, f.fork(l + v, 500, 254, w(396, 410), w(404, 416), w(88, 126), w(57, 77), w(27, 37)))
    x = w(304, 298)
    bowl_ = flip(f.belly(430 - x + v / 2, 430 - w(28, 20)))
    k["ɗ"] = join(bowl_, stroke((x, 0, "u"), (x, 560, "u"), (.72, .7), (w(404, 408), f.CAP, "r"),
                                (w(424, 428), f.CAP, "r")))
    k["ɖ"] = join(k["d"], stroke((f.R, 60, "d"), (f.R, -90, "d"), (.7, .66), (w(412, 416), f.LOW, "r"),
                                 (430, f.LOW, "r")))
    x = w(144, 146)
    k["Ƒ"] = join(bar(f.SCAP, x, w(408, 416)), bar(385, x, w(360, 374)),
                  stroke((x, 714, "d"), (x, -60, "d"), T, (w(48, 46), f.LOW, "l"), (w(14, 8), f.LOW, "l")))
    a, u = 83, w(60, 90)
    k["ƒ"] = join(stroke((w(12, 6), f.LOW, "r"), (w(36, 32), f.LOW, "r"), (.7, .62), (w(174, 172), 20, a, u),
                         (w(234, 232), 510, a, u),
                         (.62, .7), (w(388, 392), f.CAP, "r"), (w(416, 422), f.CAP, "r")),
                         bar(433 - h / 2, w(76, 64), w(356, 368)))
    # Y whose right arm stands up and then turns over sharply, as on ƴ.
    arm = stroke((w(190, 190), w(292, 292), 62, w(58, 84)), (w(240, 236), w(386, 380), 62, w(58, 84)), (.6, .6),
                 (w(292, 286), 520, "u", w(60, 88)), (w(292, 286), 560, "u", w(60, 88)), (.76, .74),
                 (w(388, 392), f.SCAP, "r"), (w(430, 432), f.SCAP, "r"))
    k["Ƴ"] = join(clip(k["Y"], x1=216), stem(215, 0, w(337, 336)), clip(arm, x0=214))
    x = w(296, 288)
    k["ƴ"] = join(f.cup(w(30, 22), x - v / 2), stroke((w(66, 58), f.LOW, "r"), (w(150, 146), f.LOW, "r"), T,
                                                      (x, -10, "u"), (x, 330, "u"),
                                                 (.72, .72), (w(404, 408), f.TOP, "r"), (w(424, 428), f.TOP, "r")))


def turned(k, f):
    """Letters that turn or open another."""
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    v, h, l, r, T = f.v, f.h, f.l, f.r, f.T
    k["Ɔ"] = flip(k["C"])
    k["ɔ"] = flip(k["c"])
    k["ə"] = turn(k["e"], 250)
    x, z = f.X + v / 2, 430 - f.X - v / 2
    y = w(362, 362)
    k["Ə"] = join(stroke((w(74, 74), 560, "u"), (.72, .74), (w(207, 207), f.CAP, "r"), (.77, .76), (z, 357, "d"),
                         (.76, .77), (215, f.BOT, "l"),
                         (.77, .76), (x, 210, "u"), (x, y + w(28, 37), "u")), bar(y, x, z, w(56, 74)))

    def three(top, mid, reach, u, t):
        """The two scoops of ɛ and Ɛ."""
        b, m = f.BOT, mid
        upper = stroke((w(362, 362), top - reach, "u", u), (.6, .74), (w(226, 228), top, "l", t), (.74, .7),
                       (w(86, 90), (top + m) / 2 + 2, "d", u), (.68, .7), (w(212, 214), m, "r", t),
                       (w(290, 298), m, "r", t))
        lower = stroke((w(290, 298), m, "l", t), (w(212, 214), m, "l", t), (.7, .7),
                       (w(68, 72), (b + m) / 2 - 2, "d", u),
                       (.7, .74), (w(222, 224), b, "r", t), (.74, .6), (w(368, 368), b + reach, "u", u))
        return join(upper, lower)

    k["Ɛ"] = three(f.CAP, w(380, 378), w(122, 132), f.v, f.h)
    k["ɛ"] = three(f.TOP, w(262, 262), w(100, 104), w(60, 86), w(54, 70))

    def loop(top, crossing, low, reach, half, u, t):
        """Two arms that cross and close below."""
        arm = stroke((215 + reach, top, "d", u), (215 + reach, top - 30, "d", u), (.3, .5),
                     (215, crossing, 243, u * .94), (.5, .6),
                     (215 - half, (crossing + low) / 2 - 18, "d", u * .94), (.72, .74), (215, low, "r", t))
        return join(arm, flip(arm))

    k["Ɣ"] = loop(714, w(258, 278), f.BOT, w(140, 140), w(84, 88), v, h)
    k["ɣ"] = loop(500, w(72, 86), f.LOW, w(134, 134), w(80, 86), w(60, 88), w(54, 72))

    def lap(top, bend, u=v):
        """U with its right side bent in at the top."""
        return stroke((f.L, top, "d", u), (f.L, bend, "d", u), T, (215, f.BOT, "r"), (T[1], T[0]),
                      (f.R, bend, "u", u),
                      (f.R, top - w(170, 180), "u", u), (.7, .74), (w(256, 258), top - h / 2, "l"),
                      (w(228, 226), top - h / 2, "l"))

    k["Ʋ"] = lap(714, 209)
    k["ʋ"] = lap(500, w(200, 206))


def horned(k, f):
    """Ơ and Ư with their horn; the accents come over them later."""
    w, stem, stroke = f.w, f.stem, f.stroke
    v, h, T = f.v, f.h, f.T
    u, t = w(48, 56), w(46, 56)

    def horn(x, y):
        """Leaves the letter at its shoulder and turns up into the corner of the cell."""
        end = 433 - u / 2
        return stroke((x, y, "r", t), (x + 8, y, "r", t), (.72, .68), (end, y + 104, "u", u), (end, y + 150, "u", u))

    k.horn = horn
    o = w(358, 356)
    k["Ơ"] = join(f.ring(w(24, 18), -6, o, 720, ky=.826, k=.76), horn(o - w(54, 70), w(610, 600)))
    k["ơ"] = join(f.ring(w(24, 18), -6, o, 506), horn(o - w(54, 70), w(420, 412)))
    # In Bold its left stem stands where that of U does, clear of Đ and T before it.
    x, a, s = w(322, 310), w(62, 76), w(61, 84)
    k["Ư"] = join(stroke((a, 714, "d"), (a, 209, "d"), T, ((a + x) / 2, f.BOT, "r"), (T[1], T[0]), (x, 209, "u"),
                         (x, 714, "u"), v=s),
                  horn(x, w(624, 612)))
    x = w(322, 306)
    k["ư"] = join(f.cup(w(31, 16), x - v / 2), stem(x, 0, 500), horn(x, w(410, 402)))
