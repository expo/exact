"""Two marks on one letter: Pinyin and Vietnamese.

Both tiers of a capital share the white above it. The lower mark is a flatter
relative of the single accent; the upper one rises a little over the line, so
that the two never touch. On x-height letters both keep their full rise."""
from draw import join, mirror, oval, poly, outline, rect
from parts import fit

LOW, HIGH = 766, 1014    # both tiers over the capitals
TONES = '\u0301\u0300\u0309\u0303'


def stack_name(first, tone, cap):
    return f'stack{ord(first):04X}.{ord(tone):04X}.{"cap" if cap else "lc"}'


def flat_roof(g, x, y):
    w = g.w
    a, b, arm = w(178, 200), w(46, 62), w(104, 134)
    h, inner = w(98, 106), w(47, 36)
    return poly(x-a, y, x-b, y+h, x+b, y+h, x+a, y, x+a-arm, y, x, y+inner, x-a+arm, y)


def flat_cup(g, x, y):
    w = g.w
    a, arm = w(196, 212), w(73, 92)
    h, bowl = w(104, 110), w(58, 72)
    b = a-arm
    return outline(f"""
        M{x-a} {y+h} L{x-b} {y+h}
        C{x-b+8} {y+bowl+16} {x-56} {y+bowl} {x} {y+bowl}
        C{x+56} {y+bowl} {x+b-8} {y+bowl+16} {x+b} {y+h}
        L{x+a} {y+h} C{x+a-10} {y+38} {x+104} {y} {x} {y}
        C{x-104} {y} {x-a+10} {y+38} {x-a} {y+h} Z""")


def rising(g, x, y, top):
    """An acute that stands between its neighbours; x is the middle of its foot."""
    w = g.w
    return poly(x-w(40, 54), y, x+w(58, 46), top, x+w(164, 180), top, x+w(40, 54), y)


def pinyin(g):
    w = g.w
    for cap, base in ((True, 'U'), (False, 'u')):
        r = w(49, 54) if cap else w(49, 57)
        a, y = (w(188, 178), LOW+12+r) if cap else (161, 681)
        dots = join(oval(a, y, r), oval(600-a, y, r))
        for i, tone in enumerate(('\u0304', '\u0301', '\u030c', '\u0300')):
            if cap:
                low = w(902, 912)
                if i == 0:
                    mark = rect(w(134, 118), w(922, 926), w(466, 482), w(988, HIGH-2))
                elif i == 2:
                    a, b = w(158, 178), w(80, 64)
                    mark = poly(300-a, HIGH, 300-b, HIGH, 300, w(956, 966), 300+b, HIGH,
                                300+a, HIGH, 300+w(26, 36), low, 300-w(26, 36), low)
                else:
                    mark = rising(g, w(286, 292), low, HIGH)
                    if i == 3:
                        mark = mirror(mark)
            elif i == 2:
                mark = fit(g[tone], 143, 799, 457, 956)
            elif i == 0:
                mark = rect(123, 803, 477, 803+w(71, 93))
            else:
                mark = fit(g[tone], 180, 785, 420, 957)
            name = f'py{ord(tone):04X}.{"cap" if cap else "lc"}'
            g[name] = join(dots, mark)
            g.compose(chr(0x1d5+2*i+(not cap)), base, name)


def over_capital(g, roof, tone):
    """Slanted tones and the hook stand on the open shoulder of a circumflex.
    The tilde, and every tone of a breve, has a tier of its own."""
    w = g.w
    if tone == '\u0303':
        mark = flat_roof(g, 300, LOW) if roof else flat_cup(g, 300, LOW)
        return mark, fit(g[tone], w(104, 92), w(910, 914), w(496, 508), HIGH)
    if not roof:
        mark = flat_cup(g, 300, LOW)
        if tone == '\u0309':
            return mark, fit(g[tone], w(202, 190), w(868, 876), w(398, 410), HIGH)
        return mark, rising(g, w(276, 274), w(878, 892), HIGH)
    mark = flat_roof(g, w(228, 220), LOW+8)
    if tone == '\u0309':
        return mark, fit(g[tone], w(372, 370), w(842, 846), w(566, 584), HIGH)
    return mark, rising(g, w(416, 424), w(870, 878), HIGH)


def over_small(g, roof, tone):
    first = '\u0302' if roof else '\u0306'
    if not roof:
        mark = fit(g[first], 72, 618, 528, 758)
        if tone == '\u0303':
            return mark, fit(g[tone], 104, 811, 496, 959)
        if tone == '\u0309':
            return mark, fit(g[tone], 181, 774, 419, 959)
        return mark, rising(g, g.w(268, 268), 780, 959)
    if tone == '\u0303':
        return fit(g[first], 95, 618, 505, 765), fit(g[tone], 97, 818, 503, 958)
    if tone == '\u0309':
        return fit(g[first], 44, 623, 419, 783), fit(g[tone], 367, 784, 575, 959)
    return fit(g[first], 51, 623, 440, 786), fit(g['\u0301'], 359, 809, 567, 959)


def vietnamese(g):
    for cap, place in ((True, over_capital), (False, over_small)):
        for first in '\u0302\u0306':
            for tone in TONES:
                pair = join(*place(g, first == '\u0302', tone))
                # A grave is the acute's whole group turned about.
                g[stack_name(first, tone, cap)] = mirror(pair) if tone == '\u0300' else pair


def draw(g):
    pinyin(g)
    vietnamese(g)
