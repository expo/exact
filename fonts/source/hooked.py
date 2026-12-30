"""Letters with hooks and other shapes, for Hausa, Ewe and their neighbours, with ĸ ŉ ſ.

The heads and tails have the weight of those on f and j, with a longer return."""
from compose import compose
from cyrillic import ZE
from drawing import art, box, cut, drawn, p
from frame import FAR, mirror, move

SPLIT = 565     # the head of f ends here, above its bar and below its curve
LETTERS = 'ĸŉſƁƆƉƊƐƑƒƔƘƙƲƳƴɓɔɖɗɛɣʋ'

# The top corners, then the notch, the crossing, the sides and foot of
# the loop, and the top, half-width and bottom of its counter.
GAMMA = ((16, 119, 425, 514, 530, 184, 112, 54, 162, -242, 38, 82, -176),
         (6, 160, 424, 566, 540, 224, 116, 77, 190, -246, 24, 82, -161))
CAPITAL_GAMMA = ((10, 122, 536, 632, 716, 405, 337, 58, 175, -12, 273, 91, 57),
                 (2, 166, 532, 684, 716, 438, 339, 81, 208, -12, 256, 88, 78))


def gamma(f, c, width, measures):
    """The loop is round at the foot, with a lighter join at the crossing."""
    l, a, b, r, y, notch, cross, waist, radius, low, point, eye, bottom = f.take(measures)
    x = width / 2
    outer, inner = low + 136, bottom + 68
    legs = ((l,y), (a,y), (x,notch), (b,y), (r,y), (x+waist,cross))
    loop = ((x+radius-26,cross-82, x+radius,outer+52, x+radius,outer),
            (x+radius,outer-86, x+radius*.62,low, x,low),
            (x-radius*.62,low, x-radius,outer-86, x-radius,outer),
            (x-radius,outer+52, x-radius+26,cross-82, x-waist,cross))
    counter = ((x,point), (x+eye*.77,point-(point-inner)*.46, x+eye,inner+(point-inner)*.42, x+eye,inner),
               (x+eye,inner-44, x+eye*.62,bottom, x,bottom),
               (x-eye*.62,bottom, x-eye,inner-44, x-eye,inner),
               (x-eye,inner+(point-inner)*.42, x-eye*.77,point-(point-inner)*.46, x,point))
    body = cut(p(*legs, *loop), p(*counter))
    f.add(c, width * f.narrow, move(body, 0, 0, f.narrow))


SCRIPT_V = (
    ((72, 530), (168, 530), (168, 236), (168, 118, 220, 58, 312, 58), (410, 58, 464, 130, 464, 264),
     (464, 376, 428, 448, 352, 470), (376, 541), (498, 512, 565, 410, 565, 268), (565, 98, 466, -12, 310, -12),
     (154, -12, 72, 78, 72, 232)),
    ((60, 540), (201, 540), (201, 240), (201, 138, 244, 92, 322, 92), (406, 92, 450, 152, 450, 264),
     (450, 364, 414, 424, 336, 444), (370, 551), (518, 520, 594, 418, 594, 272), (594, 98, 490, -12, 320, -12),
     (152, -12, 60, 78, 60, 236)))
CAPITAL_SCRIPT_V = (
    ((78, 716), (175, 716), (175, 289), (175, 140, 245, 60, 378, 60), (520, 60, 600, 168, 600, 350),
     (600, 502, 550, 606, 446, 644), (474, 722), (628, 672, 704, 540, 704, 356), (704, 126, 574, -12, 368, -12),
     (175, -12, 78, 89, 78, 274)),
    ((70, 716), (219, 716), (219, 300), (219, 168, 278, 100, 390, 100), (510, 100, 578, 188, 578, 350),
     (578, 484, 528, 574, 422, 610), (460, 722), (642, 674, 734, 544, 734, 358), (734, 122, 594, -12, 382, -12),
     (178, -12, 70, 92, 70, 284)))


def stroke(f, g, y, last=True):
    """The sides of the last or first stroke of g at a height."""
    slab = [part.bounds for part in f.above(f.below(g, y + 1), y).contours]
    a, _, b, _ = max(slab, key=lambda s: s[2]) if last else min(slab, key=lambda s: s[0])
    return a, b


def graft(f, g, y, piece, last=True):
    """`piece` with the stroke that it has at y made to fit that of g."""
    a, b = stroke(f, g, y, last)
    c, d = stroke(f, piece, y)
    wide = (b - a - .6) / (d - c)     # a hair narrower, so that every weight joins alike
    return move(piece, a + .3 - wide * c, 0, wide)


@drawn
def bend(f, g, y, top, spread, thick, drop, diagonal=True):
    """Carry the stem or the rising arm into a rounded hook with a downstroke."""
    a, b = stroke(f, g, y)
    low, high = stroke(f, g, y - 60)
    slope = (a - low) / 60 if diagonal else 0
    outer = (b - high) / 60 if diagonal else 0
    body = cut(g, box(a - 5, y, FAR, FAR))
    # Take both ends of the actual cut, even on a sloping arm.
    ends = [pts[-1][0] for _, pts in body.segments if pts and abs(pts[-1][1] - y) < .01]
    a, b = min(ends), max(ends)
    h = top - y
    edge = b + outer * h * .56 + spread
    x = edge - spread * .68
    under, tip = top - thick, top - drop
    inner = edge - thick * .96
    hook = p((a, y), (a + slope * h * .72, top - h * .28, x - (x - a) * .46, top, x, top),
             (x + (edge - x) * .68, top, edge, top - drop * .32, edge, tip + 14),
             (inner, tip), (inner, under - 26, x + (inner - x) * .65, under, x, under),
             (x - (x - b) * .57, under, b + outer * (h - thick) * .42, y + (h - thick) * .42, b, y))
    return body, hook


def retroflex(f):
    """The upper shoulder of d and lower shoulder of q meet a single, continuous stem."""
    d, q = f.up('d'), f.up('q')
    def outside(g):
        ring = max(g.contours, key=lambda r: r.bounds[3])
        return [tuple(v for point in pts for v in point) for _, pts in ring.segments if pts]
    upper, lower = outside(d), outside(q)
    join = next(i for i, point in enumerate(upper) if point[-1] < -11.5 and len(point) == 6
                and point[-2] < 350)
    a, b = upper[-1][0], upper[0][0]
    y = f.take((-238, -244))
    deep, thick = f.take((174, 196)), f.take((70, 96))
    x, mid, inside = b + deep, b + deep * .39, y + thick
    outline = p(upper[0], (b, -56),
                (b, inside + 34, mid - 48, inside, mid, inside),
                (mid + 44, inside, x - 32, inside + 23, x - 12, inside + 60),
                (x + 28, y + 68), (x - 4, y + 22, mid + 40, y, mid - 4, y),
                (a + 60, y, a, y + 64, a, -53), lower[3], lower[4], *upper[join + 1:])
    eye = min(d.contours, key=lambda r: r.bounds[3])
    f.add('ɖ', art['d'][0] + f.take((84, 90)), cut(outline, eye))


def hooked(f):
    take, up, add, k = f.take, f.up, f.add, f.narrow
    stem, beam = f.capital, f.beam

    compose('ĸ', art['к'][0], ('к', 0, 0))
    compose('ɛ', art['ε'][0], ('ε', 0, 0))
    compose('Ɖ', art['Đ'][0], ('Đ', 0, 0))
    tick, n = up('’').bounds, up('n').bounds
    x = tick[2] - 16 + take((62, 56)) - n[0]
    compose('ŉ', art['n'][0] + x, ('’', -16, 0), ('n', x, 0))

    # The head of f, and the tail of j.
    head = f.above(up('f'), SPLIT)
    tail = f.below(f.below(up('j'), 580), 100)

    long = up('f')
    (a, b), (l, r) = stroke(f, long, SPLIT), stroke(f, long, 440)
    shaft = p((l + .3, 439), (a + .3, SPLIT + 1), (b - .3, SPLIT + 1), (r - .3, 439))
    add('ſ', art['f'][0] - take((24, 28)), head, shaft, f.below(long, 440))
    if f.lean:
        # The f of an italic has a tail, so this one has the wide tail of g.
        swing = min(f.below(up('g'), 60).contours, key=lambda part: part.bounds[1])
        room = take((60, 70))
        add('ƒ', art['f'][0] + room, *(move(g, room) for g in (f.above(long, 20), graft(f, long, 40, swing))))
    else:
        add('ƒ', art['f'][0], long, graft(f, f.above(long, 60), 90, tail))

    for c, base in ('ɓ', 'b'), ('ɗ', 'd'), ('ƙ', 'k'):
        body, hook = bend(f, up(base), 580, take((814, 820)), take((180, 196)),
                          take((70, 96)), take((150, 166)), False)
        add(c, art[base][0] + (take((54, 48)) if c == 'ɗ' else 0), body, hook)
    retroflex(f)
    for c, base in ('ƴ', 'y'), ('Ƙ', 'K'), ('Ƴ', 'Y'):
        lower = c == 'ƴ'
        body, hook = bend(f, up(base), 382 if lower else 534, take((686, 704)) if lower else take((812, 820)),
                          take((164, 186)), take((72, 100)), take((173, 186)))
        add(c, hook.bounds[2] + take((38, 32)), body, hook)

    # The head of these turns to the left and hangs.
    for letter, base in 'ƁB', 'ƊD':
        g = up(base)
        left = g.bounds[0]
        out, low, thick = take((166, 202)) * k, take((518, 502)), take((78, 116))
        x, inner = left - out, 716 - beam
        hook = p((left + stem, 716), (left - 20, 716), (left - .72 * out, 716, x, 676, x, 604), (x, low), (x + thick, low),
                 (x + thick, inner - 44), (x + thick, inner - 10, x + thick + .3 * (left - x - thick), inner,
                  left - 8, inner),
                 (left + stem, inner))
        room = out - left + take((26, 22))
        add(letter, art[base][0] + room, *(move(part, room) for part in (g, hook)))

    g = up('F')
    grown = graft(f, f.above(g, 60), 90, move(tail, 0, 0, 1))
    room = take((30, 36))
    add('Ƒ', art['F'][0] + room, *(move(part, room) for part in (f.above(g, 60), grown)))

    for letter, base in 'ɔc', 'ƆC':
        add(letter, art[base][0], mirror(up(base), art[base][0]))
    w = take((612, 652)) * k
    add('Ɛ', w, mirror(f.draw(ZE), w))
    gamma(f, 'ɣ', take((530, 572)), GAMMA)
    gamma(f, 'Ɣ', take((642, 686)), CAPITAL_GAMMA)
    add('ʋ', take((610, 632)) * k, f.draw(SCRIPT_V))
    add('Ʋ', take((758, 780)) * k, f.draw(CAPITAL_SCRIPT_V))
