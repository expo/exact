"""Combining marks, and the letters composed with them.

The marks are drawn over the middle of the cell. Those with a single accent
come in two sizes: a flatter one, named cap, stands on capitals.
"""
import unicodedata

from draw import both, change, dot, join, mirror, move, pair, poly, rect, still, turn
from parts import bounds, box, fit, line, pick, twice

LOW, HIGH = 766, 1014    # the two tiers over a capital
TONES = '\u0301\u0300\u0309\u0303'
LETTERS = (
    'ĀāĂăĆćĈĉĊċČčĎĒēĔĕĖėĚěĜĝĞğĠġĤĨĩĪīĬĭİĴĵĹŃńŇňŌōŎŏŐőŔŕŘřŚśŜŝŠšŤŨũŪūŬŭŮůŰűŴŵŶŷŸŹźŻżŽž'
    'ĢĶķĻļŅņŖŗȘșȚțǍǎǏǐǑǒǓǔǸǹḾḿṢṣẀẁẂẃẄẅΪΫϊϋЀЁЃЇЌЍЎЙйѐёѓїќѝўӢӣӮӯ'
    + ''.join(chr(c) for c in range(0x1ea0, 0x1efa)))


def crown(c):
    """Where an upper mark stands on a letter, before the slant."""
    models = dict(zip('АВЕКМНОРСТХІЈЅУаеорсухіјѕһиптк' 'ΑΒΕΖΗΙΚΜΝΟΡΤΥΧοκΘΦΠḾ',
                      'ABEKMHOPCTXIJSУaeopcyxijshunmк' 'ABEZHIKMNOPTYXoкOФПM'))
    centres = {
        'a': (280, 278), 'b': 300, 'c': (330, 332), 'd': (280, 280), 'e': (310, 310), 'f': (400, 404),
        'g': (290, 284), 'i': (297, 298), 'ı': (297, 298), 'j': (363, 362), 'dotlessj': (363, 362),
        'l': (269, 270), 'n': 308, 'o': (294, 292), 'p': (308, 306), 'r': (322, 328), 's': (304, 306),
        't': (254, 264), 'u': (280, 274), 'w': (296, 294), 'y': 304, 'z': 304,
        'A': (302, 300), 'B': 284, 'C': (322, 326), 'D': (278, 284), 'E': (306, 310), 'F': 316,
        'G': (316, 318), 'J': (310, 306), 'L': (184, 188), 'O': (292, 292), 'P': 288, 'R': (288, 290),
        'S': (294, 294), 'T': 300, 'Y': (302, 302), 'Z': (304, 304), 'У': (302, 300), 'М': 300,
        'ơ': (232, 238), 'Ơ': (238, 244), 'ư': (246, 236), 'Ư': (234, 234),
        'г': (308, 308), 'з': (292, 292), 'э': (262, 262), 'є': (330, 332), 'ә': (290, 290),
        'Г': 316, 'к': (318, 320),
        'α': (262, 256), 'ε': (304, 304), 'η': 308, 'ι': (237, 228), 'υ': (296, 296), 'ω': 300,
        'τ': 296, 'ρ': (318, 316),
        'Ɔ': (278, 274), 'ɔ': (270, 268), 'ɛ': (304, 304), 'Ѝ': 300,
    }
    at = centres.get(models.get(c, c), 300)
    return at if isinstance(at, tuple) else (at, at)


def foot(c):
    """Where a lower mark stands."""
    models = dict(zip('АЕОРСТХІЈаеорсухіјѕһиптоі', 'AEOPCTXIJaeopcyxijshunmoi'))
    centres = {
        'a': (262, 254), 'b': 306, 'c': (322, 324), 'd': (264, 256), 'e': (318, 322), 'f': (480, 505),
        'g': (596, 606), 'h': 300, 'i': (392, 392), 'ı': (392, 392), 'j': (500, 520), 'dotlessj': (500, 520),
        'k': 304, 'l': (396, 396), 'o': (306, 308), 'p': (364, 372), 'q': (250, 246), 'r': (181, 182),
        's': (294, 296), 't': (376, 380), 'u': (262, 252), 'y': (596, 606), 'ƴ': (550, 566), 'z': (320, 324),
        'ơ': (262, 270), 'ư': (228, 214), 'Ơ': (242, 250), 'Ư': (228, 228), 'O': (290, 290), 'C': (340, 342),
        'Q': (300, 300), 'ŋ': (100, 76), 'Ŋ': (104, 80), 'ђ': (116, 90), 'ĳ': (118, 88), 'ɖ': (240, 224),
        'Ƒ': (420, 430),
        'ƒ': (480, 505), 'ſ': (480, 505), 'ɣ': (546, 566), 'χ': (300, 300), 'У': (260, 260),
    }
    at = centres.get(models.get(c, c), 300)
    return at if isinstance(at, tuple) else (at, at)


def singles(g):
    small, big = {}, {}
    small['\u0304'] = rect((114, 672, 486, 746), (102, 656, 498, 758))
    big['\u0304'] = rect((106, 827, 494, 901), (94, 808, 506, 908))
    small['\u0306'] = pair("""
        M78 804 L150 804 C156 736 214 714 302 714 C390 714 446 736 454 804 L526 804
        C520 692 440 644 300 644 C160 644 82 692 78 804 Z""", """
        M62 820 L172 820 C180 760 226 740 302 740 C378 740 420 760 430 820 L540 820
        C530 698 442 638 300 638 C158 638 70 698 62 820 Z""")
    big['\u0306'] = pair("""
        M76 954 L149 954 C157 892 214 873 302 873 C390 873 445 892 453 954 L526 954
        C518 846 442 803 300 803 C158 803 84 846 76 954 Z""", """
        M58 958 L168 958 C178 910 226 892 302 892 C378 892 422 910 432 958 L542 958
        C530 848 442 798 300 798 C158 798 70 848 58 958 Z""")
    small['\u0307'] = dot((300, 722, 65, 66), (300, 728, 85, 85))
    big['\u0307'] = dot((300, 865, 65, 66), (300, 877, 80, 80))
    small['\u0309'] = pair("""
        M262 627 L262 646 C262 703 350 699 350 748 C350 771 329 783 296 783 C265 783 237 774 210 755
        L180 807 C213 831 255 845 301 845 C381 845 431 810 431 754 C431 677 329 677 329 641 L329 627 Z""", """
        M246 627 L246 646 C246 706 342 709 342 749 C342 769 323 780 291 780 C259 780 228 769 199 750
        L161 817 C198 843 250 860 305 860 C394 860 451 824 451 759 C451 675 342 678 342 642 L342 627 Z""")
    big['\u0309'] = fit(small['\u0309'], (172, 786, 432, 958), (154, 786, 454, 958))
    stroke = poly((46, 790, 154, 958, 268, 958, 128, 790), (20, 794, 136, 958, 288, 958, 134, 794))
    big['\u030b'] = both(stroke, move(stroke, (278, 290)))
    for mark in small:
        g[mark] = small[mark]
    for mark in big:
        g[capital(mark)] = big[mark]
    # Beside a horn the tilde is a little shorter and further to the left.
    for name, tilde in (('tilde.horn', '\u0303'), ('capTilde.horn', 'cap0303')):
        r, b = (bounds(g[tilde], w) for w in (0, 1))
        g[name] = fit(g[tilde], (r[0] + 6, r[1], r[2] - 38, r[3]), (b[0] + 8, b[1], b[2] - 42, b[3]))
    g['\u0323'] = dot((300, -139, 64, 65), (300, -139, 79, 80))
    g['smallDotBelow'] = dot((300, -183, 46, 46), (300, -184, 54, 54))
    g['\u0326'] = pair("""
        M217 -212 C253 -188 273 -169 279 -151 C258 -145 245 -128 245 -109 C245 -83 269 -65 302 -65
        C337 -65 361 -88 361 -122 C361 -164 320 -208 250 -247 Z""", """
        M188 -206 C226 -188 248 -170 254 -153 C232 -146 218 -128 218 -106 C218 -77 245 -57 286 -57
        C334 -57 364 -85 364 -126 C364 -176 316 -218 224 -250 Z""")
    g['\u0328'] = pair("""
        M296 6 C217 -53 170 -100 170 -139 C170 -160 185 -173 213 -173 C238 -173 264 -162 288 -145
        L312 -198 C280 -222 239 -236 196 -236 C133 -236 93 -201 93 -148 C93 -98 130 -44 198 6 Z""", """
        M300 6 C232 -46 192 -92 192 -126 C192 -147 206 -159 230 -159 C252 -159 276 -150 298 -134
        L324 -206 C288 -232 244 -246 198 -246 C122 -246 76 -206 76 -146 C76 -96 110 -44 174 6 Z""")
    g['\u031b'] = pair("""
        M190 520 C308 521 346 573 299 666 L379 694 C440 547 372 450 190 447 Z""", """
        M174 510 C301 514 333 574 281 662 L382 697 C450 548 379 415 174 411 Z""")
    g['dotlessj'] = pick(g['j'], lambda x, y, r, t: t < 600)


def others(g):
    """The marks of phonetic writing."""
    thin = (59, 77)

    def shape(f):
        return twice(lambda w: f(w(*thin)))

    g['\u0305'] = still(rect((-3, 680, 603, 739), (-3, 680, 603, 757)), (709, 718))
    g['\u030d'] = shape(lambda t: box(300 - t / 2, 627, 300 + t / 2, 836))
    g['\u030e'] = both(move(g['\u030d'], -85), move(g['\u030d'], 85))
    g['\u030f'] = mirror(g['\u030b'])
    g['\u0310'] = both(fit(g['\u0306'], (75, 625, 525, 760), (75, 625, 525, 760)),
                       dot((300, 830, 52, 52), (300, 836, 63, 63)))
    g['\u0311'] = turn(g['\u0306'], y=(724, 729))
    g['\u0313'] = move(g['\u0326'], 0, 879)
    g['\u0312'] = turn(g['\u0313'], y=723)
    g['\u0314'] = mirror(g['\u0313'])
    g['\u0315'] = move(g['\u0313'], 173)
    g['\u031a'] = shape(lambda t: line(
        336, 743, 336, 743 + t, 526, 743 + t, 526, 625, 526 - t, 625, 526 - t, 743))
    g['\u0316'] = fit(g['\u0300'], (158, -234, 411, -61))
    g['\u0317'] = mirror(g['\u0316'])
    g['\u0318'] = shape(lambda t: line(
        162, -151 - t / 2, 162, -151 + t / 2, 397 - t, -151 + t / 2, 397 - t, -58, 397, -58, 397, -244,
        397 - t, -244, 397 - t, -151 - t / 2))
    g['\u0319'] = mirror(g['\u0318'])
    ring = both(dot((300, -148, 107, 98), (300, -148, 107, 98)), dot((300, -148, 48, 39), (300, -148, 30, 21)))
    g['\u0325'] = ring
    g['\u031c'] = pair("""
        M352 -50 C290 -50 246 -92 246 -148 C246 -204 290 -246 352 -246 L352 -187
        C322 -187 304 -172 304 -148 C304 -124 322 -109 352 -109 Z""", """
        M356 -50 C290 -50 236 -88 236 -148 C236 -208 290 -246 356 -246 L356 -169
        C326 -169 312 -163 312 -148 C312 -133 326 -127 356 -127 Z""")
    g['\u031d'] = shape(lambda t: line(
        166, -238, 166, -238 + t, 300 - t / 2, -238 + t, 300 - t / 2, -60, 300 + t / 2, -60,
        300 + t / 2, -238 + t, 434, -238 + t, 434, -238))
    g['\u031e'] = turn(g['\u031d'], y=-149)
    g['\u0320'] = shape(lambda t: box(166, -148 - t / 2, 434, -148 + t / 2))
    g['\u031f'] = join(g['\u0320'], shape(lambda t: box(300 - t / 2, -246, 300 + t / 2, -50)))
    g['\u0321'] = shape(lambda t: f"""
        M{300 - t} 17 L300 17 L300 -84 C300 -148 331 -181 383 -181 L383 -243
        C297 -243 {300 - t} -189 {300 - t} -113 Z""")
    g['\u0322'] = mirror(g['\u0321'])
    g['\u0324'] = both(*(dot((x, -146, 56, 57), (X, -142, 73, 74)) for x, X in ((183, 176), (417, 424))))


def tonos(g):
    g['΄'] = poly((258, 630, 318, 824, 426, 824, 342, 630), (240, 630, 318, 830, 458, 830, 360, 630))
    # A capital makes room for its tonos on the left, level with the caps.
    side = g['capTonos'] = poly((-18, 582, 6, 746, 96, 746, 48, 582), (-24, 574, -6, 746, 100, 746, 54, 574))
    room = {
        'Ε': (((180, 76), (456, 26)), ((212, 100), (472, 34))),
        'Η': (((165, 86), (435, 40)), ((194, 104), (406, 36))),
        'Ι': (((88, 76), (252, 52), (348, 52), (512, 40)), ((70, 88), (227, 56), (373, 56), (530, 44))),
        'Ο': (((132, 64), (468, 14)), ((166, 72), (434, 10))),
        'Υ': (((128, 126), (254, 72), (346, 72), (476, 24)), ((162, 144), (240, 72), (360, 72), (442, 6))),
        'Ω': (((168, 62), (432, 12)), ((190, 70), (410, 10))),
    }

    def shift(base):
        def rule(x, y, w):
            knots = room[base][w]
            if x <= knots[0][0]:
                return x + knots[0][1], y
            for (a, p), (b, q) in zip(knots, knots[1:]):
                if x <= b:
                    return x + p + (q - p) * (x - a) / (b - a), y
            return x + knots[-1][1], y
        return change(g[base], rule)

    g.compose('Ά', 'Α', ('capTonos', (34, 22), 0))
    for letter, base in zip('ΈΉΊΌΎΏ', 'ΕΗΙΟΥΩ'):
        g[letter] = both(shift(base), move(side, (14, 6) if base in 'ΟΩ' else 0))
    for letter, base in zip('άέήίόύώ', 'αεηιουω'):
        g.compose(letter, base, ('΄', offset(crown(base)), 0))
    # Between the dots of a dialytika the tonos stands higher and slimmer.
    g['΅'] = both(dot((112, 700, 50, 50), (112, 700, 61, 61)), dot((488, 700, 50, 50), (488, 700, 61, 61)),
                  poly((240, 668, 296, 884, 384, 884, 312, 668), (232, 668, 290, 884, 398, 884, 324, 668)))
    for letter, base in zip('ΐΰ', 'ιυ'):
        g.compose(letter, base, ('΅', offset(crown(base)), 0))


# Two marks on one letter. The lower one of a capital is a flatter relative of the single
# accent; the upper one rises a little over the line, so that the two never touch.

def stack(first, tone, cap):
    return f'stack{ord(first):04X}.{ord(tone):04X}.{"cap" if cap else "lc"}'


def capital(mark):
    return f'cap{ord(mark):04X}'


def flat_roof(x, y):
    def drawing(w):
        a, b, arm = w(178, 200), w(46, 62), w(104, 134)
        h, inner, c = w(98, 106), w(47, 36), w(*x) if isinstance(x, tuple) else x
        return line(c - a, y, c - b, y + h, c + b, y + h, c + a, y, c + a - arm, y, c, y + inner, c - a + arm, y)
    return twice(drawing)


def flat_cup(x, y):
    def drawing(w):
        a, arm, h, bowl = w(196, 212), w(73, 92), w(104, 110), w(58, 72)
        b = a - arm
        return f"""
            M{x - a} {y + h} L{x - b} {y + h}
            C{x - b + 8} {y + bowl + 16} {x - 56} {y + bowl} {x} {y + bowl}
            C{x + 56} {y + bowl} {x + b - 8} {y + bowl + 16} {x + b} {y + h}
            L{x + a} {y + h} C{x + a - 10} {y + 38} {x + 104} {y} {x} {y}
            C{x - 104} {y} {x - a + 10} {y + 38} {x - a} {y + h} Z"""
    return twice(drawing)


def rising(x, y, top):
    """An acute that stands between its neighbours; x is the middle of its foot."""
    def drawing(w):
        c, low = w(*x), w(*y)
        return line(c - w(40, 54), low, c + w(54, 42), top, c + w(156, 172), top, c + w(40, 54), low)
    return twice(drawing)


def falling(x, y, top):
    """A grave, which the slant stands up, so it starts flatter."""
    def drawing(w):
        c, low = w(*x), w(*y)
        return line(c + w(40, 54), low, c - w(66, 56), top, c - w(172, 190), top, c - w(40, 54), low)
    return twice(drawing)


def pinyin(g):
    for cap, base in ((True, 'U'), (False, 'u')):
        kind = 'cap' if cap else 'lc'
        (x, X), (y, Y), (r, R) = ((188, 178), (827, 832), (49, 54)) if cap else ((161, 161), (681, 681), (49, 57))
        dots = both(dot((x, y, r, r), (X, Y, R, R)), dot((600 - x, y, r, r), (600 - X, Y, R, R)))
        low = (902, 912)
        if cap:
            upper = (rect((134, 922, 466, 988), (118, 926, 482, HIGH - 2)), rising((286, 292), low, HIGH),
                     poly((142, HIGH, 220, HIGH, 300, 956, 380, HIGH, 458, HIGH, 326, 902, 274, 902),
                          (122, HIGH, 236, HIGH, 300, 966, 364, HIGH, 478, HIGH, 336, 912, 264, 912)),
                     falling((314, 308), low, HIGH))
        else:
            upper = (rect((123, 803, 477, 874), (123, 803, 477, 896)), fit(g['\u0301'], (184, 785, 424, 957)),
                     fit(g['\u030c'], (143, 799, 457, 956)), fit(g['\u0300'], (176, 785, 416, 957)))
        for i, (tone, mark) in enumerate(zip(('\u0304', '\u0301', '\u030c', '\u0300'), upper)):
            name = f'py{ord(tone):04X}.{kind}'
            g[name] = both(dots, mark)
            g.compose(chr(0x1d5 + 2 * i + (not cap)), base, (name, offset(crown(base)), 0))


def over_capital(g, roof, tone):
    """The hook and the two slanted tones stand on the open shoulder of a circumflex.

    The tilde, and every tone of a breve, has a tier of its own.
    """
    if tone == '\u0303':
        return (flat_roof(300, LOW) if roof else flat_cup(300, LOW),
                fit(g[tone], (104, 910, 496, HIGH), (92, 914, 508, HIGH)))
    if not roof:
        mark = flat_cup(300, LOW)
        if tone == '\u0309':
            return mark, fit(g[tone], (202, 868, 398, HIGH), (190, 876, 410, HIGH))
        if tone == '\u0301':
            return mark, rising((272, 270), (878, 892), HIGH)
        return mark, falling((328, 330), (878, 892), HIGH)
    if tone == '\u0309':
        return flat_roof((222, 214), LOW + 8), fit(g[tone], (346, 842, 540, HIGH), (344, 846, 552, HIGH))
    if tone == '\u0301':
        return flat_roof((222, 214), LOW + 8), rising((388, 390), (870, 878), HIGH)
    return flat_roof((366, 374), LOW + 8), falling((160, 150), (870, 878), HIGH)


def over_small(g, roof, tone):
    first = g['\u0302' if roof else '\u0306']
    if not roof:
        mark = fit(first, (72, 618, 528, 758))
        if tone == '\u0303':
            return mark, fit(g[tone], (104, 811, 496, 959))
        if tone == '\u0309':
            return mark, fit(g[tone], (181, 774, 419, 959))
        if tone == '\u0301':
            return mark, rising((264, 264), (780, 780), 959)
        return mark, falling((336, 336), (780, 780), 959)
    if tone == '\u0303':
        return fit(first, (95, 618, 505, 765)), fit(g[tone], (97, 818, 503, 958))
    if tone == '\u0309':
        return fit(first, (40, 623, 415, 783)), fit(g[tone], (341, 784, 549, 959))
    if tone == '\u0301':
        return fit(first, (44, 623, 432, 786)), fit(g['\u0301'], (333, 809, 541, 959))
    return fit(first, (156, 623, 544, 786)), fit(g['\u0300'], (10, 809, 218, 959))


def vietnamese(g):
    for cap, place in ((True, over_capital), (False, over_small)):
        for first in '\u0302\u0306':
            for tone in TONES:
                g[stack(first, tone, cap)] = both(*place(g, first == '\u0302', tone))


def offset(at):
    return tuple(v - 300 for v in at)


def letters(g):
    for letter in LETTERS:
        base, *marks = unicodedata.normalize('NFD', letter)
        if '\u031b' in marks:
            base = unicodedata.normalize('NFC', base + '\u031b')
            marks.remove('\u031b')
        cap = base.isupper()
        parts = []
        if '\u0323' in marks:
            low = 'smallDotBelow' if base == 'y' else '\u0323'
            parts.append((low, offset(foot(base)), 0))
            marks.remove('\u0323')
        if '\u0327' in marks or '\u0326' in marks:
            x, X = offset(foot(base))
            parts.append(('\u0326', (x - 4, X + 6), 0))
            marks.clear()
        if marks:
            mark = capital(marks[0]) if cap else marks[0]
            if len(marks) == 2:
                mark = stack(*marks, cap)
            elif marks[0] == '\u0303' and base in 'ƠơƯư':
                mark = 'capTilde.horn' if cap else 'tilde.horn'
            parts.append((mark, offset(crown(base)), 0))
            base = {'i': 'ı', 'і': 'ı', 'j': 'dotlessj'}.get(base, base)
        g.compose(letter, base, *parts)
    # The comma of g stands over it, turned.
    g['ģ'] = both(g['g'], move(pair("""
        M408 834 C356 791 325 753 317 731 C342 725 358 709 358 687 C358 656 332 637 294 637
        C255 637 230 661 230 700 C230 756 279 817 368 882 Z""", """
        M412 806 C374 784 352 764 344 746 C368 737 384 716 384 690 C384 654 354 628 310 628
        C258 628 224 662 224 716 C224 784 278 838 372 880 Z"""), -12))
    for letter, base, x in (('Ş', 'S', (-10, -6)), ('ş', 's', (-6, -2)),
                            ('Ţ', 'T', (0, 6)), ('ţ', 't', (76, 80))):
        g[letter] = join(g[base], move(g['\u0327'], x))


def draw(g):
    singles(g)
    others(g)
    tonos(g)
    pinyin(g)
    vietnamese(g)
    letters(g)
