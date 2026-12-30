"""Two marks on one letter: Pinyin and Vietnamese, placed as in the wide sibling.

Both tiers of a capital share the white above it. The lower mark is a flatter
relative of the single accent; the upper one rises a little over the line, so
that the two never touch. On x-height letters both keep their full rise."""
from letters import dot
from pen import Shape, fit

LOW, HIGH = 766, 1014    # both tiers over the capitals
TONES = '\u0301\u0300\u0309\u0303'


def name(first, tone, cap):
    return f'stack{ord(first):04X}.{ord(tone):04X}.{"cap" if cap else "lc"}'


def flat_roof(p, x, y):
    w = p.w
    a, b, arm = w(152, 170), w(40, 53), w(88, 112)
    h, inner = w(98, 106), w(46, 34)
    return Shape().poly(x-a, y, x-b, y+h, x+b, y+h, x+a, y, x+a-arm, y,
                        x, y+inner, x-a+arm, y)


def flat_cup(p, x, y):
    w = p.w
    a, b = w(166, 180), w(104, 102)
    h, bowl = w(104, 110), w(56, 69)
    return (Shape().M(x-a, y+h).L(x-b, y+h)
            .B(x-b+7, y+bowl+16, x-47, y+bowl, x, y+bowl)
            .B(x+47, y+bowl, x+b-7, y+bowl+16, x+b, y+h).L(x+a, y+h)
            .B(x+a-9, y+38, x+88, y, x, y).B(x-88, y, x-a+9, y+38, x-a, y+h))


def rising(p, x, y, top):
    """An acute that stands between its neighbours; x is the middle of its foot."""
    w = p.w
    a = w(34, 45)
    return Shape().poly(x-a, y, x+w(50, 40), top, x+w(140, 152), top, x+a, y)


def pinyin(g, p):
    w = p.w
    for cap, body in ((True, 'U'), (False, 'u')):
        r = w(44, 50) if cap else w(46, 54)
        x, y = (w(152, 146), LOW+12+r) if cap else (127, 676)
        dots = dot(x, y, r) + dot(500-x, y, r)
        for i, tone in enumerate(('\u0304', '\u0301', '\u030c', '\u0300')):
            if cap:
                low = w(898, 910)
                if i == 0:
                    mark = Shape().box(w(112, 100), w(916, 922), w(388, 400), w(980, 1010))
                elif i == 2:
                    a, b, c = w(134, 150), w(67, 54), w(22, 31)
                    mark = Shape().poly(250-a, HIGH, 250-b, HIGH, 250, w(956, 966), 250+b, HIGH,
                                        250+a, HIGH, 250+c, low, 250-c, low)
                else:
                    mark = rising(p, w(238, 240), low, HIGH)
                    if i == 3:
                        mark = mark.flip(500)
            elif i == 2:
                mark = fit(g[tone], 104, 789, 396, 956)
            elif i == 0:
                mark = Shape().box(99, 795, 401, 795+w(69, 89))
            else:
                mark = fit(g[tone], 145, 786, 355, 957)
            key = f'py{ord(tone):04X}.{"cap" if cap else "lc"}'
            g[key] = dots + mark
            g[chr(0x1d5+2*i+(not cap))] = (body, key)


def over_capital(g, p, roof, tone):
    """Slanted tones and the hook stand on the open shoulder of a circumflex.
    The tilde, and every tone of a breve, has a tier of its own."""
    w = p.w
    if tone == '\u0303':
        mark = flat_roof(p, 250, LOW) if roof else flat_cup(p, 250, LOW)
        return mark, fit(g[tone], w(84, 74), w(908, 914), w(416, 426), HIGH)
    if not roof:
        mark = flat_cup(p, 250, LOW)
        if tone == '\u0309':
            return mark, fit(g[tone], w(164, 154), w(868, 876), w(334, 344), HIGH)
        return mark, rising(p, w(230, 228), w(878, 892), HIGH)
    mark = flat_roof(p, w(186, 180), LOW+8)
    if tone == '\u0309':
        return mark, fit(g[tone], w(306, 306), w(842, 846), w(472, 486), HIGH)
    return mark, rising(p, w(342, 344), w(870, 878), HIGH)


def over_small(g, p, roof, tone):
    first = '\u0302' if roof else '\u0306'
    if not roof:
        mark = fit(g[first], 59, 620, 441, 756)
        if tone == '\u0303':
            return mark, fit(g[tone], 85, 810, 415, 959)
        if tone == '\u0309':
            return mark, fit(g[tone], 143, 781, 357, 959)
        return mark, rising(p, p.w(222, 222), 782, 959)
    if tone == '\u0303':
        return fit(g[first], 80, 619, 420, 764), fit(g[tone], 78, 817, 422, 958)
    if tone == '\u0309':
        return fit(g[first], 35, 623, 354, 784), fit(g[tone], 301, 784, 481, 959)
    return fit(g[first], 40, 623, 367, 786), fit(g['\u0301'], 295, 805, 473, 959)


def vietnamese(g, p):
    for cap in (True, False):
        for first in '\u0302\u0306':
            roof = first == '\u0302'
            for tone in TONES:
                pair = over_capital(g, p, roof, tone) if cap else over_small(g, p, roof, tone)
                pair = pair[0] + pair[1]
                # A grave is the acute's whole group turned about.
                g[name(first, tone, cap)] = pair.flip(500) if tone == '\u0300' else pair


def draw(g, p):
    pinyin(g, p)
    vietnamese(g, p)
