"""Cyrillic letters of Kazakh, Kyrgyz, Tatar and Tajik. Tails hang as those of Ц and ц do, and bars
have the weight of a crossbar."""
from accents import AT, CAPITAL, MACRON, SMALL, middle, sized
from compose import compose
from drawing import art, box, p
from frame import move
from hooked import stroke

LETTERS = 'ҒғҖҗҚқҢңҮүҰұҲҳҶҷҺһӘәӢӣӨөӮӯ'

# ү stands on a stem as Y does, one that goes below the line.
STRAIGHT_U = (
    ((16, 530), (120, 530), (272, 176), (430, 530), (516, 530), (318, 96), (318, -238), (222, -238), (222, 96)),
    ((8, 540), (164, 540), (294, 236), (426, 540), (568, 540), (361, 108), (361, -244), (220, -244), (220, 108)))


def steppe(f):
    take, up, add, k = f.take, f.up, f.add, f.narrow

    for c, like in 'ҮY', 'һh', 'ӘƏ', 'әə':
        compose(c, art[like][0], (like, 0, 0))
    for c, like in 'ӢИ', 'ӣи', 'ӮУ', 'ӯу':
        mark = sized(MACRON, CAPITAL if c.isupper() else SMALL)
        compose(c, art[like][0], (like, 0, 0), (mark, middle(f, up(like)) - AT, 0))

    def tailed(c, base, out):
        """A tail under the last foot of `base`, `out` to the right of it."""
        g = up(base)
        s, b, drop = ((f.capital, f.beam, take((-150, -156))) if c.isupper() else
                      (f.stem, f.bar, take((-128, -134))))
        x = stroke(f, g, 1)[1]
        end = x + out * k
        add(c, art[base][0] + (end - x) - take((28, 24)), g, box(x - .7 * s, 0, end, b), box(end - .92 * s, drop, end, b))

    for c, base in 'ҢН', 'ҶЧ':
        tailed(c, base, take((70, 62)))
        tailed(c.lower(), base.lower(), take((70, 62)))
    for c, base in 'ҖЖ', 'ҚК', 'ҲХ':
        tailed(c, base, take((44, 36)))
        tailed(c.lower(), base.lower(), take((42, 36)))

    # A bar through the stem, in the middle.
    g = up('Г')
    left = stroke(f, g, 300, False)[0]
    room = take((40, 42))
    bar = box(left - take((78, 72)), 312, left + take((330, 356)) * k, 312 + f.beam)
    add('Ғ', art['Г'][0] + room, move(g, room), move(bar, room))
    g = up('г')
    if f.lean:      # through the spine of the handwritten one
        x = middle(f, g)
        half, room = take((284, 310)), take((76, 72))
        bar = box(x - half, 270 - .52 * f.bar, x + half, 270 + .52 * f.bar)
        add('ғ', art['г'][0] + 2 * room, move(g, room), move(bar, room))
    else:
        left = stroke(f, g, 200, False)[0]
        add('ғ', art['г'][0] + 26, move(g, 26), move(
            box(left - take((62, 58)), 224, left + take((236, 256)), 224 + f.bar), 26))

    g = up('Y')
    x, half = middle(f, f.below(g, 100)), take((196, 214)) * k
    add('Ұ', art['Y'][0], g, box(x - half, take((146, 128)), x + half, take((146, 128)) + f.beam * .94))
    g = f.draw(STRAIGHT_U)
    w = take((532, 574)) * k
    add('ү', w, g)
    x, half = middle(f, f.below(g, 0)), take((170, 190)) * k
    add('ұ', w, g, box(x - half, -20, x + half, -20 + f.bar))

    # Turn Ч about, then lift the entire arch (both edges) just above һ.
    g, w = up('Ч'), art['Ч'][0]
    arch = move(g, w, 716, -1, -1)
    shoulder = max(y for _, pts in arch.segments for _, y in pts if 0 < y < 716)
    lift = f.x + 34 - shoulder
    add('Һ', w, p(*(tuple(v for x, y in pts for v in (x, y + lift if 0 < y < 716 else y))
                    for _, pts in arch.segments if pts)))

    for c, base, y, b in ('Ө', 'О', 358, f.beam * .94), ('ө', 'о', take((265, 270)), take((57, 66))):
        g = up(base)
        l, r = stroke(f, g, y, False)[1], stroke(f, g, y)[0]
        add(c, art[base][0], g, box(l - 20, y - b / 2, r + 20, y + b / 2))
