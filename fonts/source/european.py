"""The letters of the other European languages in the Latin script, in all four masters.

Each mark is drawn once upright, light and strong. The masters take their own weight between
the two, and an italic leans it. Positions are measured on the upright letter: across at half
the x-height, where a lean leaves them alone."""
from math import ceil, floor, inf
from unicodedata import normalize

from pathops import PathVerb

from drawing import art, blend, box, cut, oval, p, put, shift

LETTERS = ('ĀāĂăĄąĆćĈĉĊċČčĎďĐđÐðĒēĔĕĖėĘęĚěƏəĜĝĞğĠġĢģĤĥĦħĨĩĪīĬĭĮįİıĲĳĴĵĶķĹĺĻļĽľĿŀŁłŃńŅņŇňŊŋŌōŎŏŐő'
           'ŔŕŖŗŘřŚśŜŝŞşŠšȘșẞŢţŤťŦŧȚțÞþŨũŪūŬŭŮůŰűŲųŴŵẀẁẂẃẄẅÝýŶŷỲỳŹźŻżŽž')
HALF = 265   # half the x-height

# (light, strong) for each mark. The strong numbers go with the `bold` master.
MACRON = ((-150, 642, 150, 706), (-168, 636, 168, 736))
BREVE = (
    ((-154, 752), (-148, 660, -88, 600, 0, 600), (88, 600, 148, 660, 154, 752),
     (86, 752), (80, 698, 48, 666, 0, 666), (-48, 666, -80, 698, -86, 752)),
    ((-176, 764), (-170, 660, -102, 598, 0, 598), (102, 598, 170, 660, 176, 764),
     (66, 764), (60, 718, 36, 694, 0, 694), (-36, 694, -60, 718, -66, 764)))
DOUBLE_ACUTE = (
    ((-152, 598), (-74, 753), (26, 753), (-78, 598)),
    ((-190, 604), (-108, 762), (26, 762), (-88, 604)))
APART = (150, 176)
OGONEK = (
    ((-54, 1), (40, 1), (40, 0), (-4, -28, -40, -62, -40, -98), (-40, -130, -20, -148, 12, -148),
     (32, -148, 50, -142, 66, -132), (82, -188), (58, -202, 28, -210, -6, -210),
     (-72, -210, -112, -172, -112, -114), (-112, -64, -90, -30, -54, 1)),
    ((-82, 1), (54, 1), (54, 0), (8, -26, -22, -56, -22, -88), (-22, -116, -4, -130, 22, -130),
     (42, -130, 60, -125, 76, -116), (94, -196), (66, -212, 30, -222, -10, -222),
     (-94, -222, -140, -178, -140, -110), (-140, -62, -118, -28, -82, 1)))
DOT = (57, 74)
ETH = (
    (624, ((182, 752), (218, 816), (438, 746, 578, 574, 578, 296), (578, 104, 474, -12, 312, -12),
           (152, -12, 46, 86, 46, 234), (46, 376, 142, 470, 286, 470), (360, 470, 422, 444, 462, 398),
           (426, 566, 330, 690, 182, 752)),
     ((144, 230), (144, 328, 208, 396, 310, 396), (412, 396, 480, 334, 480, 236),
      (480, 130, 414, 64, 312, 64), (210, 64, 144, 128, 144, 230)),
     ((196, 588), (166, 642), (466, 800), (496, 746))),
    (650, ((168, 736), (218, 824), (462, 752, 612, 574, 612, 296), (612, 100, 496, -12, 322, -12),
           (152, -12, 38, 90, 38, 238), (38, 388, 138, 484, 290, 484), (360, 484, 412, 466, 450, 432),
           (416, 566, 322, 676, 168, 736)),
     ((178, 234), (178, 322, 232, 380, 322, 380), (412, 380, 470, 326, 470, 240),
      (470, 148, 414, 92, 324, 92), (234, 92, 178, 146, 178, 234)),
     ((194, 566), (152, 644), (482, 816), (524, 738))))
SHARP_S = (
    (686, ((84, 0), (84, 452), (84, 628, 188, 728, 364, 728), (450, 728, 536, 702, 606, 654), (606, 618),
           (404, 430), (550, 414, 638, 334, 638, 210), (638, 74, 536, -12, 386, -12),
           (340, -12, 298, -5, 264, 8), (278, 82), (308, 70, 342, 64, 376, 64),
           (474, 64, 536, 118, 536, 206), (536, 304, 456, 364, 296, 368), (296, 424),
           (492, 616), (450, 642, 406, 654, 360, 654), (246, 654, 181, 580, 181, 450), (181, 0))),
    (724, ((73, 0), (73, 446), (73, 626, 186, 728, 380, 728), (478, 728, 572, 700, 646, 650), (646, 604),
           (464, 440), (596, 416, 682, 336, 682, 212), (682, 72, 566, -12, 402, -12),
           (354, -12, 308, -5, 272, 8), (292, 110), (322, 98, 354, 92, 388, 92),
           (476, 92, 528, 136, 528, 208), (528, 296, 452, 348, 300, 352), (300, 428),
           (474, 594), (438, 614, 404, 624, 366, 624), (270, 624, 222, 562, 222, 444), (222, 0))))
SCHWA = (
    (754, ((54, 398), (598, 398), (586, 560, 498, 652, 346, 652), (252, 652, 170, 628, 98, 584), (64, 648),
           (140, 700, 240, 728, 358, 728), (572, 728, 700, 588, 700, 362), (700, 128, 572, -12, 376, -12),
           (172, -12, 54, 108, 54, 340)),
     ((152, 328), (152, 158, 236, 62, 376, 62), (512, 62, 594, 160, 600, 328))),
    (772, ((44, 420), (572, 420), (556, 548, 478, 616, 346, 616), (256, 616, 174, 592, 104, 548), (54, 640),
           (136, 698, 242, 728, 366, 728), (594, 728, 728, 590, 728, 362), (728, 126, 594, -12, 382, -12),
           (168, -12, 44, 108, 44, 340)),
     ((184, 322), (190, 172, 262, 90, 382, 90), (500, 90, 572, 174, 580, 322))))

ABOVE = {
    '\u0301': 'ĆćŃńŔŕŚśŹźÝýẂẃĹĺ', '\u0300': 'ẀẁỲỳ', '\u0302': 'ĈĉĜĝĤĥĴĵŜŝŴŵŶŷ', '\u0303': 'ĨĩŨũ',
    '\u0304': 'ĀāĒēĪīŌōŪū', '\u0306': 'ĂăĔĕĞğĬĭŎŏŬŭ', '\u0307': 'ĊċĖėĠġİŻż', '\u0308': 'Ẅẅ',
    '\u030a': 'Ůů', '\u030b': 'ŐőŰű', '\u030c': 'ČčĎĚěŇňŘřŠšŤŽž'}
TALL = 'hl'


def european(weight, lean, acute, grave, hat, tilde, ring, cedilla, dotless, centres, middle, cap, low, ring_cap, dots):
    """`weight` runs from 0, light, to 1, strong. `centres` holds the seats of the first accents.
    `middle` is the height of the middle of a mark, about which it leans. `cap` is the scale and
    rise of a mark over a capital, `low` its rise over a small letter."""
    def take(pair):
        return blend(*pair, weight)

    def slope(y):
        return lean * (y - HALF)

    def slant(points, about=HALF):
        return tuple(tuple(v + lean * (s[i + 1] - about) if i % 2 == 0 else v for i, v in enumerate(s)) for s in points)

    def drawing(points, x=0, about=HALF):
        return shift(p(*slant(points, about)), x)

    def bar(left, b, right, t):
        return drawing(((left, b), (left, t), (right, t), (right, b)))

    def bounds(g):
        return g.transform(1, 0, -lean, 1, lean * HALF, 0).bounds

    def seat(g, x, y, s=1):
        """g at s times its size, raised by y, with its middle at x."""
        a, _, b, _ = bounds(g)
        return shift(g, x - s * (a + b) / 2 + lean * (y - HALF + s * HALF), y, s, s)

    stem = take((96, 140))
    capital = take((97, 149))
    left = {c: bounds(art[c][1])[0] for c in 'lhLDHN'}
    right = {c: bounds(art[c][1])[2] for c in 'nNLHJ'}
    # The dot of j gives way to other marks.
    j = art['j'][0], cut(art['j'][1], box(-300, 585, 700, 1000))
    j_right = bounds(j[1])[2]

    def centre(c):
        if c in centres:
            return centres[c]
        if c in 'lhL':
            return left[c] + (capital if c == 'L' else stem) / 2
        if c == 'j':
            return j_right - stem / 2
        if c == 'J':
            return right['J'] - capital / 2
        a, _, b, _ = bounds(art[c][1])
        return (a + b) / 2 + {'C': 14, 'G': 14, 'D': -14, 'R': -20, 'c': 6, 'r': 8}.get(c, 0)

    size = take(DOT)
    dot = oval(-size, -size, size, size, .57)
    small = take((50, 65))
    pair_dot = oval(-small, -small, small, small, .57)
    x0, y0, x1, y1 = take(MACRON)
    marks = {
        '\u0301': acute, '\u0300': grave, '\u0302': hat, '\u0303': tilde, '\u030a': ring,
        '\u0304': drawing(((x0, y0), (x0, y1), (x1, y1), (x1, y0)), 0, (y0 + y1) / 2),
        '\u0306': drawing(take(BREVE), 0, middle),
        # A caron is the hat turned half round.
        '\u030c': shift(hat, 0, 2 * middle, -1, -1)}
    twin = drawing(take(DOUBLE_ACUTE), 0, middle)

    def over(c, base):
        """How far the mark above `base` moves, and how tall it stays."""
        if base in TALL:
            return .64, 472
        return cap if base.isupper() else (1, low)

    for mark, letters in ABOVE.items():
        for c in letters:
            base = normalize('NFD', c)[0]
            w, g = {'i': dotless, 'j': j}.get(base, art[base])
            x = centre(base) + ((dotless[0] - art['i'][0]) / 2 if base == 'i' else 0)
            if mark in '\u0307\u0308':
                y = dots[base.isupper()]
                at = x + slope(y)
                if mark == '\u0307':
                    put(c, w, g, shift(dot, at, y))
                else:
                    span = take((106, 112))
                    put(c, w, g, shift(pair_dot, at - span, y), shift(pair_dot, at + span, y))
                continue
            high, rise = over(c, base)
            wide = .81 if base in 'ij' else .9 if base == 'I' or base in TALL else 1
            if mark == '\u030a' and base.isupper():
                high, rise = ring_cap
            at = x + slope(middle * high + rise)
            if mark == '\u030b':
                apart = take(APART)
                put(c, w, g, shift(twin, at, rise, 1, high), shift(twin, at + apart, rise, 1, high))
            else:
                put(c, w, g, shift(marks[mark], at, rise, wide, high))

    # Below the line. The hook leaves the last stroke; the comma hangs clear of the letter.
    def hook(start=None):
        """An ogonek whose outer curve starts at `start`."""
        first, *rest, last = take(OGONEK)
        x = first[0] if start is None else start
        return drawing(((x, first[1]), *rest, (*last[:4], x, last[5])), 0, 0)

    corner = take((40, 54))
    foot_end = corner + (28 if lean else 0)     # the feet of the italic run on to the right
    for c, back in {'ą': foot_end, 'ę': take((185, 195)), 'į': foot_end, 'ų': foot_end,
                    'Ą': corner, 'Ę': corner, 'Į': None, 'Ų': None}.items():
        base = normalize('NFD', c)[0]
        w, g = art[base]
        foot = cut(g, box(-400, 40, 1400, 1200))
        a, _, b, _ = bounds(foot)
        line = cut(cut(g, box(-400, 2, 1400, 1200)), box(-400, -400, 1400, 0)).contours
        foot_left = max((part.bounds for part in line), key=lambda part: part[2])[0] + lean * HALF
        x = (a + b) / 2 + take((20, 26)) if back is None else b - back
        put(c, w, g, shift(hook(None if c in 'ęĘĮŲ' else foot_left - x), x + slope(0), 0))
    for c, x in ('Ş', 0), ('ş', 0), ('Ţ', 0), ('ţ', 0):
        base = normalize('NFD', c)[0]
        w, g = art[base]
        put(c, w, g, shift(cedilla, centre(base) + slope(0) + (take((18, 16)) if base == 't' else 0)))
    comma = art[','][1]
    top = bounds(comma)[3]
    s = take((.84, .8))
    under = -58 - s * top
    for c in 'ĢĶķĻļŅņŖŗȘșȚț':
        base = normalize('NFD', c)[0]
        w, g = art[base]
        a, _, b, _ = bounds(g)
        x = {'l': left['l'] + stem * .75, 'r': left['l'] + stem / 2}.get(base, (a + b) / 2)
        put(c, w, g, seat(comma, x, under, s))
    w, g = art['g']
    turned = shift(comma, 0, 0, -1, -1)
    put('ģ', w, g, seat(turned, centre('g'), 604 + s * top, s))

    # d, l, t and L take an apostrophe for their caron.
    tick = art['’'][1]
    a, _, b, _ = bounds(tick)
    half = .8 * (b - a) / 2
    crown = .8 * bounds(tick)[3]
    gap = take((48, 44))
    edge = bounds(cut(art['d'][1], box(-400, -400, 1400, 700)))[2]
    w, g = art['d']
    put('ď', w + max(0, edge + gap + 2 * half + 4 - w), g, seat(tick, edge + gap + half, 808 - crown, .8))
    edge = left['l'] + stem
    w, g = art['l']
    put('ľ', w + take((46, 50)), g, seat(tick, edge + gap + half, 808 - crown, .8))
    w, g = art['t']
    edge = bounds(cut(g, box(-400, -400, 1400, 600)))[2]
    # The one of t is shorter, to stay clear of the bar.
    put('ť', w + 14, g, seat(tick, edge + gap * .8 + .84 * half, 816 - .84 * crown, .67))
    w, g = art['L']
    put('Ľ', w, g, seat(tick, left['L'] + capital + take((66, 60)) + half, 716 - crown, .8))

    # Bars and strokes across a stem.
    thin, heavy = take((66, 92)), take((70, 98))
    w, g = art['d']
    edge = bounds(cut(g, box(-400, -400, 1400, 700)))[2]
    put('đ', w, g, bar(edge - stem - take((112, 104)), 632, edge + take((62, 50)), 632 + thin))
    w, g = art['h']
    put('ħ', w, g, bar(left['h'] - take((64, 54)), 632, left['h'] + stem + take((112, 104)), 632 + thin))
    w, g = art['D']
    for c in 'ÐĐ':
        put(c, w + 12, shift(g, 12), bar(left['D'] - take((66, 60)), 322, left['D'] + capital + take((150, 142)), 322 + heavy))
    w, g = art['H']
    put('Ħ', w, g, bar(left['H'] - take((68, 60)), 528, right['H'] + take((68, 60)), 528 + thin))
    w, g = art['T']
    put('Ŧ', w, g, bar(centre('T') - take((166, 176)), 308, centre('T') + take((166, 176)), 308 + heavy))
    w, g = art['t']
    a, _, b, _ = bounds(g)
    put('ŧ', w, g, bar(a + 4, 262, b - take((42, 36)), 262 + take((60, 84))))
    rise, reach, tall = take((56, 62)), take((66, 58)), take((76, 106))
    x, y = left['l'] + stem / 2, 404
    out = stem / 2 + reach
    w, g = art['l']
    room = take((12, 26))
    put('ł', w + room, shift(g, room), shift(drawing(
        ((x - out, y - rise - tall / 2), (x - out, y - rise + tall / 2),
         (x + out, y + rise + tall / 2), (x + out, y + rise - tall / 2))), room))
    x, y = left['L'] + capital / 2, take((372, 376))
    out, aside = capital / 2 + reach + 8, take((64, 58))
    w, g = art['L']
    put('Ł', w + 14, shift(g, 14), shift(drawing(
        ((x - out, y - rise - tall / 2), (x - out, y - rise + tall / 2),
         (x + out + aside, y + rise * 1.55 + tall / 2), (x + out + aside, y + rise * 1.55 - tall / 2))), 14))

    middle_dot = art['·'][1]
    w, g = art['L']
    put('Ŀ', w, g, seat(middle_dot, left['L'] + capital + take((150, 160)), 92))
    w, g = art['l']
    put('ŀ', w + take((110, 130)), g, seat(middle_dot, w + take((40, 50)), 120))

    # Eng ends in the hook of j. The hook is a hair narrower than the stem, so that every
    # weight joins them at the same points.
    def upright(g, y, x=-400):
        """The sides of what stands right of x between y and y + 20."""
        below, above = box(-600, -600, 1600, y), box(-600, y + 20, 1600, 1200)
        a, _, b, _ = bounds(cut(cut(cut(g, below), above), box(-600, y - 60, x + slope(y), y + 80)))
        return a, b

    tail = cut(j[1], box(-300, 60, 700, 1000))
    a, b = upright(j[1], 100)
    for c, base, y in ('ŋ', 'n', 200), ('Ŋ', 'N', 450):
        w, g = art[base]
        l, r = upright(g, y, right[base] - 1.3 * capital)
        if c == 'Ŋ':     # the diagonal runs on into the hook
            points = [(x - slope(y), y) for x, y in (part[-1] for _, part in g.segments if part)]
            i = sorted((x, i) for i, (x, y) in enumerate(points) if y == 0)[-2][1]
            foot, (head, high) = points[i][0], max(points[i - 1], points[i + 1], key=lambda point: point[1])
            points[i] = l + 10, .7 * (l + 10 - foot) * high / (head - foot)
            g = drawing(points)
        g = cut(g, drawing(((l + 20, -60), (l + 20, 58), (r + 60, 58), (r + 60, -60))))
        wide = (r - l - .6) / (b - a)
        bent = lean * (1 - wide)     # keeps the slant as the width changes
        put(c, w, g, tail.transform(wide, 0, bent, 1, r - .3 - wide * b - bent * HALF, 0))

    put('ı', *dotless)
    (w, g), (v, h) = art['i'], art['j']
    put('ĳ', w + v, g, shift(h, w))
    (w, g), (v, h) = art['I'], art['J']
    put('Ĳ', w + v, g, shift(h, w))
    # The stem of thorn also fills the notch at the head of p.
    w, g = art['p']
    a, b = upright(g, 100 - 260)
    put('þ', w, g, bar(a + .3, 380, b - .3, 808))
    w, g = art['P']
    a = bounds(g)[0]
    lowered = shift(cut(g, box(-400, -400, 1400, take((150, 160)))), -lean * 132, -132)
    put('Þ', w, lowered, bar(a - .3, 0, a + capital + .3, 716))

    narrow = .97 if lean else 1
    w, body, eye, stroke = take(ETH)
    put('ð', w * narrow, shift(cut(drawing(body), drawing(eye)), 0, 0, narrow), shift(drawing(stroke), 0, 0, narrow))
    w, s = take(SHARP_S)
    put('ẞ', w * narrow, shift(drawing(s), 0, 0, narrow))
    w, body, eye = take(SCHWA)
    put('Ə', w * narrow, shift(cut(drawing(body), drawing(eye)), 0, 0, narrow))
    w, g = art['e']
    put('ə', w, shift(g, w, 530 if weight < .5 else take((530, 540)), -1, -1))


# Kerning. Some of these letters do not decompose into the letter that they are shaped like.
HEADS = dict(zip('łŀđħŧıŋðþəŁĿĐÐĦŦŊÞẞƏĳĲ', 'lldhtinobcLLDDHTNDDOiI'))
TAILS = dict(zip('łŀđħŧıŋðþəŁĿĐÐĦŦŊÞẞƏĳĲ', 'lldhtinopoLLDDHTNDBOjJ'))
STEP = 10


def sides(g):
    """The left and right edge of g in each band of STEP units of height."""
    left, right = {}, {}

    def line(a, b):
        (x, y), (u, v) = sorted((a, b), key=lambda point: point[1])
        for band in range(floor(y / STEP), floor(v / STEP) + 1):
            low, high = max(y, band * STEP), min(v, (band + 1) * STEP)
            ends = [x + (u - x) * (h - y) / (v - y) for h in (low, high)] if v != y else (x, u)
            left[band] = min(left.get(band, inf), *ends)
            right[band] = max(right.get(band, -inf), *ends)

    for verb, points in g:
        if verb == PathVerb.MOVE:
            here = start = points[0]
            continue
        curve = (here, *(points or (start,)))
        for i in range(1, 9):
            row, t = curve, i / 8
            while len(row) > 1:
                row = [(a + (c - a) * t, b + (d - b) * t) for (a, b), (c, d) in zip(row, row[1:])]
            line(here, row[0])
            here = row[0]
    return left, right


def give_room(k, art, new, clear=26):
    """Widen the kerning `k` where one of the letters `new` is closer than `clear` to a neighbour. `art`
    holds the width and outline of every letter."""
    edges = {c: (w, *sides(g)) for c, (w, g) in art.items()}

    def gap(a, b):
        w, _, right = edges[a]
        left = edges[b][1]
        return min((w - right[y] + left[y + d] for y in right for d in range(-4, 5) if y + d in left), default=inf)

    for a in edges:
        for b in edges:
            if a in new or b in new:
                need = clear - gap(a, b)
                if need > k.get((a, b), 0):
                    k[a, b] = ceil(need)
