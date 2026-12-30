"""Accents and their attachment points in the final, slanted coordinates."""
from unicodedata import category, normalize

from drawing import adv, box, components, compose, cut, drawings, encoding, glyphname
from drawing import ink, join, move, oval, path, put, together

GRAVE, ACUTE, HAT, TILDE, BAR = '\u0300\u0301\u0302\u0303\u0304'
BREVE, DOT, DIA, HOOK, RING, DOUBLE, CARON = '\u0306\u0307\u0308\u0309\u030a\u030b\u030c'
HORN, LOW, COMMA, CEDILLA, OGONEK = '\u031b\u0323\u0326\u0327\u0328'
HIGH = ''.join(map(chr, range(0x0300, 0x0315)))
SIDE = '\u0315\u031a'
LOWER = '\u0316\u0317\u0318\u0319\u031c\u031d\u031e\u031f\u0320\u0324\u0325'
ATTACHED = '\u0321\u0322' + CEDILLA
BELOW = LOW + COMMA + ATTACHED + OGONEK + LOWER
PLAIN = {'i': 'i.plain', 'j': 'j.plain', 'į': 'iogonek.plain', 'ị': 'idotbelow.plain'}
VIET = 'ẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợỤụỦủỨứỪừỬửỮữỰựỴỵỶỷỸỹ'
SINGLE = 'ǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹḾḿṢṣЃѓЌќЍѝЎўЙйӢӣӮӯ'


def fit(p, y, h, sx=1, x=0):
    _, b, _, t = p.bounds
    sy = h / (t - b)
    return move(p, x, y - sy * b, sx, sy)


def draw(d):
    f, v = d.f, d.v
    for c in 'ijį':
        put(PLAIN[c], adv(c), cut(ink(c), box(-50, 552, 432, 818)))

    def reserve(name, p):
        put(name, 0, move(p, d.lean * 256))

    r = v(55, 68)
    hook = path(*v(
        [(-86, 687), (-85, 728, -48, 760, 6, 760),
         (60, 760, 95, 732, 95, 690),
         (95, 643, 24, 625, 11, 577), (-22, 577),
         (-22, 628, 29, 655, 29, 692),
         (29, 711, 16, 724, -6, 724), (-33, 724, -51, 709, -61, 676)],
        [(-98, 692), (-94, 736, -50, 769, 10, 769),
         (76, 769, 110, 739, 110, 693),
         (110, 638, 30, 625, 13, 573), (-33, 573),
         (-33, 633, 21, 650, 21, 689),
         (21, 710, 9, 721, -16, 721), (-44, 721, -56, 709, -68, 674)]))
    acute = f.marks['ACUTE']
    hat = f.marks['CIRCUMFLEX']
    caron = d.still(move(d.still(hat, 600, -.4), 0, v(1307, 1324), 1, -1), 660, .4)
    shift = v(78, 91)
    ms = {
        ACUTE: acute, GRAVE: f.marks['GRAVE'], HAT: hat, CARON: caron,
        TILDE: f.marks['TILDE'], DIA: f.marks['DIAERESIS'],
        RING: f.marks['RING ABOVE'], HOOK: d.still(hook, 657, .38),
        DOT: f.tittle(0) if d.italic else f.dot(0),
        DOUBLE: together(move(acute, -shift, 0, .86), move(acute, shift, 0, .86)),
        BAR: box(-v(146, 160), v(639, 632), v(146, 160), v(693, 704)),
        BREVE: d.still(f.latin.breve(), 655, .4),
    }
    for k, p in ms.items():
        reserve(k, move(p, 0, -517))
    reserve(HORN, d.horn)
    reserve(LOW, d.still(oval(-r, -130 - r, r, -130 + r, .564), -130, .7))
    args = [f.still] if d.italic else []
    reserve(COMMA, f.latin.comma_below(*args))
    reserve(CEDILLA, f.cedilla())
    reserve(OGONEK, f.latin.hook(*args))
    reserve('caron.narrow', move(caron, 0, -517, .8))
    # Iota takes the closer dots of ï.
    dots = cut(ink('ï'), box(-90, -40, 700, 560))
    left, _, right, _ = dots.bounds
    reserve('dia.narrow', move(dots, -(left + right) / 2, -517))

    tone = path((-48, 575), (v(2, -11), 735), (9, 753, 21, 760, 39, 760),
                (v(67, 88), 760, v(81, 103), 737, v(68, 80), 712),
                (v(-16, -8), 562))
    tone = d.still(tone, 660, .34)
    reserve('tonos.lc', move(tone, 0, -517))
    reserve('tonos.cap', move(tone, 0, -57))
    # The tonos rises from between the two dots.
    r, x, y = v(43, 54), v(116, 136), 153
    dot = d.still(oval(-r, y - r, r, y + r, .564), y, .7)
    reserve('dia.tonos', together(move(dot, -x), fit(tone, 74, 178, .86, v(-8, -10)), move(dot, x)))
    clusters(d, ms, reserve)
    further_marks(d, ms, reserve)


def further_marks(d, ms, reserve):
    """The other accents of the combining block through ogonek."""
    v = d.v
    t = v(47, 65)
    reserve('\u0305', box(-278, 106, 278, 106 + t))
    stroke = box(-t / 2, 58, t / 2, 234)
    reserve('\u030d', stroke)
    reserve('\u030e', together(move(stroke, -61), move(stroke, 61)))
    reserve('\u030f', together(move(ms[GRAVE], -85, -517, .84), move(ms[GRAVE], 85, -517, .84)))
    r = v(44, 52)
    reserve('\u0310', together(fit(ms[BREVE], 46, 103),
                               d.still(oval(-r, 195 - r, r, 195 + r), 195, .68)))
    reserve('\u0311', move(ms[BREVE], 0, v(793, 799), 1, -1))
    comma = fit(ink(','), 54, 192, .81, -v(100, 111))
    reserve('\u0312', move(comma, 0, 300, -1, -1))
    reserve('\u0313', comma)
    reserve('\u0314', move(comma, 0, 0, -1))
    reserve('\u0315', move(comma, 118, 53))
    reserve('\u0316', fit(ms[GRAVE], -226, 175, .9))
    reserve('\u0317', fit(ms[ACUTE], -226, 175, .9))
    tack = join(box(-98, -138 - t / 2, 92, -138 + t / 2), box(92 - t, -228, 92, -48))
    reserve('\u0318', tack)
    reserve('\u0319', move(tack, 0, 0, -1))
    reserve('\u031a', join(box(62, 239, 204, 239 + t), box(204 - t, 145, 204, 249)))
    half_ring = cut(fit(ms[RING], -229, 180), box(0, -250, 160, 0))
    reserve('\u031c', move(half_ring, 35))
    reserve('\u031d', move(tack, -138, -138, 0, 0, -1, -1))
    reserve('\u031e', move(tack, -138, -138, 0, 0, -1, 1))
    minus = box(-113, -138 - t / 2, 113, -138 + t / 2)
    reserve('\u031f', join(minus, box(-t / 2, -244, t / 2, -32)))
    reserve('\u0320', minus)
    reserve('\u0321', path((-44, 12), (t, 12), (t, -108),
                          (t, -159, t + 19, -184, 91, -184),
                          (119, -184, 124, -173, 124, -157),
                          (124, -132, 102, -129, 102, -103),
                          (102, -82, 119, -68, 137, -68),
                          (165, -68, 183, -91, 183, -119),
                          (183, -179, 144, -225, 82, -225),
                          (2, -225, -44, -184, -44, -109)))
    reserve('\u0322', path((-41, 11), (t, 11), (t, -63),
                          (t, -160, 102, -186, 180, -196), (176, -225),
                          (34, -225, -41, -174, -41, -54)))
    reserve('\u0324', fit(ms[DIA], -v(175, 197), v(102, 131)))
    reserve('\u0325', fit(ms[RING], -232, 179, .92))


def cluster_name(a, b, upper):
    return glyphname(a) + '.' + glyphname(b) + ('.cap' if upper else '.lc')


def clusters(d, ms, reserve):
    """Two marks over one letter. The first tier starts 40 units over a cap and
    the second ends 310 over it, so both keep their weight and at least 44
    units of white between them. Tones beside a circumflex step up past its apex."""
    v = d.v
    for upper in (True, False):
        def pair(a, b, p):
            reserve(cluster_name(a, b, upper), p)

        def tone(k, y, h, sx, x=0):
            return fit(ms[k], y, h, sx, -x if k == GRAVE else x)

        w = v(135, 150)
        roof = path((-w, 50), (-21, 142), (21, 142), (w, 50), (w - v(25, 34), 26),
                    (0, v(94, 80)), (v(25, 34) - w, 26))
        hat = roof if upper else fit(ms[HAT], 42, 162, .92)
        for k, x in ((ACUTE, v(152, 170)), (GRAVE, v(152, 170)), (HOOK, v(140, 158))):
            y = v(136, 140) if upper else v(178, 180)
            h = v(146, 150) if upper else 168
            pair(HAT, k, together(hat, tone(k, y, h, .86, x if upper else x + 4)))

        w = v(138, 150)
        low, high = v(37, 34), v(86, 95)
        cup = path((-w, 137), (-w + v(27, 38), 145),
                   (-80, high + 11, -47, high, 0, high),
                   (47, high, 80, high + 11, w - v(27, 38), 145), (w, 137),
                   (w - 14, 72, 78, low, 0, low), (-78, low, 14 - w, 72, -w, 137))
        wave = fit(ms[TILDE], v(198, 196) if upper else 246, v(102, 106) if upper else 122)
        pair(HAT, TILDE, together(roof if upper else fit(ms[HAT], 42, 150, .94), wave))
        breve = cup if upper else fit(ms[BREVE], 42, 140, .94)
        pair(BREVE, TILDE, together(breve, wave))
        for k in (ACUTE, GRAVE, HOOK):
            y, h = (v(146, 150), v(154, 150)) if upper else (v(202, 206), 168)
            pair(BREVE, k, together(breve, tone(k, y, h, .86)))

        # The dots are scaled evenly, so they stay round.
        size = v(80, 98) if upper else v(92, 118)
        dots = fit(ms[DIA], 32 if upper else 62, size, size / v(100, 136))
        for k in (ACUTE, GRAVE, BAR, CARON):
            low = v(158, 170) if upper else v(208, 226)
            if k == BAR:
                mark = tone(k, low + 14, v(48, 62), .86)
            elif k == CARON:
                mark = tone(k, low, v(116, 122) if upper else 148, .86)
            else:
                mark = tone(k, low, v(142, 134) if upper else 162, .92)
            pair(DIA, k, together(dots, mark))


def center(d, b):
    n = d.same.get(b, b)
    w = adv(n)
    return w * {
        'a': .477, 'e': .506, 'y': .50, 'A': .493, 'E': .493, 'U': .494, 'S': .487,
        'h': .25, 'b': .246, 'k': .25, 'd': .77, 'l': .5, 'f': .638, 'L': .26,
        'P': .44, 'R': .46, 'F': .463, 'K': .475, 'J': .548, 'r': .47,
        'C': .55, 'G': .54, 'Г': .445, 'г': .47, 'к': .46, 'и': .493,
        'о': .5, 'ι': .403, 'σ': .458, 'δ': .53, 'э': .464, 'ю': .59,
        'm': .488, 'j': .51, 'ε': .51, 'α': .473, 'Ɔ': .46,
    }.get(n, .5)


def under(d, b):
    return adv(b) * {
        'a': .446, 'e': .52, 'E': .47, 's': .494, 'S': .489, 'y': .754,
        'r': .34, 'f': .43, 'j': .26, 'q': .41, 'p': .56, 'F': .26, 'P': .25,
        'b': .51, 'k': .47, 'd': .49, 'C': .56, 'L': .52, 'u': .46, 'v': .48,
        'z': .48, 't': .53, 'x': .49, 'U': .49,
    }.get(b, .5)


def assemble(d):
    def accent(c, base, mark, x, y, w=None):
        compose(c, w if w is not None else adv(base), (base, 0, 0), (mark, x + d.lean * (y - 256), y))

    for c in SINGLE + VIET:
        root, *marks = normalize('NFD', c)
        base = root
        if HORN in marks:
            base = normalize('NFC', root + HORN)
            marks.remove(HORN)
        if LOW in marks:
            marks.remove(LOW)
            b = normalize('NFC', base + ''.join(marks))
            accent(c, b, LOW, under(d, root) + (28 if root == 'y' else 0), 0)
            continue
        if root == 'i':
            base = PLAIN['i']
        upper = root.isupper()
        mark = cluster_name(*marks, upper) if len(marks) == 2 else marks[0]
        if c in 'Ǐǐ':
            mark = 'caron.narrow'
        x = center(d, root)
        if root in 'OoUu' and base != root:
            x -= 15
        accent(c, base, mark, x, 706 if upper else 517)

    accent(PLAIN['ị'], PLAIN['i'], LOW, under(d, 'i'), 0)
    z = d.v(138, 156)
    compose('ŉ', adv('n') + z, ('’', -37, 0), ('n', z, 0))
    compose('΄', 214, ('tonos.lc', 96 + d.lean * 261, 517))
    for c, b in zip('ΆΈΉΊΌΎΏ', 'ΑΕΗΙΟΥΩ'):
        extra = {'Α': 0, 'Ο': 67, 'Ω': 72, 'Υ': 173}.get(b, 148)
        extra += d.v(0, 23) if extra else 0
        compose(c, adv(b) + extra, (b, extra, 0),
                ('tonos.cap', d.v(74, 84) - d.lean * 256, 0))
    for c, b in zip('άέήίόύώϊϋΐΰ', 'αεηιουωιυιυ'):
        mark = {'ϊ': 'dia.narrow', 'ϋ': DIA, 'ΐ': 'dia.tonos', 'ΰ': 'dia.tonos'}.get(c, 'tonos.lc')
        accent(c, b, mark, center(d, b), 517)
    compose('΅', adv('¨'), ('dia.tonos', adv('¨') / 2 + d.lean * 261, 517))


def names(chars):
    return ' '.join(glyphname(c) for c in chars)


def classes():
    return '\n'.join([
        f'@Above = [{names(HIGH)}];',
        f'@Below = [{names(BELOW)}];',
        'markClass @Above <anchor 0 0> @raise;',
        f'markClass [{names(HORN + SIDE)}] <anchor 0 0> @side;',
        f'markClass {glyphname(LOW)} <anchor 0 0> @under;',
        f'markClass [{names(COMMA + LOWER)}] <anchor 0 0> @comma;',
        f'markClass [{names(ATTACHED)}] <anchor 0 0> @cedilla;',
        f'markClass {glyphname(OGONEK)} <anchor 0 0> @ogonek;',
    ])


def dotless():
    lines = ['lookup takeDot {', 'lookupflag UseMarkFilteringSet @Above;']
    for b, plain in {**PLAIN, 'і': PLAIN['i'], 'ј': PLAIN['j']}.items():
        lines.append(f"sub {glyphname(b)}' @Above by {plain};")
    lines.append('} takeDot;')
    return '\n'.join(lines)


def limits(name):
    if name not in components:
        return drawings[name][1].bounds
    extents = []
    for base, x, y in components[name]:
        l, b, r, t = limits(base)
        extents.append((l + x, b + y, r + x, t + y))
    return tuple(op(vals) for op, vals in zip([min, min, max, max], zip(*extents)))


def positions(d):
    def anchor(x, y, group):
        return f'<anchor {round(x + d.lean * (y - 256))} {round(y)}> mark @{group}'

    letters = {name: chr(u) for u, name in encoding.items() if category(chr(u)).startswith('L')}
    letters.update({name: c for c, name in PLAIN.items()})
    letters.update({d.f.latin.before_j(c): c for c in d.f.latin.short_hooks})
    lines = ['feature mark {']
    for name, c in letters.items():
        b = normalize('NFD', c)[0]
        w = adv(c)
        _, bottom, _, top = limits(name)
        if c in 'ƠơƯư':
            top = 708 if c.isupper() else 517
        if c in 'Жж':        # the flat top of its middle stem lies right under the mark
            top += 24
        below = bottom if bottom < -30 else 0
        x = under(d, b)
        dotx = x
        doty = below
        if b in 'ypq':
            doty = 0
            dotx = w * {'y': .754, 'p': .65, 'q': .33}[b] + (28 if b == 'y' else 0)
        ogonek = w * (.90 if b in 'AEIit' else .69)
        horn = w - (d.v(158, 171) if c.isupper() else d.v(120, 135))
        anchors = [anchor(center(d, b), top, 'raise'),
                   anchor(horn, top - 78, 'side'),
                   anchor(dotx, doty, 'under'),
                   anchor(x, below, 'comma'),
                   anchor(x, bottom, 'cedilla'),
                   anchor(ogonek, below, 'ogonek')]
        lines.append(f"pos base {name} " + ' '.join(anchors) + ';')
    lines.extend(['} mark;', 'feature mkmk {', 'lookup stackHigh {',
                  'lookupflag UseMarkFilteringSet @Above;'])
    for k in HIGH:
        y = ink(k).bounds[3]
        lines.append(f'pos mark {glyphname(k)} <anchor {round(d.lean*y)} {round(y)}> mark @raise;')
    lines.extend(['} stackHigh;', 'lookup stackLow {', 'lookupflag UseMarkFilteringSet @Below;'])
    for k in BELOW:
        y = round(ink(k).bounds[1])
        pt = f'<anchor {round(d.lean*y)} {y}>'
        anchors = ' '.join(f'{pt} mark @{g}' for g in ['under', 'comma', 'cedilla', 'ogonek'])
        lines.append(f'pos mark {glyphname(k)} {anchors};')
    lines.extend(['} stackLow;', '} mkmk;'])
    return lines
