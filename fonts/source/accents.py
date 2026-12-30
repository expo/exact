"""Combining marks, and the letters of Vietnamese, Pinyin and Yoruba that carry them.

The marks are those of the accented letters. Each has a flatter form for capitals and a flat one
for ascenders. Two marks above a letter share the height of one line, so they are drawn as pairs,
in lighter strokes. A grave goes to the left of a hat. A tilde steps to its right on capitals."""
from unicodedata import normalize

from compose import compose
from drawing import art, box, name, p
from european import DOT, OGONEK
from frame import FAR, move

AT = -280       # the middle of a mark, left of its origin, so that it falls on the letter before
SMALL, CAPITAL, TALL = '', '.cap', '.tall'
GRAVE, ACUTE, HAT, TILDE, MACRON, BREVE, DOT_ABOVE, DOTS, HOOK, RING, CARON = map(chr, (
    0x300, 0x301, 0x302, 0x303, 0x304, 0x306, 0x307, 0x308, 0x309, 0x30A, 0x30C))
HORN, DOT_BELOW, COMMA_BELOW, CEDILLA, TAIL = map(chr, (0x31B, 0x323, 0x326, 0x327, 0x328))

VIETNAMESE = ('ẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộƠơỚớỜờỞởỠỡỢợ'
              'ỤụỦủƯưỨứỪừỬửỮữỰựỴỵỶỷỸỹ')
PINYIN = 'ǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹḾḿ'
LETTERS = VIETNAMESE + PINYIN + 'Ṣṣ'

# Letters that show each mark, small and capital.
SHOWN = {
    GRAVE: 'èÈ', ACUTE: 'éÉ', HAT: 'êÊ', TILDE: 'õÕ', MACRON: 'ēĒ', BREVE: 'ĕĔ', DOT_ABOVE: 'ėĖ', DOTS: 'ëË',
    RING: 'åÅ', '\u030b': 'őŐ', CARON: 'ěĚ'}
# The seat of a mark over each letter, seen in a mark that is alike on both sides.
SEATS = dict(pair[::-1] for pair in (
    'âa êe îi ôo ûu ŷy ňn ŝs ĉc ĝg ĵj řr ŵw žz ÂA ÊE ÎI ÔO ÛU ŶY ŇN ŜS ĈC ĜG ĴJ ŘR ŴW ŽZ ĎD ŤT').split())

# A hook is the bowl of the question mark, standing on 0.
HOOK_ABOVE = (
    ((-84, 144), (-54, 174, -16, 188, 22, 188), (80, 188, 114, 158, 114, 112), (114, 74, 88, 54, 54, 40),
     (34, 32, 28, 26, 28, 12), (28, 0), (-32, 0), (-32, 16), (-32, 48, -14, 62, 12, 74), (38, 86, 50, 96, 50, 112),
     (50, 127, 37, 136, 14, 136), (-10, 136, -34, 126, -56, 106)),
    ((-104, 140), (-70, 174, -26, 192, 22, 192), (96, 192, 140, 158, 140, 104), (140, 68, 114, 46, 78, 32),
     (56, 24, 50, 20, 50, 10), (50, 0), (-44, 0), (-44, 16), (-44, 48, -22, 62, 8, 76), (32, 88, 42, 96, 42, 108),
     (42, 122, 28, 129, 6, 129), (-20, 129, -44, 118, -68, 96)))

# Each mark starts at height zero. The flat variants fit above the two dots of Ü.
PAIR_HAT = {
    SMALL: (((-150, 0), (-42, 134), (42, 134), (150, 0), (70, 0), (0, 80), (-70, 0)),
            ((-160, 0), (-54, 134), (54, 134), (160, 0), (64, 0), (0, 72), (-64, 0))),
    CAPITAL: (((-150, 0), (-42, 134), (42, 134), (150, 0), (70, 0), (0, 80), (-70, 0)),
              ((-160, 0), (-54, 134), (54, 134), (160, 0), (64, 0), (0, 72), (-64, 0))),
    'flat': (((-162, 0), (-48, 88), (48, 88), (162, 0), (70, 0), (0, 47), (-70, 0)),
             ((-172, 0), (-60, 90), (60, 90), (172, 0), (64, 0), (0, 42), (-64, 0)))}
PAIR_ACUTE = {
    SMALL: (((-86, 0), (14, 146), (116, 146), (-16, 0)), ((-92, 0), (6, 148), (140, 148), (2, 0))),
    'flat': (((-76, 0), (-2, 84), (100, 84), (-4, 0)), ((-86, 0), (-14, 86), (120, 86), (12, 0)))}
PAIR_BREVE = (
    ((-148, 122), (-142, 44, -86, 0, 0, 0), (86, 0, 142, 44, 148, 122),
     (84, 122), (78, 80, 48, 56, 0, 56), (-48, 56, -78, 80, -84, 122)),
    ((-160, 124), (-154, 44, -94, -2, 0, -2), (94, -2, 154, 44, 160, 124),
     (68, 124), (62, 92, 38, 72, 0, 72), (-38, 72, -62, 92, -68, 124)))
PAIR_TILDE = (
    ((-166, 0), (-163, 76, -124, 116, -69, 116), (-10, 116, 26, 60, 67, 60), (90, 60, 102, 74, 108, 115),
     (166, 115), (160, 40, 124, -1, 69, -1), (8, -1, -26, 55, -67, 55), (-90, 55, -101, 40, -106, 0)),
    ((-178, 0), (-174, 82, -132, 124, -73, 124), (-12, 124, 28, 66, 70, 66), (92, 66, 102, 80, 107, 123),
     (178, 123), (172, 42, 132, -1, 73, -1), (12, -1, -28, 57, -70, 57), (-92, 57, -102, 42, -107, 0)))
PAIR_HOOK = (
    ((-76, 126), (-48, 152, -14, 164, 20, 164), (72, 164, 102, 138, 102, 98), (102, 64, 78, 48, 48, 36),
     (31, 29, 26, 23, 26, 10), (26, 0), (-28, 0), (-28, 14), (-28, 43, -12, 55, 11, 66), (34, 77, 45, 85, 45, 99),
     (45, 112, 34, 119, 13, 119), (-9, 119, -30, 110, -50, 92)),
    ((-86, 124), (-56, 154, -20, 168, 20, 168), (80, 168, 116, 138, 116, 94), (116, 62, 94, 44, 64, 31),
     (46, 23, 41, 18, 41, 8), (41, 0), (-34, 0), (-34, 14), (-34, 42, -16, 54, 9, 66), (30, 76, 38, 84, 38, 95),
     (38, 108, 27, 114, 8, 114), (-14, 114, -35, 104, -55, 86)))

# The horn grows out of a round or a stem whose edge is at 0, and turns up.
HORNS = {
    'o': (((-64, 436), (66, 440, 116, 486, 116, 560), (116, 604), (54, 604), (54, 566), (54, 524, 26, 502, -94, 498)),
          ((-70, 424), (84, 428, 144, 484, 144, 566), (144, 614), (50, 614), (50, 578), (50, 538, 20, 520, -110, 512))),
    'u': (((-20, 440), (60, 444, 106, 488, 106, 560), (106, 604), (44, 604), (44, 566), (44, 526, 24, 506, -20, 500)),
          ((-30, 428), (76, 432, 132, 486, 132, 566), (132, 614), (40, 614), (40, 578), (40, 540, 16, 522, -30, 516)))}


def pair(first, second):
    """The name of two marks drawn as one."""
    return f'uni{ord(first):04X}{ord(second):04X}'


def sized(mark, form):
    """The name of a mark in one of its sizes."""
    return name(mark) + form if form else mark


def edges(f, g, low, high):
    """The ends of what g has between two heights."""
    return f.above(f.below(g, high), low).bounds[::2]


def middle(f, g, above=-FAR):
    a, _, b, _ = f.above(g, above).bounds
    return (a + b) / 2


def raised(c):
    """The height above which a letter has only its mark."""
    return 748 if c.isupper() else 575


def centre(f, c):
    """Where a mark sits above c, an upright measure."""
    if c in SEATS:
        return middle(f, f.up(SEATS[c]), raised(c))
    if c in 'ıơưƠƯ':
        return centre(f, dict(zip('ıơưƠƯ', 'iouOU'))[c])
    return middle(f, f.up(c))


def marks(f):
    """The single marks, in their three sizes."""
    take, up, add = f.take, f.up, f.add
    for mark, (small, capital) in SHOWN.items():
        for shown, form in (small, SMALL), (capital, CAPITAL):
            x = centre(f, normalize('NFD', shown)[0])
            add(sized(mark, form), 0, move(f.above(up(shown), raised(shown)), AT - x))
        # Over an ascender a mark is as flat as the hat of ĥ. Dots stay round.
        if mark in DOT_ABOVE + DOTS:
            size = take((.96, .8))
            add(sized(mark, TALL), 0, move(up(mark), AT * (1 - size), take((256, 355)), size, size))
        elif mark == RING:
            add(sized(mark, TALL), 0, move(up(mark), 0, take((514, 498)), 1, .56))
        else:
            add(sized(mark, TALL), 0, move(up(mark), 0, 470, 1, .64))
    hook = f.draw(HOOK_ABOVE)
    for form, y, flat in (SMALL, 602, 1), (CAPITAL, take((789, 786)), .9), (TALL, 840, .63):
        add(sized(HOOK, form), 0, move(hook, AT, y, 1, flat))

    add(DOT_BELOW, 0, f.dot(AT, take((-146, -152)), take(DOT)))
    comma = f.below(up('ș'), -35)
    # The strong one is a little shorter than that of ș, so that it stays inside the line.
    add(COMMA_BELOW, 0, move(comma, AT - middle(f, comma), take((0, 8)), 1, take((1, .96))))
    cedilla = f.below(up('Ţ'), -2)
    x = AT - middle(f, up('T'))
    a, b = (x + v for v in edges(f, cedilla, -4, -2))
    add(CEDILLA, 0, move(cedilla, x), p((a, -3), (a, 13), (b, 13), (b, -3)))
    add(TAIL, 0, move(f.draw(OGONEK), AT))
    add(HORN, 0, move(f.draw(HORNS['u']), AT))


def pairs(f):
    """Two marks above one letter."""
    def add(first, second, form, *placed):
        f.add(pair(first, second) + form, 0, *(move(f.draw(shape), AT + x, y) for shape, x, y in placed))

    take = f.take
    turned = {form: tuple(tuple(tuple(-v if i % 2 == 0 else v for i, v in enumerate(s)) for s in shape)
                          for shape in shapes) for form, shapes in PAIR_ACUTE.items()}
    seconds = (ACUTE, PAIR_ACUTE), (GRAVE, turned), (HOOK, {SMALL: PAIR_HOOK})
    # Opening the pair outwards leaves a wedge of white all the way to the foot
    # of the tone. Keep the hat nearer the centre than the lighter tone.
    for second, shapes in seconds:
        direction = -1 if second == GRAVE else 1
        for form, y, lift in (SMALL, 612, 118), (CAPITAL, 783, 28):
            hook = second == HOOK
            offset = take((54, 64)) if form == SMALL else take((88, 98))
            if hook:
                step = take((186, 202)) if form == SMALL else take((242, 262))
            else:
                step = take((224, 248)) if form == SMALL else take((295, 316))
            x = direction * (step - offset)
            high = y + lift - (10 if form == SMALL else 18) * hook
            add(HAT, second, form, (PAIR_HAT[form], -direction * offset, y), (shapes[SMALL], x, high))

        # Let the tone nest between the ends of the cup.
        x = {ACUTE: 6, GRAVE: -6, HOOK: 0}[second]
        add(BREVE, second, SMALL, (PAIR_BREVE, 0, 612), (shapes[SMALL], x, 794))
        # The tips of a capital breve rise past the heel of the tone.
        # Keep the latter entirely outside the cup.
        x = take((178, 198)) if hook else take((164, 176))
        high = 805 if hook else 824
        f.add(pair(BREVE, second) + CAPITAL, 0,
              move(f.draw(PAIR_BREVE), AT - direction * take((88, 94)), 776, .88),
              move(f.draw(shapes[SMALL]), AT + direction * x, high, .90, .94))

    for first, shapes in (HAT, PAIR_HAT[SMALL]), (BREVE, PAIR_BREVE):
        add(first, TILDE, SMALL, (shapes, 0, 612), (PAIR_TILDE, 0, 814))

    # The wave is too wide to fit in the wedge beside a full-sized hat. Lift
    # its leading end above the right leg and keep its rise and fall.
    wave = f.draw(PAIR_TILDE)
    f.add(pair(HAT, TILDE) + CAPITAL, 0,
          move(f.draw(PAIR_HAT[CAPITAL]), AT - take((124, 134)), 780, .88, .94),
          move(wave, AT + take((168, 180)), 843, .78, .96))
    f.add(pair(BREVE, TILDE) + CAPITAL, 0,
          move(f.draw(PAIR_BREVE), AT - take((136, 144)), 778, .84),
          move(wave, AT + take((172, 186)), 842, .76, .96))

    # Over two dots, for Pinyin. Spread the dots so the point of the caron
    # and the toes of the accents can come down between them.
    for second, shapes in (GRAVE, turned), (ACUTE, PAIR_ACUTE), (CARON, PAIR_HAT), (MACRON, None):
        for form, size, y, r in ((SMALL, SMALL, 670, take((51, 65))),
                                 (CAPITAL, 'flat', 807, take((50, 55)))):
            cap = form == CAPITAL
            span = take((136, 148)) if cap else take((114, 124))
            if shapes:
                mark = f.draw(shapes[size])
                high = 876 if cap else 802
            else:
                mark = box(-154, 0, 154, take((52, 58)) if cap else take((60, 82)))
                high = 905 if cap else 808
            if second == CARON:
                mark = move(mark, 0, mark.bounds[3], 1, -1)
            if cap and shapes:
                x = {ACUTE: 21, GRAVE: -21}.get(second, 0)
                mark = move(mark, x, 0, .83, .97)
            f.add(pair(DOTS, second) + form, 0, move(mark, AT, high),
                  *(f.dot(AT + x, y, r) for x in (-span, span)))


def horned(f):
    for c, base in zip('ơưƠƯ', 'ouOU'):
        g = f.up(base)
        rise = 0 if base.islower() else 178
        edge = edges(f, g, 468 + rise, 472 + rise)[1]
        horn = move(f.draw(HORNS[base.lower()]), edge, rise)
        right = art[base][0] - g.bounds[2]
        f.add(c, max(art[base][0], horn.bounds[2] + max(36, right * .55)), g, horn)


def accents(f):
    marks(f)
    pairs(f)
    horned(f)
    for c in LETTERS:
        base, *above = normalize('NFD', c)
        if HORN in above:
            above.remove(HORN)
            base = dict(zip('ouOU', 'ơưƠƯ'))[base]
        if not above or c == base:
            continue
        below = DOT_BELOW in above
        if below:
            above.remove(DOT_BELOW)
        x = centre(f, base) - AT
        if base == 'i' and above:
            base = 'ı'
            x += (art['ı'][0] - art['i'][0]) / 2
        placed = [(base, 0, 0)]
        if below:       # beside the tail of y
            placed.append((DOT_BELOW, x + (f.take((132, 164)) if c == 'ỵ' else 0), 0))
        if above:
            mark = above[0] if len(above) == 1 else pair(*above)
            placed.append((sized(mark, CAPITAL if c.isupper() else SMALL), x, 0))
        compose(c, art[base][0], *placed)
