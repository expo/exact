"""Accents, the letters that carry them, and the combining marks.

Marks are drawn over the middle of the cell. A double accent on a capital
may rise just above the line, to 14.14 old pixels (1,010 units).
"""
import unicodedata
from types import SimpleNamespace

from pen import blob, bar as level, flipy, mirror, move, outline, rot180, scale

LOW, HIGH = 8.28, 10.88                 # where the approved accents stand

# Stroke, floor of the cup, and diameter of the dot in ỵ.
Y_DOT = ((.90, .95, 1.74), (1.12, 1.19, 2.02))
Y_BOTTOM = -3.47
STACKS = "ǕǗǙǛẪẴỄỖẮẰẲ"

ACUTE, GRAVE, CIRC, TILDE, MACRON = "\u0301", "\u0300", "\u0302", "\u0303", "\u0304"
BREVE, DOT, DOTS, HOOK, RING = "\u0306", "\u0307", "\u0308", "\u0309", "\u030a"
DOUBLE, CARON, HORN, BELOW = "\u030b", "\u030c", "\u031b", "\u0323"
COMMA, CEDILLA, OGONEK, TURNED = "\u0326", "\u0327", "\u0328", "\u0312"

# Letters whose accent does not stand over the middle of the cell, as (Regular, Bold).
CROWN = {
    "u": (4.13, 4.5), "y": (4.39, 4.39), "r": (4.85, 4.85), "t": (4.2, 4.2), "l": (4.5, 4.5),
    "L": (2.9, 3.), "J": (6.05, 6.05),
    "c": (4.6, 4.6), "C": (4.6, 4.6), "G": (4.6, 4.6), "s": (4.5, 4.5), "j": (6.4, 6.5),
    "R": (4.3, 4.3), "D": (4.2, 4.2), "Ơ": (3.72, 3.6), "ơ": (3.72, 3.6), "Ư": (3.75, 4.18), "ư": (3.75, 3.65),
}
# Where the bottom marks stand: under the foot, or in the middle of the letter.
FOOT = {
    "r": (2.55, 2.47), "k": (4.5, 4.5), "K": (4.5, 4.5), "t": (5.4, 5.4), "Y": (4.5, 4.5),
    "Ơ": (4.2, 4.2), "ơ": (4.2, 4.2), "Ư": (4.2, 4.2), "ư": (4.05, 4.1), "u": (4.3, 4.5), "p": (5.4, 5.6),
}


def at(k, table, base):
    return k.pick(*table.get(base, (4.5, 4.5)))


def question(x0, y0, x1, y1, v, t):
    """The hook above: a question mark without its dot, in the box x0, y0, x1, y1."""
    m = x0 + (x1 - x0) * .44                            # here the level stroke begins to turn
    inner = y1 - t
    turn = inner - (inner - y0) * .22                   # and here it is upright
    foot = m + v * .5
    return outline(
        (x0, y1), (m, y1), (m + (x1 - m) * .62, y1, x1, y1 - (y1 - turn) * .4, x1, turn),
        (x1, turn - (turn - y0) * .62, foot + .06, y0 + (turn - y0) * .5, foot, y0), (foot - v, y0),
        (foot - v + .06, y0 + (turn - y0) * .55, x1 - v, turn - (turn - y0) * .35, x1 - v, turn),
        (x1 - v, inner - (inner - turn) * .4, m + (x1 - v - m) * .6, inner, m, inner), (x0, inner))


def shapes(k):
    """The marks themselves, each with its middle on x and its foot at y."""
    pick, stroke, zig = k.pick, k.stroke, k.zig
    w, h = pick((.92, .9), (1.24, 1.16))

    def macron(x, y, cap=False):
        return level(y + pick(.86, .92), x - pick(1.95, 2.05), x + pick(1.95, 2.05), h)

    def breve(x, y, cap=False):
        d, rise = pick(1.72, 1.78), 1.78 if cap else 2.
        return stroke((x - d, y + rise + .1, "d", w), (.62, .74), (x, y + .12 + h / 2, "r", h), (.74, .62),
                      (x + d, y + rise + .1, "u", w))

    def dotted(x, y, cap=False):
        a, b = pick((1.83, 1.62), (2.15, 1.96))
        return blob(x, y + (.98 if cap else pick(1.08, .98)), a, b, .71)

    def hook(x, y, cap=False):
        v, t = pick((.88, .82), (1.12, .92 if cap else 1.02))
        left, right = pick((1.22, 1.36), (1.38, 1.54))
        return question(x - left, y + (.12 if cap else .22), x + right, y + (2.42 if cap else 2.75), v, t)

    def ring(x, y, cap=False):
        # Å has a joined ring in the approved design. A free ring needs a
        # separate row of white and a broad eye even in the Bold.
        if not cap:
            return move(k.halo(8.), x - 4.5)
        d = pick(1.61, 1.72)
        return k.roundel(x - d, 11.22, x + d, 13.82, pick(.77, .9), pick(.66, .77), .6, .61)

    def double(x, y, cap=False):
        lean, rise = (62, 1.92) if cap else (62, 2.3)
        a = stroke((-.3, 0., lean, pick(.86, 1.12)), (-.3 + rise * .532, rise, lean, pick(1., 1.34)), cap="hh")
        return move(a, x - pick(1.4, 1.5), y + .28) + move(a, x + pick(.95, 1.), y + .28)

    def caron(x, y, cap=False):
        return flipy(k.circ(x, y, cap), y + (pick(1.26, 1.2) if cap else 1.36))

    def horn(x, y, reach=1.45):
        """Joins the letter at its shoulder and turns up into the corner of the cell."""
        v = pick(.86, 1.14)
        return stroke((x, y, "r", v), (x + reach - 1.1, y, "r", v), (.72, .66), (x + reach, y + 1.6, "u", v),
                      (x + reach, y + 2.35, "u", v))

    def below(x, y=None):
        a, b = pick((1.7, 1.55), (1.98, 1.78))
        return blob(x, -2.05 if y is None else y, a, b, .71)

    def comma(x, y=-.92):
        """A comma that hangs clear of the foot; y is its top."""
        a = move(k.comma(0., 0.), 0., pick(-.93, -1.1))
        return move(scale(a, pick(.86, .82), pick(.565, .53), cx=0), x, y)

    def ogonek(x):
        """Leaves the foot of a letter at x, falls to the left and opens to the right."""
        return move(outline(*pick(
            ((-.62, .25), (-1.25, -.55, -1.62, -1.15, -1.62, -1.85), (-1.62, -2.72, -1.02, -3.16, -.06, -3.16),
             (.42, -3.16, .83, -3.07, 1.14, -2.9), (.99, -2.2), (.72, -2.33, .44, -2.4, .12, -2.4),
             (-.42, -2.4, -.72, -2.2, -.72, -1.77), (-.72, -1.2, -.3, -.55, .38, .25)),
            ((-.85, .3), (-1.5, -.5, -1.86, -1.15, -1.86, -1.85), (-1.86, -2.8, -1.2, -3.22, -.1, -3.22),
             (.4, -3.22, .86, -3.12, 1.2, -2.92), (1.01, -2.04), (.76, -2.15, .5, -2.22, .24, -2.22),
             (-.32, -2.22, -.6, -2.06, -.6, -1.7), (-.6, -1.2, -.16, -.55, .52, .3)))), x)

    def tick(x, y):
        """The caron of ď ľ Ľ and ť, a falling stroke beside the stem."""
        a, b = pick((.56, .4), (.78, .56))
        return outline((x - a, y), (x - a + .22 - .06, y - 2.45), (x - a + .16 + b, y - 2.45), (x + a, y))

    return SimpleNamespace(ring=ring, macron=macron, breve=breve, dotted=dotted, hook=hook, double=double, caron=caron, horn=horn,
                below=below, comma=comma, ogonek=ogonek, tick=tick)


def draw(k):
    k.m = shapes(k)
    k.mark = {ACUTE: k.acute, GRAVE: k.grave, CIRC: k.circ, TILDE: k.tilde, MACRON: k.m.macron, BREVE: k.m.breve,
              DOT: k.m.dotted, DOTS: k.dots, HOOK: k.m.hook, DOUBLE: k.m.double, CARON: k.m.caron,
              RING: k.m.ring}
    horned(k)
    special(k)
    accented(k)


def horned(k):
    pick, glyph, g = k.pick, k.glyph, k.g

    @glyph("Ơ")
    def _():
        body = k.ring(*pick((.78, -k.O, 7.45), (.45, -k.O, 7.78)), k.CH + k.O, k.T, pick(.855, .773))
        return body + k.m.horn(pick(6.4, 6.25), pick(8.85, 8.7))

    @glyph("ơ")
    def _():
        body = k.ring(*pick((.78, -k.O, 7.45), (.45, -k.O, 7.78)), k.XH + k.O)
        return body + k.m.horn(pick(6.4, 6.3), pick(5.9, 5.75))

    @glyph("Ư")
    def _():
        # Allow for the right wall of Đ and the end of the T bar in Bold.
        left, x = pick((1.4, 6.45), (2., 6.52))
        body = k.stroke((left, k.CH, "d"), (left, 3., "d"), k.T, ((left + x) / 2, k.BOT, "r"), k.T, (x, 3., "u"),
                        (x, k.CH, "u"))
        return body + k.m.horn(x, 8.9, pick(1.85, 1.65))

    @glyph("ư")
    def _():
        x = pick(6.4, 6.25)
        a = pick(1.3, 1.32)
        body = (k.stem(x, 0, k.XH) + k.stroke(
            (a, k.XH, "d"), (a, pick(2.6, 2.92), "d"), (pick(.74, .63), k.T), ((a + x) / 2, k.BOT, "r"), k.JT[::-1],
            (x - k.JX, k.BOT + k.JY, k.JA, k.THIN)))
        return body + k.m.horn(x, 5.9, pick(1.85, 1.95))


def special(k):
    """Letters whose accent changes place or form."""
    pick, glyph, g = k.pick, k.glyph, k.g

    @glyph("ď")
    def _():
        left, x = pick((1.2, 6.3), (1.22, 6.15))
        m = (left + x) / 2
        bowl = k.stroke((x - k.JX, k.TOP - k.JY, 180 - k.JA, k.THIN), k.JT, (m, k.TOP, "l"), k.T,
                        (left, 3.5, "d"), k.T, (m, k.BOT, "r"), k.JT[::-1],
                        (x - k.JX, k.BOT + k.JY, k.JA, k.THIN))
        return bowl + k.stem(x, 0, k.CH) + k.m.tick(pick(8.2, 8.2), 10.1)

    @glyph("ľ")
    def _(): return g("l") + k.m.tick(pick(6.9, 7.1), 10.1)

    @glyph("Ľ")
    def _(): return g("L") + k.m.tick(pick(5.2, 5.4), 10.1)

    @glyph("ť")
    def _(): return g("t") + k.m.tick(pick(6.3, 6.5), 10.4)

    # A shorter return leaves room for wide combining marks.
    def return_stroke(x, top, end):
        return k.stroke((x, top, "d"), (x, .1, "d"), (pick(.72, .66), k.T),
                        (end + .46, k.DB, "l"), (end, k.DB, "l"))

    @glyph("y.short")
    def _():
        a, b = pick((1.66, 7.12), (1.55, 7.35))
        return k.cup(a, b) + return_stroke(b, k.XH, 4.48)

    @glyph("ỵ")
    def _():
        # Raise the floor of the cup and let the full return curl around
        # the dot. The two horizontal strokes have the weight used in g.
        a, b = pick((1.66, 7.12), (1.55, 7.35))
        h, floor, diameter = pick(*Y_DOT)
        y = floor + h / 2
        cup = k.stroke((a, k.XH, "d"), (a, pick(3.43, 3.78), "d"), (pick(.74, .63), k.T),
                       ((a + b) / 2, y, "r", h), k.JT[::-1], (b - k.JX, y + k.JY, k.JA, k.THIN))
        tail = k.stroke((b, k.XH, "d"), (b, -.19, "d"), (pick(.69, .65), k.T), (4.31, Y_BOTTOM + h / 2, "l", h),
                        (pick(.73, .65), .61), (pick(1.81, 1.6), -1.4, "u"))
        dot = blob((a + b) / 2, (floor + h + Y_BOTTOM) / 2, diameter, t=.56)
        return cup + tail + dot

    @glyph("j.short")
    def _(): return g("dotlessj.short") + k.dot(pick(6.4, 6.76))

    @glyph("dotlessj.short")
    def _():
        x = pick(6.4, 6.76)
        return return_stroke(x, k.XH, 4.02) + k.bar(k.XH - k.H / 2, pick(4., 3.86), x)

    @glyph("g.short")
    def _():
        # Leave the upper bowl, the ear and the link alone. Draw in the
        # right side of the lower bowl to make a pocket for the mark.
        return k.approved["g"](lower_right=pick(5.48, 5.62))

    @glyph("ģ")
    def _(): return g("g") + rot180(k.m.comma(4.5, 0.), 4.5, pick(4.95, 4.95))

    @glyph("ı")
    def _(): return k.footed(k.XH)

    # Without their dot, for a mark above.
    @glyph("i.dotbelow")
    def _(): return g("ı") + k.m.below(4.5)

    @glyph("i.ogonek")
    def _(): return g("ı") + k.m.ogonek(pick(*OGONEKS["i"]))

    @glyph("dotlessj")
    def _():
        x = pick(6.4, 6.76)
        return (k.stroke((x, k.XH, "d"), (x, -.32, "d"), (.72, k.T), (4.06, k.DB, "l"), (k.T, .74),
                         (1.56, -.64, "u"), (1.56, .26, "u")) + k.bar(k.XH - k.H / 2, pick(4., 3.86), x))


def small(k, mark, x0, y0, x1, y1, w=None):
    """A mark drawn to fill a box, for the places where two must share the height."""
    pick, stroke = k.pick, k.stroke
    x, d = (x0 + x1) / 2, (x1 - x0) / 2
    v = w or pick(.82, 1.02)
    if mark == CIRC:
        return k.zig((x0 + .3, y0 + .32), (x, y1 - v * .55), (x1 - .3, y0 + .32), w=v)
    if mark == CARON:
        return flipy(small(k, CIRC, x0, y0, x1, y1, v), (y0 + y1) / 2)
    if mark == BREVE:
        return stroke((x0 + v / 2, y1, "d", v), (.6, .74), (x, y0 + v / 2, "r", v), (.74, .6), (x1 - v / 2, y1, "u", v))
    if mark in (ACUTE, GRAVE):
        t = v * 1.35
        shape = outline((x0, y0), (x1 - t * 1.1, y1), (x1, y1), (x0 + t * .95, y0))
        return shape if mark == ACUTE else mirror(shape, x)
    if mark == TILDE:
        e = (y1 - y0 - v) / 2
        y = (y0 + y1) / 2
        return stroke((x0 + v / 2, y - e * 1.05, 80, v), (.6, .6), (x - d * .46, y + e, "r", v), (.43, .43),
                      (x + d * .46, y - e, "r", v), (.6, .6), (x1 - v / 2, y + e * 1.05, 80, v))
    if mark == HOOK:
        return question(x0, y0, x1, y1, v, v * .94)
    if mark == MACRON:
        return level((y0 + y1) / 2, x0, x1, min(v, y1 - y0))
    if mark == DOTS:
        r = min(y1 - y0, (x1 - x0) * .38)
        return blob(x0 + r / 2, y0 + r / 2, r) + blob(x1 - r / 2, y0 + r / 2, r)
    raise KeyError(mark)


def capital_tone(k, first, second, x):
    """A compact stack with the vowel mark on the axis of the letter."""
    pick = k.pick
    w = pick(.73, .87)
    if first == DOTS:
        # Preserve the separation and nearly all the width of the dots
        # on Ü. The point of the caron dips into their interval.
        d, a, b = pick((1.58, 1.49, 1.33), (1.67, 1.73, 1.49))
        low = blob(x - d, 11.43, a, b, .65) + blob(x + d, 11.43, a, b, .65)
        if second == CARON:
            return low + small(k, CARON, x - 2.21, 12.34, x + 2.21, 14.07, w)
        if second == MACRON:
            return low + level(13.46, x - 1.98, x + 1.98, pick(.81, .99))
    else:
        rise = 12.08 if second == TILDE else 12.32
        low = small(k, first, x - 2.22, 10.73, x + 2.22, rise, w)
    if second == TILDE:
        # A broad, shallow wave. Oblique terminals allow the two bends
        # to run out without turning up into vertical strokes.
        y, v = 13.34, pick(.69, .82)
        wave = k.stroke((x - 2.45, y - .46, 60, v), (.64, .58), (x - 1.22, y + .37, "r", v),
                        (.42, .42), (x + 1.22, y - .37, "r", v), (.58, .64), (x + 2.45, y + .46, 60, v))
        return low + wave
    if second == HOOK:
        return low + question(x - 1.24, 12.36, x + 1.35, 14.12, w, .88 * w)
    lean = .21 if second == ACUTE else -.21
    return low + small(k, second, x + lean - 1.19, 12.59, x + lean + 1.19, 14.12, w)


def pair_of_marks(k, first, second, x, cap):
    """Stack the tones, except those that can flank a capital circumflex."""
    pick = k.pick
    if cap and (first in (DOTS, BREVE) or second == TILDE):
        return capital_tone(k, first, second, x)
    if first == DOTS:
        low = small(k, DOTS, x - 2.35, 8.55, x + 2.35, pick(9.98, 10.2))
        box = {MACRON: (x - 1.95, 11.2, x + 1.95, pick(12.1, 12.36)), CARON: (x - 1.9, 10.95, x + 1.9, 13.1)}
        return low + small(k, second, *box.get(second, (x - 1.2, 10.85, x + 1.2, 13.2)), pick(.88, 1.1))
    if cap:
        # Preserve the two silhouettes even where a cell is only eight
        # pixels wide. A grave goes outside the left slope, an acute right.
        w = pick(.73, .86)
        a, b = (x - 3.85, 11.05, x + .02, 13.1), (x + 1.42, 11.12, x + 3.85, 13.4)
        if second == GRAVE:
            a, b = (2 * x - a[2], a[1], 2 * x - a[0], a[3]), (2 * x - b[2], b[1], 2 * x - b[0], b[3])
        return small(k, first, *a, w) + small(k, second, *b, w)
    w = pick(.86, 1.08)
    if first == BREVE:
        low = small(k, BREVE, x - 2.2, 8.4, x + 2.2, 10.25, w)
        high = (x - 2.3, 11.25, x + 2.3, 13.15) if second == TILDE else (x - 1.15, 10.95, x + 1.2, 13.35)
        return low + small(k, second, *high, w)
    if second == TILDE:
        return small(k, CIRC, x - 2.35, 8.35, x + 2.35, 10.55, w) + small(k, TILDE, x - 2.3, 11.35, x + 2.3, 13.2, w)
    side = -1 if second == GRAVE else 1
    a = small(k, CIRC, -2.35, 8.35, 2.35, 10.6, w)
    b = small(k, second, *((1.05, 10.75, 3.6, 13.35) if second != HOOK else (1.35, 10.75, 3.75, 13.4)), w)
    return move(a, x - .55 * side) + move(b, x) if side > 0 else move(a, x + .55) + move(b, x - 4.65)


ACCENTED = (
    "ĀāĂăĄąĆćĈĉĊċČčĎĒēĔĕĖėĘęĚěĜĝĞğĠġĢĤĥĨĩĪīĬĭĮįİĴĵĶķĹĺĻļŃńŅņŇňŌōŎŏŐőŔŕŖŗŘřŚśŜŝŞşŠšŢţŤ"
    "ŨũŪūŬŭŮůŰűŲųŴŵŶŷŸŹźŻżŽžǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹȘșȚțḾḿṢṣẀẁẂẃẄẅẏ"
    + "".join(chr(c) for c in range(0x1ea0, 0x1efa) if chr(c) != "ỵ"))


def accented(k):
    for ch in ACCENTED:
        k.glyph(ch)(lambda ch=ch: compose(k, ch))


def body_of(ch):
    """The letter under the accents, and the accents. The horn belongs to its letter."""
    base, *marks = unicodedata.normalize("NFD", ch)
    if HORN in marks:
        base = unicodedata.normalize("NFC", base + HORN)
        marks.remove(HORN)
    return base, marks


def compose(k, ch):
    base, marks = body_of(ch)
    top = [m for m in marks if m in k.mark]
    dotless = {"i": "ı", "j": "dotlessj"}
    shape = k.g(dotless.get(base, base) if top else base)
    cap = base.isupper() or base in "hkld"
    if top:
        x = at(k, CROWN, base)
        if len(top) == 2:
            shape = shape + pair_of_marks(k, *top, x, cap)
        else:
            slide = {ACUTE: .22, GRAVE: -.22}.get(top[0], 0.) if base == "A" else 0.
            if ch == "Ữ":
                slide = k.pick(0., -.32)  # clearance at the horn
            shape = shape + k.mark[top[0]](x + slide, HIGH if cap else LOW, cap)
    for m in marks:
        if m == BELOW:
            shape = shape + k.m.below(at(k, FOOT, base))
        elif m == COMMA or m == CEDILLA and base in "GKLNRklnr":
            shape = shape + k.m.comma(at(k, FOOT, base))
        elif m == CEDILLA:
            shape = shape + k.cedilla(at(k, FOOT, base) - .15)
        elif m == OGONEK:
            shape = shape + k.m.ogonek(k.pick(*OGONEKS[base]))
    return shape


# Where the ogonek leaves the foot of its letter.
OGONEKS = {"A": (7.35, 7.3), "a": (7.35, 7.3), "E": (6.6, 6.5), "e": (5.6, 5.6), "I": (4.9, 4.9), "i": (4.9, 4.9),
           "U": (5.1, 5.1), "u": (7.2, 7.3)}
