"""Accents, the letters that carry them, and the combining marks.

A mark is drawn over the middle of the cell. A plain one fits the lowercase, a .cap one the
capitals. Where two marks meet over lowercase each is .short and they climb; over capitals
they stand side by side, .side; three and four share the width as .third and .quarter. The
capitals of Vietnamese with a tilde and of Pinyin have pairs of their own, which climb too.
Two marks below are a .pair. The accents of the first 194 characters are taken from there.
"""
import unicodedata

from ink import cut, dot, flip, join, path, poly, reflect, ring, shift, turn
from marks import wave
from pen import bar, fit, portion, stem, stroke as raw, zigzag

ACUTE, GRAVE, CIRC, TILDE, MACRON = "\u0301", "\u0300", "\u0302", "\u0303", "\u0304"
BREVE, DOT, DOTS, HOOK, RING = "\u0306", "\u0307", "\u0308", "\u0309", "\u030a"
DOUBLE, CARON, TURNED, HORN, BELOW = "\u030b", "\u030c", "\u0312", "\u031b", "\u0323"
COMMA, CEDILLA, OGONEK = "\u0326", "\u0327", "\u0328"

ABOVE = [chr(c) for c in (*range(0x300, 0x316), 0x31a)]
UNDER = [chr(c) for c in (*range(0x316, 0x31a), *range(0x31c, 0x329))]
CEILING = 952                           # just under the top of the line

# Where the first mark of a row stands, half its greatest width, and the way to the next.
ROWS = {"side": (107, 94), "third": (74, 58), "quarter": (55, 43)}
STEPS = {"side": 216, "third": 141, "quarter": 107}

# The pairs that climb over a capital too, by their lower mark.
CLIMBING = {CIRC: (TILDE,), BREVE: (TILDE,), DOTS: (MACRON, ACUTE, CARON, GRAVE)}

# How far the marks of a letter stand from the middle of the cell, above and below, as
# (Regular, Bold), and where its ogonek leaves its foot.
CROWN = {
    "L": (-92, -92), "l": (-28, -28), "J": (66, 66), "j": (74, 74), "r": (22, 22), "R": (-10, -8), "D": (-8, -6),
    "T": (0, 0), "g": (-12, -12), "G": (6, 6), "C": (6, 6), "c": (6, 6), "Ơ": (-21, -22), "ơ": (-21, -22),
    "Ư": (-20, -22), "ư": (-20, -26), "u": (0, 0), "t": (-34, -34), "f": (50, 50), "d": (0, 0),
}
FOOT = {
    "r": (-104, -106), "t": (48, 48), "l": (50, 50), "Ơ": (-21, -22), "ơ": (-21, -22), "Ư": (-19, -22),
    "ư": (-19, -26), "g": (0, 0), "Y": (0, 0), "k": (0, 0), "K": (0, 0),
}
OGONEKS = {"A": (352, 346), "a": (352, 346), "E": (330, 326), "e": (264, 262), "I": (240, 240), "i": (240, 240),
           "U": (232, 232), "u": (352, 346)}

ACCENTED = (
    "ĀāĂăĄąĆćĈĉĊċČčĎĒēĔĕĖėĘęĚěĜĝĞğĠġĢĤĥĨĩĪīĬĭĮįİĴĵĶķĹĺĻļŃńŅņŇňŌōŎŏŐőŔŕŖŗŘřŚśŜŝŞşŠšŢţŤ"
    "ŨũŪūŬŭŮůŰűŲųŴŵŶŷŸŹźŻżŽžǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹȘșȚțḾḿṢṣẀẁẂẃẄẅ"
    + "".join(chr(c) for c in range(0x1ea0, 0x1efa) if chr(c) != "ỵ"))
DOTLESS = {"i": "ı", "j": "dotlessj"}


def draw(k, f):
    marks = Marks(k, f)
    marks.approved()
    marks.upper()
    marks.lower()
    marks.stacks()
    special(k, f, marks)
    for ch in ACCENTED:
        compose(k, ch, marks)


def name(mark, form=None):
    """A mark is its character; a form of it has a name."""
    return f"uni{ord(mark):04X}.{form}" if form else mark


def stack(first, second, cap):
    return f"uni{ord(first):04X}{ord(second):04X}" + (".cap" if cap else "")


def seat(drawing, y):
    return shift(drawing, 0, y - drawing.bounds[1])


def question(x0, y0, x1, y1, v, t):
    """The hook above: a question mark without its dot, in a box."""
    m = x0 + (x1 - x0) * .42
    inner = y1 - t
    side = inner - (inner - y0) * .24
    foot = m + v * .5
    return path((x0, y1), (m, y1), (m + (x1 - m) * .66, y1, x1, y1 - (y1 - side) * .4, x1, side),
                (x1, side - (side - y0) * .6, foot + 4, y0 + (side - y0) * .5, foot, y0), (foot - v, y0),
                (foot - v + 4, y0 + (side - y0) * .58, x1 - v, side - (side - y0) * .32, x1 - v, side),
                (x1 - v, inner - (inner - side) * .4, m + (x1 - v - m) * .6, inner, m, inner), (x0, inner))


class Marks:
    def __init__(self, k, f):
        self.k, self.f, self.w = k, f, f.w

    def approved(self):
        """The accents of á à â ã ä å and of their capitals."""
        self.lc, self.cap = {}, {}
        for mark, small, great in ((ACUTE, "é", "É"), (GRAVE, "è", "È"), (CIRC, "ê", "Ê"), (TILDE, "õ", "Õ"),
                                   (DOTS, "ë", "Ë"), (RING, "å", "Å")):
            self.lc[mark] = portion(self.k[small], lambda x, y, X, Y: y > 540)
            self.cap[mark] = portion(self.k[great], lambda x, y, X, Y: y > 725)

    def upper(self):
        """The other marks over a letter, for the lowercase and for the capitals."""
        w, x = self.w, 215
        lc, cap = self.lc, self.cap
        s, t = w(54, 72), w(52, 68)
        lc[MACRON] = bar(634, x - w(122, 128), x + w(122, 128), t)
        cap[MACRON] = bar(838, x - w(122, 128), x + w(122, 128), t)

        def breve(low, high):
            d = w(104, 104)
            return raw((x - d, high, "d", s), (.66, .74), (x, low + t / 2, "r", t), (.74, .66), (x + d, high, "u", s),
                       v=s, h=t)
        lc[BREVE] = breve(w(584, 578), w(728, 724))
        cap[BREVE] = breve(w(782, 778), w(922, 922))
        lc[DOT] = dot(x, w(652, 654), w(52, 63), w(54, 64))
        cap[DOT] = dot(x, w(846, 846), w(52, 62), w(54, 62))
        a, b = w(-68, -74), w(82, 90)
        lc[HOOK] = question(x + a, 580, x + b, w(764, 768), w(52, 68), w(48, 60))
        cap[HOOK] = question(x + a, 768, x + b, w(944, 948), w(52, 66), w(46, 56))

        def double(low, high):
            lean, u = w(76, 72), w(52, 70)
            one = path((-u * .42, low), (lean - u * .62, high), (lean + u * .62, high), (u * .52, low))
            d = w(84, 90)
            return join(shift(one, x - d - lean / 2), shift(one, x + d - lean / 2))
        lc[DOUBLE] = double(576, 752)
        cap[DOUBLE] = double(776, 942)
        lc[CARON] = shift(reflect(lc[CIRC], sum(lc[CIRC].bounds[1::2]) / 2), 0, 6)
        cap[CARON] = reflect(cap[CIRC], sum(cap[CIRC].bounds[1::2]) / 2)

        comma = self.comma(x, 0)
        upright = seat(comma, 580)
        turned = seat(turn(comma), 580)
        lc.update({
            "\u0305": bar(640, -3, 433, t),
            "\u030d": stem(x, 576, 752, s),
            "\u030e": join(stem(x - w(56, 62), 576, 752, s), stem(x + w(56, 62), 576, 752, s)),
            "\u030f": flip(lc[DOUBLE]),
            "\u0310": join(fit(lc[BREVE], 90, 570, 340, 684), dot(x, w(730, 732), w(42, 50))),
            "\u0311": reflect(lc[BREVE], 656),
            "\u0313": upright, TURNED: turned, "\u0314": flip(upright), "\u0315": shift(upright, w(150, 142)),
            "\u031a": join(bar(720, 214, 344, t), stem(344 - s / 2, 590, 720 + t / 2, s)),
        })
        for c in ABOVE:
            if c not in cap:
                a, b, right, top = lc[c].bounds
                foot = b + 196
                cap[c] = fit(lc[c], a, foot, right, min(CEILING, foot + top - b))
        for c in ABOVE:
            self.k[c] = lc[c]
            self.k[name(c, "cap")] = cap[c]
        for c in ABOVE:
            a, b, right, top = lc[c].bounds
            half = min((right - a) * .46, 124)
            middle = x if c != "\u0315" else 330
            self.k[name(c, "short")] = self.small(c, middle - half, 578, middle + half, 578 + min(top - b, 138),
                                                  w(48, 60))
            _, low, _, tip = cap[c].bounds
            low, tip = max(low, 776), min(tip, 942)
            for form, (at, limit) in ROWS.items():
                half = min((right - a) / 2, limit)
                if c == TILDE:          # low enough to lie as a wave
                    low, tip = 846 - .55 * half, 846 + .55 * half
                self.k[name(c, form)] = self.small(c, at - half, low, at + half, tip,
                                                   w(46, 56) if form == "side" else w(36, 42))

    def lower(self):
        """The marks below a letter."""
        w, x, y = self.w, 215, -142
        s, t = w(50, 62), w(48, 58)
        d = w(112, 118)
        tack = join(bar(y, x - d, x + 40, t), stem(x + 40, y - 84, y + 84, s))
        up = join(bar(y - 58, x - d, x + d, t), stem(x, y - 62, y + 78, s))
        rounded = ring(x, y, w(82, 88), w(82, 86), w(46, 56), w(44, 54), .6)
        hook = raw((x, 10, "d"), (x, -90, "d"), (.7, .66), (x + 82, -198, "r"), (x + 104, -198, "r"), v=s, h=t)
        self.under = {
            "\u0316": self.small(GRAVE, x - 84, -222, x + 84, -64, s), "\u0317": self.small(ACUTE, x - 84, -222,
                x + 84, -64, s),
            "\u0318": tack, "\u0319": flip(tack),
            "\u031c": shift(cut(rounded, bar(y, x + 10, x + 200, 400)), 38),
            "\u031d": up, "\u031e": reflect(up, y),
            "\u031f": join(bar(y, x - 100, x + 100, t), stem(x, y - 90, y + 90, s)),
            "\u0320": bar(y, x - d, x + d, t), "\u0321": hook, "\u0322": flip(hook),
            BELOW: dot(x, y, w(51, 61), w(52, 60)),
            "\u0324": join(dot(x - w(90, 94), y, w(45, 54), w(46, 54)), dot(x + w(90, 94), y, w(45, 54), w(46, 54))),
            "\u0325": rounded, COMMA: self.comma(x, -62), CEDILLA: self.cedilla(), OGONEK: self.ogonek(x),
        }
        for c in UNDER:
            self.k[c] = self.under[c]
            a, b, right, top = self.under[c].bounds
            half = min((right - a) / 2, 78)
            self.k[name(c, "pair")] = fit(self.under[c], 107 - half, b, 107 + half, top)
        self.k[name(BELOW, "small")] = dot(x, -158, w(40, 46), w(38, 42))
        self.k[HORN] = self.k.horn(w(302, 296), w(420, 412))

    def comma(self, x, top):
        """A comma that hangs clear of the foot of a letter."""
        w = self.w
        a = self.k[","]
        c = a.bounds
        kx, ky = w(.72, .68), w(.6, .585)
        return a.transform(kx, 0, 0, ky, x - (c[0] + c[2]) / 2 * kx, top - c[3] * ky)

    def cedilla(self):
        """The tail of ç."""
        w = self.w
        n = w(40, 58)
        return path((w(192, 186), 24), (w(236, 248), 24), (w(224, 232), w(-54, -46)),
                    (w(276, 290), w(-58, -50), w(303, 320), w(-82, -78), w(303, 320), w(-132, -134)),
                    (w(303, 320), w(-190, -194), w(267, 276), -224, w(196, 194), -224),
                    (w(170, 166), -224, w(144, 134), -220, w(121, 108), -211), (w(113, 99), -208, w(115, 102), -200),
                    (w(123, 112), w(-174, -160)), (w(125, 115), w(-166, -151), w(134, 124), w(-168, -154)),
                    (w(153, 146), w(-175, -162), w(173, 170), n - 224, w(194, 192), n - 224),
                    (w(237, 232), n - 224, w(255, 248), w(-168, -152), w(255, 248), w(-134, -132)),
                    (w(255, 248), w(-105, -108), w(238, 228), w(-94, -99), w(184, 178), w(-94, -99)),
                    (w(171, 163), w(-94, -99), w(174, 166), w(-81, -85)))

    def ogonek(self, x):
        """Leaves the foot of a letter at x, falls to the left and opens to the right."""
        p = self.w(
            ((-36, 16), (-72, -36, -98, -78, -98, -126), (-98, -190, -60, -224, 2, -224),
             (32, -224, 54, -219, 74, -209),
             (64, -164), (48, -172, 32, -176, 14, -176), (-24, -176, -44, -160, -44, -124),
             (-44, -80, -10, -34, 26, 16)),
            ((-50, 18), (-88, -34, -114, -78, -114, -126), (-114, -194, -72, -228, -2, -228),
             (30, -228, 58, -222, 80, -211),
             (68, -152), (52, -160, 34, -165, 18, -165), (-20, -165, -38, -152, -38, -120),
             (-38, -80, -4, -34, 36, 18)))
        return path(*(tuple(c + x if i % 2 == 0 else c for i, c in enumerate(q)) for q in p))

    def tick(self, x, y):
        """The caron of ď ľ Ľ and ť, a falling stroke beside the stem."""
        w = self.w
        a, b = w(29, 40), w(27, 36)
        return path((x - a, y), (x - a + 8, y - 178), (x - a + 8 + b, y - 178), (x + a, y))

    def small(self, mark, x0, y0, x1, y1, s):
        """A mark in a box, at the weight s, where two or more must share the room."""
        x, d = (x0 + x1) / 2, (x1 - x0) / 2
        if mark in (CIRC, CARON):
            y, b = (y0 + s * .36, y1 - s * .62) if mark == CIRC else (y1 - s * .36, y0 + s * .62)
            return zigzag((x0 + s * .36, y), (x, b), (x1 - s * .36, y), weight=s)
        if mark == BREVE:
            return raw((x0 + s / 2, y1, "d"), (.62, .74), (x, y0 + s / 2, "r"), (.74, .62), (x1 - s / 2, y1, "u"),
                       v=s, h=s)
        if mark in (ACUTE, GRAVE):
            t = min(s * 1.3, d * 1.05)
            one = poly((x0, y0), (x1 - t * 1.12, y1), (x1, y1), (x0 + t * .92, y0), r=0)
            return one if mark == ACUTE else flip(one, x)
        if mark == TILDE:
            return wave(x0, y0 + 4, x1 - x0, y1 - y0 - 8, s * min(1, (x1 - x0) / 190))
        if mark == HOOK:
            return question(x0, y0, x1, y1, s, s * .92)
        if mark == MACRON:
            return bar((y0 + y1) / 2, x0, x1, min(s, y1 - y0))
        if mark == DOTS:
            r = min((y1 - y0) / 2, s * .82, d * .46)
            return join(dot(x0 + r, (y0 + y1) / 2, r), dot(x1 - r, (y0 + y1) / 2, r))
        return fit(self.lc[mark], x0, y0, x1, y1)

    def stacks(self):
        """The two marks of Vietnamese and of Pinyin ü, each pair in one drawing."""
        for cap in (False, True):
            for first in (CIRC, BREVE):
                for second in (ACUTE, GRAVE, HOOK, TILDE):
                    self.k[stack(first, second, cap)] = self.vietnamese(first, second, cap)
            for second in CLIMBING[DOTS]:
                self.k[stack(DOTS, second, cap)] = self.pinyin(second, cap)

    def vietnamese(self, first, second, cap):
        """Side by side over capitals, but for the tilde; over lowercase the tone climbs."""
        w, small = self.w, self.small
        if cap:
            s = w(48, 58)
            if second == TILDE:
                # A tilde needs the whole width to lie as a wave, so this pair climbs.
                low = (96, 750, 334, 862) if first == CIRC else (100, 752, 330, 856)
                return join(small(first, *low, w(46, 56)), small(TILDE, 62, 888, 368, 1010, w(48, 58)))
            a, b = (6, 780, 210, 918), ((300, 776, 416, 948) if second == HOOK else (312, 780, 412, 954))
            if second == GRAVE:
                a, b = ((430 - q[2], q[1], 430 - q[0], q[3]) for q in (a, b))
            if first == BREVE:
                a = a[0] + 6, a[1] + 4, a[2] - 6, a[3]
            return join(small(first, *a, s), small(second, *b, s))
        s = w(50, 64)
        if first == BREVE:
            low = small(first, 88, 572, 342, 694, s)
            high = (92, 768, 338, 890) if second == TILDE else (156, 756, 288, 944)
            return join(low, small(second, *high, s))
        if second == TILDE:
            return join(small(first, 72, 566, 358, 710, s), small(second, 88, 786, 342, 906, s))
        a = small(first, 34, 566, 304, 712, s)
        b = small(second, *((258, 758, 386, 946) if second != HOOK else (268, 752, 398, 946)), s)
        return join(flip(a), small(second, 44, 758, 172, 946, s)) if second == GRAVE else join(a, b)

    def pinyin(self, second, cap):
        """The tone goes over the dots, which keep the size and the places of those of Ü and ü."""
        w, small, x = self.w, self.small, 215
        if cap:
            box = {MACRON: (x - 122, 940, x + 122, 992), CARON: (x - 108, w(872, 878), x + 108, 1010)}.get(second,
                (x - 64, w(880, 890), x + 64, 1010))
            return join(shift(self.cap[DOTS], 0, w(-36, -46)), small(second, *box, w(48, 58)))
        box = {MACRON: (x - 118, 768, x + 118, 830), CARON: (x - 122, 758, x + 122, 900)}.get(second,
            (x - 66, 752, x + 66, 942))
        return join(self.lc[DOTS], small(second, *box, w(50, 64)))


def special(k, f, marks):
    """Letters whose accent changes place or form."""
    w = f.w
    k["ı"] = portion(k["i"], lambda x, y, X, Y: Y < 550)
    k["dotlessj"] = portion(k["j"], lambda x, y, X, Y: Y < 550)
    k["tick"] = marks.tick(215, 724)
    x = w(284, 276)
    # The stem of ď moves in, so that the mark has its own place.
    bowl = flip(f.belly(430 - x + f.v / 2, 430 - w(26, 16)))
    k["dcaron.body"] = join(bowl, f.stem(x, 0, 714))
    k.compose("ď", "dcaron.body", ("tick", w(172, 176)))
    k.compose("ľ", "l", ("tick", w(76, 90)))
    k.compose("Ľ", "L", ("tick", w(26, 34)))
    k.compose("ť", "t", ("tick", w(72, 88), 34))
    k.compose("Ŀ", "L", ("·", w(66, 74)))
    k.compose("ŀ", "l", ("·", w(138, 144)))
    k.compose("ģ", "g", (TURNED, w(-12, -12)))
    # The tail of ỵ is cut short, so that the dot of ụ stands clear of it under the bowl.
    k["ỵ"] = join(f.cup(f.l, f.r - f.v), f.stem(f.R, 0, 500),
                  f.stroke((f.R, 10, "d"), (f.R, w(-70, -60), "d"), (.74, .76), (w(280, 286), f.LOW, "l"),
                           (w(236, 240), f.LOW, "l")),
                  shift(marks.under[BELOW], w(-82, -92), w(8, 10)))
    k.compose("i.dotbelow", "ı", BELOW)
    k["i.ogonek"] = join(k["ı"], shift(marks.ogonek(0), w(*OGONEKS["i"])))


def body_of(ch):
    """The letter under the accents, and the accents. The horn belongs to its letter."""
    base, *marks = unicodedata.normalize("NFD", ch)
    if HORN in marks:
        base = unicodedata.normalize("NFC", base + HORN)
        marks.remove(HORN)
    return base, marks


def compose(k, ch, marks):
    w = k.w
    base, found = body_of(ch)
    top = [m for m in found if m in marks.lc]
    low = [m for m in found if m not in top]
    cap = base.isupper() or base in "hkld"
    letter = DOTLESS.get(base, base) if top else base
    dx = w(*FOOT.get(base, (0, 0)))
    parts = []
    # A hook that joins its letter makes a new outline; every other mark is a component.
    if CEDILLA in low and base not in "GKLNRklnr":
        k[ch] = join(k[letter], shift(k[CEDILLA], dx))
        return
    if OGONEK in low:
        k[ch] = join(k[letter], shift(k[OGONEK], w(*OGONEKS[base]) - 215))
        return
    if low:
        parts.append((COMMA if low[0] == CEDILLA else low[0], dx))
    if len(top) == 2:
        parts.append((stack(*top, cap), w(*CROWN.get(base, (0, 0)))))
    elif top:
        parts.append((name(top[0], "cap") if cap else top[0], w(*CROWN.get(base, (0, 0)))))
    k.compose(ch, letter, *parts)
