"""Combining marks, and the letters of Vietnamese, Pinyin and Yoruba that carry them.

The marks are those of the approved accented letters. Over an ascender they are flatter. Two marks
above a letter share the height of one line, so they are drawn as pairs, narrower and in lighter
strokes. A grave goes to the left of a hat. A tilde steps to its right on capitals."""
from unicodedata import normalize

import latin as upright
from draw import flip, join, shape as p, shift
from italic import latin as leaning
from .frame import box, edges, name, span

SMALL, CAPITAL, TALL = '', '.cap', '.tall'
GRAVE, ACUTE, HAT, TILDE, MACRON, BREVE, DOT, DOTS, HOOK, RING, DOUBLE, CARON = map(chr, (
    0x300, 0x301, 0x302, 0x303, 0x304, 0x306, 0x307, 0x308, 0x309, 0x30a, 0x30b, 0x30c))
HORN, DOT_BELOW, COMMA_BELOW, CEDILLA, TAIL = map(chr, (0x31b, 0x323, 0x326, 0x327, 0x328))
SINGLE = GRAVE+ACUTE+HAT+TILDE+MACRON+BREVE+DOT+DOTS+HOOK+RING+DOUBLE+CARON
PAIRS = [(a, b) for a, second in ((HAT, ACUTE+GRAVE+HOOK+TILDE), (BREVE, ACUTE+GRAVE+HOOK+TILDE),
                                  (DOTS, MACRON+ACUTE+CARON+GRAVE)) for b in second]

VIETNAMESE = ('ẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợ'
              'ỤụỦủỨứỪừỬửỮữỰựỴỵỶỷỸỹ')
PINYIN = 'ǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹḾḿ'
HORNED = dict(zip('ơưƠƯ', 'ouOU'))
ACCENTED = VIETNAMESE+PINYIN+'Ṣṣ'
LETTERS = ACCENTED+''.join(HORNED)+SINGLE+HORN+DOT_BELOW+COMMA_BELOW+CEDILLA+TAIL

# The middle of a mark lies this far left of its origin, so that it falls on the letter before.
AT = -224

# The hook is the bowl of the question mark. It stands on 0, and so do the marks of a pair.
HOOKS = (
    p(-68,134,(-44,162,-13,174,19,174),(66,174,95,147,95,104),(95,49,25,40,24,11),(24,0),
      (-32,0),(-32,15),(-32,67,40,67,40,104),(40,119,29,127,10,127),
      (-10,127,-29,118,-46,100)),
    p(-86,132,(-56,164,-20,180,18,180),(82,180,120,149,120,99),(120,40,42,31,42,9),(42,0),
      (-44,0),(-44,15),(-44,70,34,70,34,101),(34,113,23,120,5,120),
      (-16,120,-37,110,-57,91)))
PAIR_HAT = {
    SMALL: (p(-116,0,(-36,126),(36,126),(116,0),(58,0),(0,76),(-58,0)),
            p(-132,0,(-47,130),(47,130),(132,0),(54,0),(0,67),(-54,0))),
    'flat': (p(-124,0,(-40,86),(40,86),(124,0),(60,0),(0,46),(-60,0)),
             p(-142,0,(-53,88),(53,88),(142,0),(56,0),(0,40),(-56,0)))}
PAIR_ACUTE = {
    SMALL: (p(-56,0,(13,138),(91,138),(-6,0)), p(-64,0,(5,142),(116,142),(17,0))),
    'flat': (p(-56,0,(3,80),(85,80),(0,0)), p(-68,0,(-9,83),(106,83),(14,0)))}
PAIR_BREVE = (
    p(-114,114,(-109,42,-67,0,0,0),(67,0,109,42,114,114),(61,114),(56,76,36,53,0,53),
      (-36,53,-56,76,-61,114)),
    p(-132,116,(-127,42,-78,-2,0,-2),(78,-2,127,42,132,116),(51,116),(46,85,30,66,0,66),
      (-30,66,-46,85,-51,116)))
PAIR_TILDE = (
    p(-130,0,(-125,68,-99,104,-58,104),(-14,104,22,51,56,51),(75,51,84,66,89,103),(130,103),
      (125,36,99,0,58,0),(15,0,-22,54,-56,54),(-75,54,-84,38,-89,0)),
    p(-146,0,(-141,76,-110,118,-62,118),(-17,118,24,65,53,65),(68,65,77,82,81,117),(146,117),
      (141,42,110,0,62,0),(17,0,-24,53,-53,53),(-68,53,-77,36,-81,0)))
PAIR_HOOK = (
    p(-60,117,(-38,142,-11,153,17,153),(59,153,85,129,85,92),(85,44,22,36,22,10),(22,0),
      (-28,0),(-28,13),(-28,60,36,60,36,92),(36,105,27,112,9,112),
      (-9,112,-26,104,-41,88)),
    p(-74,116,(-48,145,-17,158,16,158),(71,158,104,131,104,87),(104,35,36,27,36,8),(36,0),
      (-38,0),(-38,13),(-38,61,30,61,30,89),(30,100,20,106,4,106),
      (-14,106,-32,97,-49,80)))

# The horn grows out of a round or a stem whose edge is at 0, and turns up.
HORNS = {
    'o': (p(-54,428,(48,433,86,474,86,546),(86,598),(33,598),(33,556),(33,517,14,498,-76,492)),
          p(-60,418,(66,422,112,476,112,556),(112,610),(30,610),(30,572),(30,532,8,514,-96,506))),
    'u': (p(-18,436,(45,440,80,480,80,548),(80,598),(27,598),(27,558),(27,520,14,500,-18,494)),
          p(-26,422,(62,426,106,478,106,556),(106,610),(24,610),(24,574),(24,536,10,516,-26,510)))}


def sized(mark, form):
    """The name of a mark in one of its sizes. Two marks drawn as one have the numbers of both."""
    whole = name(mark) if len(mark) == 1 else ''.join(['uni', *(f'{ord(c):04X}' for c in mark)])
    return whole+form if form or len(mark) > 1 else mark


def marks(m):
    """Every mark about x=0, at its height above or below a letter: {(mark, size): path}."""
    wide, _, tall, m.centres = (leaning if m.lean else upright).marks(m.bold)
    pick, found = m.pick, {}
    m.centres = dict(m.centres, M=pick(346,389,340,383), m=pick(345,372,338,367))
    hook = pick(*HOOKS)
    for mark in SINGLE:
        small = shift(hook, 0, pick(606,608)) if mark == HOOK else wide[mark]
        found[mark, SMALL] = small
        up = pick(155,144) if mark == RING else 155
        found[mark, CAPITAL] = hook.transform(1, 0, 0, .92, 0, 766) if mark == HOOK else shift(small, 0, up)
        found[mark, TALL] = ascending(m, mark, small, tall)
    for (first, second), form, path in pairs(m):
        found[first+second, form] = path

    found[DOT_BELOW, SMALL] = m.dot(0, pick(-138,-146), *pick((49,50),(66,67)))
    found[COMMA_BELOW, SMALL] = upright.comma_below(m.bold)
    found[CEDILLA, SMALL] = wide[CEDILLA]
    found[TAIL, SMALL] = upright.ogonek(m.bold, 0, 12)
    found[HORN, SMALL] = pick(*HORNS['u'])
    return found


def ascending(m, mark, small, tall):
    """A mark over an ascender, where it has the height of the hat of ĥ."""
    if mark in tall:
        return tall[mark]
    if mark == GRAVE:
        return flip(tall[ACUTE], 0)
    if mark == CARON:
        return flip(tall[HAT], y=834+m.pick(950,952))
    if mark == DOT:
        return m.dot(0, 888, *m.pick((48,49),(60,61)))
    if mark == DOTS:
        x, r = m.pick((84,42),(90,54))
        return join(m.dot(-x, 886, r), m.dot(x, 886, r))
    if mark == RING:
        size = m.pick(.60,.56)
        return small.transform(1, 0, 0, size, 0, 836-small.bounds[1]*size)
    _, low, _, high = small.bounds
    size = min(1, 115/(high-low))
    return small.transform(1, 0, 0, size, 0, 836-low*size)


def pairs(m):
    """Two marks above one letter, for a small letter and for a capital."""
    pick = m.pick
    draw = lambda shapes, form, x, y: shift(pick(*shapes[form]), x, y)
    turned = {form: tuple(flip(shape, 0) for shape in shapes) for form, shapes in PAIR_ACUTE.items()}
    seconds = (ACUTE, PAIR_ACUTE), (GRAVE, turned), (HOOK, {SMALL: PAIR_HOOK})
    for second, shapes in seconds:
        # A wedge of white between the foot of the tone and the hat.
        direction = -1 if second == GRAVE else 1
        for form, y, lift in (SMALL, 614, 112), (CAPITAL, 782, 32):
            offset = pick(48,58) if form == SMALL else pick(72,84)
            if second == HOOK:
                step = pick(158,184) if form == SMALL else pick(208,236)
            else:
                step = pick(182,206) if form == SMALL else pick(234,258)
            x = direction*(step-offset)
            high = y+lift-(8 if form == SMALL else 16)*(second == HOOK)
            yield (HAT, second), form, join(draw(PAIR_HAT, SMALL, -direction*offset, y),
                                             draw(shapes, SMALL, x, high))

        x = {ACUTE: -4, GRAVE: 4, HOOK: 0}[second]
        yield (BREVE, second), SMALL, join(shift(pick(*PAIR_BREVE), 0, 614), draw(shapes, SMALL, x, 792))
        # Keep the tone outside the raised tips of a capital breve.
        x = pick(148,165) if second == HOOK else pick(130,145)
        high = 805 if second == HOOK else 823
        yield (BREVE, second), CAPITAL, join(
            pick(*PAIR_BREVE).transform(.88, 0, 0, 1, -direction*pick(70,80), 776),
            pick(*shapes[SMALL]).transform(.92, 0, 0, 1, direction*x, high))

    for first, shapes in (HAT, PAIR_HAT[SMALL]), (BREVE, PAIR_BREVE):
        yield (first, TILDE), SMALL, join(shift(pick(*shapes), 0, 614), shift(pick(*PAIR_TILDE), 0, 812))

    # Raise the wave beside the hat or cup, preserving the full rise and fall.
    yield (HAT, TILDE), CAPITAL, join(
        pick(*PAIR_HAT[SMALL]).transform(.88, 0, 0, .94, -pick(101,114), 780),
        pick(*PAIR_TILDE).transform(.80, 0, 0, 1, pick(136,152), 846))
    yield (BREVE, TILDE), CAPITAL, join(
        pick(*PAIR_BREVE).transform(.84, 0, 0, 1, -pick(110,122), 778),
        pick(*PAIR_TILDE).transform(.76, 0, 0, 1, pick(140,156), 846))

    # Round dots spread far enough for the tip of the tone between them.
    over = {GRAVE: turned, ACUTE: PAIR_ACUTE, MACRON: None,
            CARON: {form: tuple(flip(shape, y=shape.bounds[3]) for shape in shapes) for form, shapes in PAIR_HAT.items()}}
    for second, shapes in over.items():
        for form, size, y, r in ((SMALL, SMALL, 674, pick(47,61)), (CAPITAL, 'flat', 807, pick(46,54))):
            cap = form == CAPITAL
            x = pick(110,121) if cap else pick(98,106)
            if shapes and cap:
                offset = {ACUTE: 14, GRAVE: -14}.get(second, 0)
                mark = pick(*shapes[size]).transform(.84,0,0,1,offset,877)
            elif shapes:
                mark = draw(shapes, size, {ACUTE: -6, GRAVE: 6}.get(second, 0), 800)
            else:
                high = 903 if cap else 804
                mark = box(-pick(122,136), high, pick(122,136), high+(pick(48,60) if cap else pick(54,72)))
            yield (DOTS, second), form, join(m.dot(-x, y, r), m.dot(x, y, r), mark)


def horned(m):
    """ơ and ư. The horn leaves the letter at the shoulder and has the weight of an accent."""
    for c, base in HORNED.items():
        rise = 0 if base.islower() else 180
        w, body = m.f[base]
        edge = span(edges(body), 468+rise)[1]
        horn = shift(m.pick(*HORNS[base.lower()]), edge, rise)
        m.add(c, max(w, horn.bounds[2]+(40 if c.isupper() else 31)), body, horn)
        m.centres[c] = m.centres[base]


def beside(m, c):
    """How far the dot below stands from the middle of the letter: it keeps clear of the tail of y."""
    return m.pick(104,134,92,122) if c == 'ỵ' else 0


def accents(m):
    m.marks = marks(m)
    for (mark, form), path in m.marks.items():
        m.f[sized(mark, form)] = 0, shift(path, AT)
    horned(m)
    for c in ACCENTED:
        base, *above = normalize('NFD', c)
        if HORN in above:
            above.remove(HORN)
            base = {b: h for h, b in HORNED.items()}[base]
        below = DOT_BELOW in above
        if below:
            above.remove(DOT_BELOW)
        x = m.centres[base]
        w, body = m.f['ı' if base == 'i' and above else base]
        parts = [body]
        if below:
            parts.append(shift(m.marks[DOT_BELOW, SMALL], x+beside(m, c)))
        if above:
            left = m.pick(0,0,8,14) if base == 'i' else 0      # a slender letter leans less than its mark
            parts.append(shift(m.marks[''.join(above), CAPITAL if c.isupper() else SMALL], x-left))
        m.f[c] = w, join(*parts)
