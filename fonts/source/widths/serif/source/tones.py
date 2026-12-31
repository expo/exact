"""Vietnamese and Pinyin tiers, and the free combining marks through U+0328."""
from unicodedata import normalize
from outline import line as P, parts, shift, flip, rect, oval, turn
from penhand import still
from repertoire import trim

GRAVE, ACUTE, HAT, TILDE, BAR = '\u0300\u0301\u0302\u0303\u0304'
BREVE, DOT, DIA, HOOK, RING, DOUBLE, CARON = '\u0306\u0307\u0308\u0309\u030a\u030b\u030c'
HORN, LOW, COMMA, CEDILLA, OGONEK = '\u031b\u0323\u0326\u0327\u0328'
HIGH = ''.join(map(chr, range(0x300, 0x315)))
SIDE = '\u0315\u031a'
ATTACHED = '\u0321\u0322' + CEDILLA
LOWER = '\u0316\u0317\u0318\u0319\u031c\u031d\u031e\u031f\u0320\u0324\u0325'
BELOW = LOW + COMMA + ATTACHED + OGONEK + LOWER
PLAIN = {c: c + '.plain' for c in 'ijįị'}
VIET = ''.join(chr(i) for i in range(0x1EA0, 0x1EFA) if chr(i) not in 'Ỳỳ')
ADDED = 'ǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹḾḿṢṣӢӣӮӯ'


def fit(p, y, h, sx=1, x=0):
    _, low, _, high = p.bounds
    sy = h / (high - low)
    return flip(p, sx, sy, x, y - sy * low)


def pen(d, p, y, amount=.44):
    return still(p, y, amount) if d.italic else p


def accents(d):
    v, m = d.v, d.model
    ms = {k: shift(seq[0], 0, -517) for k, seq in m.marks.items()}
    hook = v(P((-69, 152), (-65, 193, -37, 233, 4, 233),
               (52, 233, 79, 206, 79, 165), (79, 121, 21, 98, 8, 49),
               (-19, 49), (-19, 101, 23, 127, 23, 165),
               (23, 184, 11, 197, -7, 197), (-28, 197, -43, 182, -47, 143)),
             P((-83, 158), (-79, 209, -43, 242, 7, 242),
               (66, 242, 94, 213, 94, 167), (94, 115, 27, 99, 10, 43),
               (-28, 43), (-28, 100, 16, 122, 16, 164),
               (16, 185, 7, 195, -13, 195), (-35, 195, -48, 179, -55, 144)))
    ms[HOOK] = pen(d, hook, 140)
    for k, path in ms.items():
        d.mark(k, path)
    radius = v(50, 63)
    d.mark(LOW, pen(d, oval(-radius, -126 - radius, radius, -125 + radius), -126, .72))
    comma = list(d.paths['ș'].contours)[-1]
    l, _, r, _ = comma.bounds
    d.mark(COMMA, shift(comma, -(l + r)/2))
    d.mark(CEDILLA, shift(list(d.paths['ç'].contours)[-1], -v(175, 190)))
    d.mark(OGONEK, shift(list(d.paths['ę'].contours)[-1], -v(260, 277) + 33*d.italic))
    d.mark('caron.narrow', flip(ms[CARON], .77, 1))
    further(d, ms)
    tiers(d, ms)

    for b, body in [('i', m.dotless_i), ('j', m.dotless_j),
                    ('į', trim(d.paths['į'], rect(-50, 552, 420, 811)))]:
        d.add(PLAIN[b], d.raw[b], body, like=b)
    assemble(d)


def further(d, ms):
    v, mark = d.v, d.mark
    t = v(43, 56)
    mark('\u0305', rect(-207, 103, 207, 103 + t))
    stroke = rect(-t/2, 56, t/2, 228)
    mark('\u030d', stroke)
    mark('\u030e', parts(shift(stroke, -51), shift(stroke, 51)))
    a = v(63, 74)
    mark('\u030f', parts(flip(ms[GRAVE], .84, 1, -a + 13),
                         flip(ms[GRAVE], .84, 1, a + 13)))
    r = v(36, 44)
    mark('\u0310', parts(fit(ms[BREVE], 39, 99),
                         pen(d, oval(-r, 189 - r, r, 189 + r), 189, .72)))
    mark('\u0311', flip(ms[BREVE], 1, -1, 0, 275))
    comma = d.paths[COMMA]
    mark('\u0312', flip(comma, -1, -1))
    mark('\u0313', shift(comma, 0, 286))
    mark('\u0314', flip(comma, -1, 1, 0, 286))
    mark('\u0315', shift(comma, 91, 317))
    mark('\u0316', fit(ms[GRAVE], -226, 175, .9))
    mark('\u0317', fit(ms[ACUTE], -226, 175, .9))
    tack = parts(rect(-82, -137 - t/2, 84, -137 + t/2), rect(84 - t, -224, 84, -50))
    mark('\u0318', tack)
    mark('\u0319', flip(tack, -1, 1))
    mark('\u031a', parts(rect(48, 206, 171, 206 + t), rect(171 - t, 122, 171, 215)))
    half = trim(fit(ms[RING], -230, 178), rect(0, -265, 172, 1))
    mark('\u031c', shift(half, 34))
    mark('\u031d', turn(tack, -90, 0, -137))
    mark('\u031e', turn(tack, 90, 0, -137))
    minus = rect(-98, -137 - t/2, 98, -137 + t/2)
    mark('\u031f', parts(minus, rect(-t/2, -235, t/2, -39)))
    mark('\u0320', minus)
    mark('\u0321', P((-38, 12), (t, 12), (t, -108),
                     (t, -159, t + 14, -184, 79, -184),
                     (104, -184, 108, -172, 108, -158),
                     (108, -132, 89, -129, 89, -103),
                     (89, -82, 102, -68, 119, -68),
                     (142, -68, 158, -91, 158, -119),
                     (158, -179, 126, -223, 70, -223),
                     (1, -223, -38, -184, -38, -109)))
    mark('\u0322', P((-37, 11), (t, 11), (t, -63),
                     (t, -160, 88, -184, 153, -196), (149, -225),
                     (31, -225, -37, -174, -37, -54)))
    mark('\u0324', fit(ms[DIA], -v(170, 187), v(89, 114)))
    mark('\u0325', fit(ms[RING], -232, 177, .96))


def pair_name(a, b, upper):
    return 'tone%04X.%04X.%s' % (ord(a), ord(b), 'cap' if upper else 'lc')


def tiers(d, ms):
    """Two marks over one letter. Over a capital the first starts 35 units above
    it and the second ends 304 above it, so both keep their weight and some
    white between them. Tones beside a circumflex step up past its apex.
    """
    v = d.v
    for upper in (False, True):
        def pair(a, b, *shapes):
            d.mark(pair_name(a, b, upper), parts(*shapes))

        def tone(k, y, h, sx, x=0):
            return fit(ms[k], y, h, sx, -x if k == GRAVE else x)

        w = v(110, 124)
        roof = P((-w, 50), (-18, 140), (18, 140), (w, 50),
                 (w - v(21, 29), 27), (0, v(94, 80)), (v(21, 29) - w, 27))
        roof = pen(d, roof, 83)
        hat = roof if upper else fit(ms[HAT], 42, 162, .92)
        for k, x in ((ACUTE, v(126, 142)), (GRAVE, v(126, 142)), (HOOK, v(118, 134))):
            y = v(138, 142) if upper else v(180, 184)
            pair(HAT, k, hat, tone(k, y, v(144, 148) if upper else 164, .80, x + (0 if upper else 4)))

        w = v(113, 126)
        low, high = v(37, 34), v(84, 94)
        t = v(23, 33)
        cup = P((-w, 135), (-w + t, 143), (-65, high + 11, -38, high, 0, high),
                (38, high, 65, high + 11, w - t, 143), (w, 135),
                (w - 11, 72, 64, low, 0, low), (-64, low, 11 - w, 72, -w, 135))
        cup = pen(d, cup, 81)
        wave = fit(ms[TILDE], v(200, 198) if upper else 246, v(98, 104) if upper else 120)
        pair(HAT, TILDE, roof if upper else fit(ms[HAT], 42, 150, .94), wave)
        breve = cup if upper else fit(ms[BREVE], 42, 140, .94)
        pair(BREVE, TILDE, breve, wave)
        for k in (ACUTE, GRAVE, HOOK):
            y, h = (v(148, 152), v(152, 148)) if upper else (v(204, 208), 164)
            pair(BREVE, k, breve, tone(k, y, h, .82))

        # The dots are scaled evenly, so they stay round.
        _, bottom, _, top = ms[DIA].bounds
        size = v(78, 94) if upper else v(88, 112)
        dots = fit(ms[DIA], 32 if upper else 62, size, size/(top - bottom))
        for k in (ACUTE, GRAVE, BAR, CARON):
            y = v(156, 166) if upper else v(204, 220)
            if k == BAR:
                y, h, sx = y + 14, v(44, 56), .82
            elif k == CARON:
                h, sx = v(116, 122) if upper else 146, .84
            else:
                h, sx = v(144, 138) if upper else 160, .88
            pair(DIA, k, dots, tone(k, y, h, sx))


def center(d, c):
    v = d.v
    root = normalize('NFD', c[0])[0]
    root = dict(zip('аеоіјсухАЕІОСҮ', 'aeoijcyxAEIOCY')).get(root, root)
    w = d.raw.get(root, d.raw[c])
    pos = {
        'a': v(213, 234) if d.italic else v(192, 211), 'e': v(195, 211) if d.italic else v(204, 218),
        'i': v(102, 115), 'j': v(115, 128) if d.italic else v(105, 119),
        'y': v(199, 224), 'u': v(216, 243), 'E': v(235, 251), 'C': v(296, 309),
        'A': v(273, 292), 'U': v(275, 294), 'G': v(307, 325), 'S': v(221, 237),
        'L': v(117, 131), 'J': v(169, 181) if d.italic else v(143, 156),
        'P': .44*w, 'R': .46*w, 'F': .46*w, 'K': .47*w,
        'h': .24*w, 'b': .24*w, 'k': .24*w, 'd': .77*w, 'f': .63*w, 'r': .47*w,
        'Г': .44*w, 'г': .48*w, 'ш': .49*w, 'ю': .59*w, 'Ɔ': .46*w,
        'ι': .41*w, 'σ': .46*w, 'α': .47*w, 'δ': .53*w, 'ƴ': .41*w,
    }.get(root, .5*w)
    if root.isupper() and d.italic and root in 'ECAGUSL':
        pos *= v(.993, .986)
    return round(pos)


def under(d, c):
    root = normalize('NFD', c[0])[0]
    w = d.raw.get(root, d.raw[c])
    return round(w * {
        'a': .44, 'e': .52, 'E': .47, 's': .49, 'S': .49, 'y': .76,
        'r': .34, 'f': .43, 'j': .26, 'q': .41, 'p': .56, 'F': .26, 'P': .25,
        'b': .51, 'k': .47, 'd': .49, 'C': .56, 'L': .52, 'u': .46, 'v': .48,
        'z': .48, 't': .53, 'x': .49, 'U': .49, 'ị': .49, 'i': .49,
    }.get(root, .50))


def assemble(d):
    for c in ADDED + VIET:
        base, *marks = normalize('NFD', c)
        root = base
        if HORN in marks:
            base = normalize('NFC', root + HORN)
            marks.remove(HORN)
        if LOW in marks:
            marks.remove(LOW)
            body = normalize('NFC', base + ''.join(marks))
            d.compose(c, body, LOW, under(d, root) + 22*(root == 'y'))
            continue
        if root == 'i':
            base = PLAIN[root]
        upper = root.isupper()
        mark = pair_name(*marks, upper) if len(marks) == 2 else marks[0]
        if c in 'Ǐǐ':
            mark = 'caron.narrow'
        x = center(d, root)
        if base in 'ƠơƯư':
            x -= d.v(18, 24)
        d.compose(c, base, mark, x, 706 if upper else 517)
    d.compose(PLAIN['ị'], PLAIN['i'], LOW, under(d, 'i'))
