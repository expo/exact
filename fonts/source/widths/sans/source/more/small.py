"""Small figures and the signs made with them: raised and lowered figures, fractions, ‰ ℠ ℗.

There is one set of small figures, copies of the large ones that are drawn heavier before they are
made small, so that they hold their weight. Each is drawn raised, and stands lower in the others."""
from draw import blend, hollow, join, merged, pair, shape as p, shift
from .frame import drawn, gap, name

RAISED = dict(zip('⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾', '0123456789+−()'))
LOWERED = dict(zip('₀₁₂₃₄₅₆₇₈₉', '⁰¹²³⁴⁵⁶⁷⁸⁹'))
FRACTIONS = {'¼': '14', '½': '12', '¾': '34', '⅓': '13', '⅔': '23', '⅛': '18', '⅜': '38', '⅝': '58', '⅞': '78'}
LETTERS = ''.join(RAISED)+''.join(LOWERED)+''.join(FRACTIONS)+'ⁿ⁄‰℠℗'

RISE = 290          # of a raised figure, which then ends level with the capitals
FALL = -124         # of a lowered one
AIR = 8             # added on both sides of each
WIDE, HIGH = .645, .597
STURDY = .72, 1.22  # how far from Regular to Bold and beyond they are drawn
DENSE = .66, 1.02   # the 8 and the 4, which have the least white


def echo(m, c, strength, wide, high):
    """A copy of c on the baseline: the width and the outline."""
    light, dark = m.weights
    t = m.pick(*strength)
    (w, a), (v, b) = light[c], dark[c]
    a = merged(a)
    rings = [[tuple(v*(high if i % 2 else wide) for i, v in enumerate(sum(s[1:], ()))) for s in ring]
             for ring in blend(a, pair(a, merged(b)), t)]
    return (w+(v-w)*t)*wide, drawn(rings)


def under(digit):
    """The name of a figure below the stroke of a fraction."""
    return name(digit)+'.dnom'


def small(m):
    pick, up, add = m.pick, m.up, m.add
    for c, like in {**RAISED, 'ⁿ': 'n'}.items():
        w, g = echo(m, like, DENSE if like in '48' else STURDY, WIDE, HIGH)
        if like in '()':
            # Centre the enclosure on the raised figures.
            add(c, w+2*AIR, g.transform(1,0,0,.92,AIR,RISE+57))
        else:
            add(c, w+2*AIR, shift(g, AIR, RISE))
    for c, like in LOWERED.items():
        add(c, m.width(like), shift(up(like), 0, FALL-RISE))
    for digit, like in zip('0123456789', RAISED):
        m.f[under(digit)] = m.width(like), shift(up(like), 0, -RISE)

    run, thick, side = pick(236,232), pick(58,86), pick(-44,-40)
    add('⁄', run+thick+2*side, p(side,0,(side+run,716),(side+run+thick,716),(side+thick,0)))
    # The parts of a fraction stand equally far from its stroke.
    clear, stroke = pick(46,38), up('⁄')
    for c, (above, below) in FRACTIONS.items():
        above = list(RAISED)[int(above)]
        # The leg of the 7 runs along the stroke, so it stands off a little more.
        x = clear-gap(up(above), stroke)+pick(26,30)*(above == '⁷')
        y = x+clear-gap(stroke, up(under(below)))
        m.f[c] = y+m.width(under(below)), join(up(above), shift(stroke, x), shift(up(under(below)), y))

    # One more ring for ‰.
    rings = [part for part in up('%').contours if part.bounds[3] < 450]
    left, right = min(r.bounds[0] for r in rings), max(r.bounds[2] for r in rings)
    step = right-left+pick(34,26)
    m.f['‰'] = m.width('%')+step, join(up('%'), shift(join(*rings), step))

    # ℠ has the M of ™ and an S of its height, and the P of ℗ is the R of ® without its leg.
    w, s = echo(m, 'S', (.75,1.15), pick(.50,.50), .4285)
    mark = max(up('™').contours, key=lambda part: part.bounds[0])
    x = s.bounds[2]+pick(40,30)
    add('℠', x+m.width('™')-mark.bounds[0], shift(s, 0, 401.5), shift(mark, x-mark.bounds[0]))
    disc = [part for part in up('©').contours if part.bounds[2]-part.bounds[0] > 500]
    letter = pick(
        hollow(p(300,178,(300,540),(406,540),(490,540,538,498,538,426),(538,352,488,308,402,308),(360,308),(360,178)),
               p(360,360,(400,360),(450,360,476,384,476,425),(476,466,450,489,400,489),(360,489))),
        hollow(p(286,162,(286,554),(420,554),(520,554,576,506,576,422),(576,336,518,286,416,286),(376,286),(376,162)),
               p(376,360,(412,360),(458,360,482,381,482,421),(482,460,458,480,412,480),(376,480))))
    m.f['℗'] = m.width('©'), join(*disc, shift(letter, pick(-20,-24)))


def features(room):
    """`room` is what an italic gives the stroke of a fraction on its right, and takes back here."""
    line = lambda glyphs: ' '.join(map(name, glyphs))
    figures, raised, lowered = line('0123456789'), line(list(RAISED)[:10]), line(LOWERED)
    below, stroke = ' '.join(map(under, '0123456789')), name('⁄')
    text = [f'lookup raised {{ sub [{figures}] by [{raised}]; }} raised;',
            'feature sups { lookup raised; } sups;',
            f'feature subs {{ sub [{figures}] by [{lowered}]; }} subs;',
            'feature frac {', '  lookup raised;', f'  sub slash by {stroke};',
            f"  lookup under {{ sub [{stroke} {below}] [{raised}]' by [{below}]; }} under;", '} frac;']
    if room:
        text.append(f'feature kern {{ pos {stroke} [{below}] {-room}; }} kern;')
    return text
