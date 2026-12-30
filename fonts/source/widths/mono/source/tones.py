"""Single marks and two-storey accents for the 500-unit cell."""
from unicodedata import combining, normalize

from accents import acute, grave, circumflex, tilde, dieresis, ring_, cedilla
from extended import centres, macron, breve, caron, dot_above, double, comma, ogonek
from letters import dot, dotlessi, dotlessj
from pen import Shape, fit
from signs import ring
import stacks

MARKS = [chr(i) for i in range(0x300, 0x329)]
ABOVE = [c for c in MARKS if combining(c) >= 230]
BELOW = [c for c in MARKS if combining(c) in (202, 220)]
HORN = '\u031b'
OGONEK = '\u0328'
DOTLESS = {'i': 'ı', 'j': 'dotlessj', 'і': 'ı', 'ј': 'dotlessj',
           'ị': 'i.dotbelow', 'į': 'i.ogonek'}


def capmark(c):
    return f'cap{ord(c):04X}'


def alternate(c, tag):
    return f'mark{ord(c):04X}.{tag}'


def crown(c):
    alias = dict(zip('АВСЕГІЈОРЅУаеіјорсуΟΕΑΙο', 'ABCEΓIJOPSYaeijopcyOEAIo'))
    x = {'B': 232, 'b': 238, 'F': 258, 'f': 300, 'ı': 252, 'P': 235, 'l': 202,
         't': 212, 'd': 305, 'h': 201, 'k': 195, 'Ɔ': 215, 'ɔ': 217, 'ɛ': 241,
         'Ơ': 200, 'ơ': 201, 'Ư': 191, 'ư': 195, 'ɖ': 297, 'ɣ': 250, 'α': 232,
         'ι': 184, 'υ': 235, 'τ': 220, 'Γ': 216, 'г': 216, 'Ґ': 160, 'ґ': 160}
    base = alias.get(c, c)
    return x.get(base, centres.get(base, 250))


def foot(p, c):
    w = p.w
    return {'a': 225, 'e': 263, 'o': 238, 'O': 242, 'U': 244, 'u': 236,
            'i': 254, 'r': 178, 'c': 283, 'C': 287, 't': 300, 'l': 320,
            'y': w(414, 422), 'у': w(414, 422), 'ƴ': w(414, 422),
            'Ư': 219, 'ư': 213, 'Ơ': 225, 'ơ': 225, 'S': 245, 's': 243,
            'j': 422, 'ј': 422, 'ŋ': 76, 'Ŋ': 76, 'ĳ': 60, 'ђ': 101,
            'Ƒ': 357, 'ƒ': 370, 'ɣ': 444, 'p': 301, 'q': 209, 'g': 451}.get(c, 250)


def hook(p, cap):
    w = p.w
    a, b = w(143, 130), w(360, 377)
    t, inner = (958, w(905, 895)) if cap else (w(845, 858), w(784, 781))
    y, mid = (787, 871) if cap else (630, 748)
    x, r = w(217, 204), w(277, 293)
    s = Shape().M(x, y).L(x, y+13).B(x, mid-34, 288, mid-38, 288, mid-2)
    s.vh(247, inner, .62, .6).frh(w(170, 162), inner-25, .45, .72, .5)
    s.L(a, t-36).toh(251, t, .45, .5, .68).hv(b, mid+5, .59, .6)
    return s.B(b, mid-59, r, mid-61, r, y+11).L(r, y)


def singles(p, g):
    w = p.w
    for i, draw in enumerate((grave, acute, circumflex, tilde, macron, None,
                              breve, dot_above, dieresis, None, ring_, double, caron)):
        if draw:
            c = chr(0x300+i)
            g[c] = draw(p, 250, 630, False)
            g[capmark(c)] = draw(p, 250, 790 if draw == ring_ else 778, True)
    g['\u0309'], g[capmark('\u0309')] = hook(p, False), hook(p, True)
    g['\u0323'] = dot(250, -140, w(62, 76))
    g['\u0326'] = comma(p, 250)
    g['\u0327'] = cedilla(p, 250)
    g[OGONEK] = ogonek(p, 250, w(84, 114))
    g[HORN] = (Shape().M(166, 522).B(262, 524, 296, 579, w(252, 231), 666)
               .L(w(325, 327), 694).B(386, 550, 317, w(452, 417), 166, w(450, 415)))
    # Free air between the last upward flick and the tip of the horn.
    for cap in (True, False):
        tilde_name = capmark('\u0303') if cap else '\u0303'
        y = 784 if cap else 643
        g[tilde_name+'.horn' if cap else 'tilde.horn'] = fit(
            g[tilde_name], 98, y, 402, y+w(148, 164))
    g['dotlessj'] = dotlessj(p)
    g['i.dotbelow'] = ('ı', ('\u0323', 4, 0))
    g['i.ogonek'] = dotlessi(p).join(g[OGONEK].move(w(174, 192)))


def other_marks(g, p):
    w = p.w
    h = w(28, 37)
    g['\u0305'] = Shape().box(0, 709-h, 500, 709+h)
    post = g['\u030d'] = Shape().box(250-h, 630, 250+h, 835)
    g['\u030e'] = post.move(-76) + post.move(76)
    g['\u030f'] = g['\u030b'].flip(500)
    g['\u0310'] = fit(g['\u0306'], 60, 624, 440, 764) + dot(250, 818, w(49, 60))
    g['\u0311'] = g['\u0306'].turn(500, 1450)
    high = g['\u0313'] = g['\u0326'].move(0, 879)
    g['\u0312'] = high.turn(500, 1446)
    g['\u0314'] = high.flip(500)
    g['\u0315'] = high.move(145)
    g['\u031a'] = Shape().poly(279, 746, 279, 746+2*h, 438, 746+2*h,
                              438, 627, 438-2*h, 627, 438-2*h, 746)
    g['\u0316'] = fit(g['\u0300'], 132, -235, 342, -61)
    g['\u0317'] = g['\u0316'].flip(500)
    g['\u0318'] = Shape().box(132, -151-h, 332, -151+h).box(332-2*h, -244, 332, -58)
    g['\u0319'] = g['\u0318'].flip(500)
    lower_ring = ring(250, -148, 96, 98, 2*h, 2*h)
    g['\u031c'] = lower_ring.move(45).cut(Shape().box(301, -250, 490, -32))
    g['\u031d'] = Shape().box(133, -238, 367, -238+2*h).box(250-h, -216, 250+h, -60)
    g['\u031e'] = g['\u031d'].turn(500, -298)
    bar = g['\u0320'] = Shape().box(133, -148-h, 367, -148+h)
    g['\u031f'] = bar + Shape().box(250-h, -246, 250+h, -50)
    g['\u0321'] = (Shape().M(250-2*h, 17).L(250, 17, 250, -84)
                   .vh(322, -243+2*h, .64, .64).L(322, -243)
                   .hv(250-2*h, -111, .59, .58))
    g['\u0322'] = g['\u0321'].flip(500)
    g['\u0324'] = g['\u0308'].move(0, -864)
    g['\u0325'] = lower_ring


def alternates(g, p):
    # Vertical pairs at x height, horizontal pairs over a cap. Supply
    # separate sizes for the much rarer three- and four-mark clusters.
    for c in ABOVE:
        form = g[c]
        x, y, r, t = form.path().bounds
        if capmark(c) not in g:
            g[capmark(c)] = fit(form, x, 790, r, min(958, 790+t-y))
        if c == '\u0305':
            g[alternate(c, 'short')] = fit(form, 58, 677, 442, 677+t-y)
        else:
            g[alternate(c, 'short')] = fit(form, 250+(x-250)*.85, 633,
                                           250+(r-250)*.85, 633+min(t-y, 126))
        cap = g[capmark(c)]
        x, y, r, t = cap.path().bounds
        # Free accents need the same space beside a horn as the fixed
        # Vietnamese marks. Keep a right-hand comma on the right.
        width = min(r-x, 300)
        center = 250 + min(149-width/2, max(-149+width/2, (r+x)/2-250))
        g[alternate(c, 'horn')] = fit(cap, center-width/2, max(y, 786), center+width/2, t)
        for tag, center, limit in [('side', 137, 190), ('third', 93, 126), ('quarter', 70, 91)]:
            width = min(limit, r-x)
            g[alternate(c, tag)] = fit(cap, center-width/2, max(y, 803),
                                       center+width/2, min(t, 935))
    for c in BELOW:
        x, y, r, t = g[c].path().bounds
        # Beside a vertical descender preserve as much height as possible.
        # By the long curves of g and j the free space is low in the cell.
        for tag, center, limit in (('pair', 140, 181), ('tail', 250, 214),
                                   ('stem', 250, 140), ('small', 250, 84)):
            width = min(limit, r-x)
            if tag == 'small':
                low, high = -239, -239+min(94, t-y)
            else:
                low, high = y, min(t, -45)
            if c == '\u0323' and tag == 'small':
                g[alternate(c, tag)] = dot(250, -192, p.w(38, 42))
            else:
                g[alternate(c, tag)] = fit(g[c], center-width/2, low, center+width/2, high)
        # A second low mark sometimes belongs on the far side of a stem.
        g[alternate(c, 'mate')] = (alternate(c, 'small'),)
        g[alternate(c, 'inset')] = fit(g[c], 219, -226, 281, -160)


def draw(p):
    g = {}
    singles(p, g)
    other_marks(g, p)
    stacks.draw(g, p)
    alternates(g, p)
    letters = 'ǍǎǏǐǑǒǓǔǸǹḾḿṢṣӢӣӮӯ' + ''.join(chr(c) for c in range(0x1ea0, 0x1efa))
    for c in letters:
        if c in 'ẼẽỲỳ':
            continue
        base, *marks = normalize('NFD', c)
        if HORN in marks:
            base = normalize('NFC', base+HORN)
            marks.remove(HORN)
        parts = []
        if '\u0323' in marks:
            parts.append(('\u0323', foot(p, base)-250, 0))
            marks.remove('\u0323')
        if marks:
            cap = base.isupper()
            x = crown(base)
            if len(marks) == 2:
                mark = stacks.name(*marks, cap)
            else:
                mark = capmark(marks[0]) if cap else marks[0]
            if marks == ['\u0303'] and base in 'ƠơƯư':
                mark = mark+'.horn' if cap else 'tilde.horn'
                x = 179
            parts.append((mark, x-250, 0))
            if base == 'i':
                base = 'ı'
        g[c] = (base, *parts)
    return g
