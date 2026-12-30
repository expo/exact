"""Arrows, the signs of keys, and shapes.

These stay upright in an italic: they point and count, and lean with nothing. Arrows and keys are
drawn in one stroke, which has the weight of + and −, and arrows run along the same axis."""
from math import cos, pi, sin

from drawing import box, cut, merge, oval, p, put
from frame import mirror, move, tidy

LETTERS = '←↑→↓↔↕↖↗↘↙↩↪↵⇥⇧⇪⌃⌘⌥⌫⎋⏎⏏␣■□▲▼◆○●★☆♥✓✗'
AXIS = 299
ROOT = 2 ** .5

HEART = (
    ((290, 6), (106, 156, 30, 252, 30, 366), (30, 462, 98, 532, 184, 532), (230, 532, 268, 510, 290, 470),
     (312, 510, 350, 532, 396, 532), (482, 532, 550, 462, 550, 366), (550, 252, 474, 156, 290, 6)),
    ((302, -2), (112, 152, 28, 250, 28, 370), (28, 472, 100, 544, 190, 544), (238, 544, 278, 520, 302, 478),
     (326, 520, 366, 544, 414, 544), (504, 544, 576, 472, 576, 370), (576, 250, 492, 152, 302, -2)))
# The long stroke of ✓ rises above the lowercase. That of ✗ does too, which tells it from x.
CHECK = (
    ((36, 252), (110, 302), (220, 138), (474, 590), (546, 552), (250, 22), (190, 22)),
    ((26, 254), (130, 326), (238, 176), (474, 606), (580, 548), (282, 12), (202, 12)))


class Pointers:
    def __init__(self, f):
        self.take = f.take
        self.t = f.take((68, 94))       # the stroke of an arrow
        self.key = f.take((62, 84))     # and that of a key

    def add(self, c, width, *paths):
        put(c, width, tidy(merge(*paths)))

    def head(self, x, y, reach, t):
        """A head whose tip points right at x, y. Its arms reach that far up and down."""
        a, b = t / ROOT, t * ROOT
        return p((x, y), (x - reach, y + reach), (x - reach - a, y + reach - a), (x - b, y),
                 (x - reach - a, y - reach + a), (x - reach, y - reach))

    def right(self, x, y, start, reach, t):
        """A stroke from `start` to a tip at x."""
        return self.head(x, y, reach, t), box(start, y - t / 2, x - .8 * t, y + t / 2)


def sloping(x, y, u, v, thick):
    """A straight stroke from x, y to u, v."""
    long = ((u - x) ** 2 + (v - y) ** 2) ** .5
    a, b = (v - y) / long * thick / 2, (u - x) / long * thick / 2
    return p((x - a, y + b), (u - a, v + b), (u + a, v - b), (x + a, y - b))


def arrows(q):
    take, t = q.take, q.t
    reach = take((206, 226))
    w = take((880, 920))
    side = 56
    tip = w - side
    right = q.right(tip, AXIS, side, reach, t)
    q.add('→', w, *right)
    q.add('←', w, *(mirror(part, w) for part in right))
    wide = take((960, 1010))
    start = wide / 2 - 20
    half = q.right(wide - side, AXIS, start, reach, t)
    q.add('↔', wide, *half, *(mirror(part, wide) for part in half))

    # All three vertical arrows span baseline to cap height. Turn about
    # a fixed origin, then centre each weight in its own advance.
    tall = take((560, 610))
    def upright(parts):
        return [move(part.transform(0, 1, -1, 0, AXIS, 0), tall / 2) for part in parts]

    up = upright(q.right(716, AXIS, 0, reach, t))
    q.add('↑', tall, *up)
    q.add('↓', tall, *(move(part, 0, 716, 1, -1) for part in up))
    upper = upright(q.right(716, AXIS, 338, reach, t))
    q.add('↕', tall, *upper, *(move(part, 0, 716, 1, -1) for part in upper))

    # Aslant, the arms of the head lie along the line and the stem.
    wide = take((700, 740))
    size, arm = take((500, 530)), take((330, 356))
    x, y = (wide + size) / 2, AXIS + size / 2
    a = t / ROOT
    slant = (p((x - size, y - size + a), (x - size + a, y - size), (x - .4 * a, y - 1.4 * a), (x - 1.4 * a, y - .4 * a)),
             box(x - arm, y - t, x, y), box(x - t, y - arm, x, y))
    for c, sx, sy in ('↗', 1, 1), ('↖', -1, 1), ('↘', 1, -1), ('↙', -1, -1):
        q.add(c, wide, *(move(part, wide * (sx < 0), 2 * AXIS * (sy < 0), sx, sy) for part in slant))

    # A turn from one line to the other, as wide outside as the arrow is high.
    low, high = AXIS - take((160, 166)), AXIS + take((160, 166))
    bend = (high - low) / 2 + t / 2
    turn = w - side - bend
    back = cut(cut(oval(turn - bend, AXIS - bend, turn + bend, AXIS + bend),
                   oval(turn - bend + t, AXIS - bend + t, turn + bend - t, AXIS + bend - t)),
               box(0, 0, turn, 900))
    small = take((180, 196))
    hooked = [mirror(part, w) for part in q.right(w - side, low, w - turn - 1, small, t)]
    hooked += [back, box(take((330, 340)), high - t / 2, turn + 1, high + t / 2)]
    # Centre the outside of the turn and the bottom of the head about the axis.
    hooked = [move(part, 0, small / 2 - t / 4 + 12) for part in hooked]
    q.add('↩', w, *hooked)
    q.add('↪', w, *(mirror(part, w) for part in hooked))

    w = take((820, 860))
    low = take((190, 196))
    q.add('↵', w, *(mirror(part, w) for part in q.right(w - side, low, side, small, t)),
          box(w - side - t, low - t / 2, w - side, take((580, 590))))
    w = take((880, 930))
    q.add('⇥', w, *q.right(w - side - t - take((30, 26)), AXIS, side, take((190, 208)), t),
          box(w - side - t, AXIS - take((230, 250)), w - side, AXIS + take((230, 250))))


def outline(shape, inside):
    return cut(p(*shape), p(*inside))


def keys(q):
    take, t = q.take, q.key
    middle = 340        # of the signs that stand beside capitals

    def shift_key(low, w=take((760, 790))):
        """⇧ standing on `low`, with its foot open to the inside."""
        x, top, out = w / 2, 704, w / 2 - 44
        neck, fold = take((168, 180)), top - out * .98
        d = t * ROOT
        return outline(
            ((x, top), (x + out, fold), (x + neck, fold), (x + neck, low), (x - neck, low), (x - neck, fold), (x - out, fold)),
            ((x, top - d), (x + out - t * (1 + ROOT), fold + t), (x + neck - t, fold + t), (x + neck - t, low + t),
             (x - neck + t, low + t), (x - neck + t, fold + t), (x - out + t * (1 + ROOT), fold + t)))

    w = take((760, 790))
    q.add('⇧', w, shift_key(0))
    neck = take((168, 180))
    q.add('⇪', w, shift_key(take((170, 186))), box(w / 2 - neck, 0, w / 2 + neck, take((78, 100))))

    w, reach = take((620, 650)), take((226, 238))
    chevron = q.head(0, 0, reach, q.t).transform(0, 1, -1, 0, w / 2, take((610, 620)))
    q.add('⌃', w, chevron)

    # Four rings at the corners of a square, whose sides they carry on.
    inner, r = take((112, 118)), take((103, 107))
    w = 2 * (inner + 2 * r + t / 2 + 44)
    x, y = w / 2, 350
    corner = inner + r
    parts = []
    for a, b in (1, 1), (1, -1), (-1, 1), (-1, -1):
        u, v = x + a * corner, y + b * corner
        ring = cut(oval(u - r - t / 2, v - r - t / 2, u + r + t / 2, v + r + t / 2),
                   oval(u - r + t / 2, v - r + t / 2, u + r - t / 2, v + r - t / 2))
        inside = box(min(u, u - 400 * a), min(v, v - 400 * b), max(u, u - 400 * a), max(v, v - 400 * b))
        parts.append(cut(ring, inside))
    for s in (-1, 1):
        parts.append(box(x + s * inner - t / 2, y - corner - 1, x + s * inner + t / 2, y + corner + 1))
        parts.append(box(x - corner - 1, y + s * inner - t / 2, x + corner + 1, y + s * inner + t / 2))
    q.add('⌘', w, *parts)

    w = take((840, 880))
    top, low = 616, 84
    a, b = take((262, 268)), w - take((290, 296))
    slope = t * .62
    q.add('⌥', w, p((52, top - t), (52, top), (a + slope, top), (b + slope * .9, low + t), (w - 52, low + t), (w - 52, low),
                    (b - slope * .1, low), (a - slope * .1, top - t)),
          box(take((500, 520)), top - t, w - 52, top))

    # A key that points left, with a cross in it.
    w = take((1000, 1050))
    half, nose = take((250, 262)), take((270, 280))
    l, r = 48, w - 56
    d = t * 1.42
    body = outline(
        ((l, middle), (l + nose, middle + half), (r, middle + half), (r, middle - half), (l + nose, middle - half)),
        ((l + d, middle), (l + nose + t * .44, middle + half - t), (r - t, middle + half - t), (r - t, middle - half + t),
         (l + nose + t * .44, middle - half + t)))
    x = (l + nose * .62 + r) / 2
    arm, a = take((104, 104)), t * .9 / ROOT
    cross = [p((x - arm - a, y0 - s * arm), (x - arm, y0 - s * (arm + a)), (x + arm + a, y0 + s * arm), (x + arm, y0 + s * (arm + a)))
             for y0 in (middle,) for s in (1, -1)]
    q.add('⌫', w, body, *cross)

    # A ring open at the upper left, where an arrow leaves it.
    size = take((318, 330))
    w = 2 * (size + 56)
    x, y = w / 2, 330
    ring = cut(oval(x - size, y - size, x + size, y + size), oval(x - size + t, y - size + t, x + size - t, y + size - t))
    ring = cut(ring, box(x - 700, y, x, y + 700))
    tip, arm, a = size * .98, take((226, 240)), t / ROOT
    u, v = x - tip, y + tip
    q.add('⎋', w, ring, box(u, v - t, u + arm, v), box(u, v - arm, u + t, v),
          p((x + 40 - a, y - 40 - a), (x + 40, y - 40), (u + 1.4 * a, v - .4 * a), (u + .4 * a, v - 1.4 * a)))

    # ⏎ is ↵ with room inside.
    w = take((900, 940))
    l, r = 48, w - 56
    y, half, pipe, nose = take((258, 276)), take((262, 290)), take((100, 124)), take((286, 316))
    top = take((650, 664))
    d = t * 1.48
    rise = (nose - t - d) * half / nose     # of the room in the head
    q.add('⏎', w, outline(
        ((l, y), (l + nose, y + half), (l + nose, y + pipe), (r - 2 * pipe, y + pipe), (r - 2 * pipe, top), (r, top),
         (r, y - pipe), (l + nose, y - pipe), (l + nose, y - half)),
        ((l + d, y), (l + nose - t, y + rise), (l + nose - t, y + pipe - t),
         (r - 2 * pipe + t, y + pipe - t), (r - 2 * pipe + t, top - t), (r - t, top - t), (r - t, y - pipe + t),
         (l + nose - t, y - pipe + t), (l + nose - t, y - rise))))

    w = take((760, 780))
    q.add('⏏', w, p((56, 236), (w / 2, 616), (w - 56, 236)), box(56, 60, w - 56, take((144, 156))))

    w = 600
    q.add('␣', w, box(48, -136, w - 48, -136 + t), box(48, -136, 48 + t, 40), box(w - 48 - t, -136, w - 48, 40))


def shapes(q):
    """Bullets and marks. Their middle is that of the lowercase."""
    take, t = q.take, q.take((58, 78))
    y = take((265, 270))

    def framed(c, hollow, w, draw, inside):
        shape = draw(0)
        q.add(c, w, shape)
        q.add(hollow, w, cut(shape, draw(inside)))

    half = take((222, 230))
    w = 2 * half + 108
    framed('■', '□', w, lambda d: box(w / 2 - half + d, y - half + d, w / 2 + half - d, y + half - d), t)
    size = take((250, 260))
    v = 2 * size + 96
    framed('●', '○', v, lambda d: oval(v / 2 - size + d, y - size + d, v / 2 + size - d, y + size - d), t)
    w = take((600, 620))
    up = p((40, 24), (w / 2, take((528, 540))), (w - 40, 24))
    q.add('▲', w, up)
    q.add('▼', w, move(up, 0, 2 * y, 1, -1))
    size = take((288, 298))
    w = 2 * size + 80
    q.add('◆', w, p((w / 2 - size, y), (w / 2, y + size), (w / 2 + size, y), (w / 2, y - size)))

    size = take((306, 316))
    w = 2 * size + 60

    def star(d):
        points = []
        for i in range(10):
            r = (size - d * 3.0) if i % 2 == 0 else (size * .42 - d * 1.12)
            points.append((w / 2 + r * sin(i * pi / 5), y - 18 + r * cos(i * pi / 5)))
        return p(*points)

    framed('★', '☆', w, star, take((46, 59)))
    q.add('♥', take((580, 604)), p(*take(HEART)))
    q.add('✓', take((574, 600)), p(*take(CHECK)))
    q.add('✗', take((566, 606)), sloping(*take(((118, -14, 480, 598, 80), (126, -8, 492, 608, 118)))),
          sloping(*take(((62, 446, 462, -4, 76), (72, 456, 496, 0, 110)))))


def pointers(f):
    q = Pointers(f)
    arrows(q)
    keys(q)
    shapes(q)
