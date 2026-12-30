"""Currency signs. Those made from a letter keep its shape, and their bars are as light as those of
€ and ¥. The guarani and cedi have a full stroke."""
from drawing import art, box, cut, oval, p
from echo import echo
from frame import move
from hooked import stroke

LETTERS = '¢¤₡₦₩₪₫₱₲₵₸₹₺₾₿'

SHEQEL = (
    ((84, 0), (84, 716), (318, 716), (468, 716, 542, 636, 542, 492), (542, 226), (456, 226), (456, 490),
     (456, 594, 412, 644, 312, 644), (170, 644), (170, 0)),
    ((74, 0), (74, 716), (326, 716), (490, 716, 570, 636, 570, 486), (570, 226), (447, 226), (447, 482),
     (447, 574, 408, 616, 318, 616), (197, 616), (197, 0)))
RUPEE = (
    ((48, 716), (232, 716), (388, 716, 474, 640, 474, 520), (474, 396, 384, 320, 236, 312), (506, 0), (386, 0),
     (100, 324), (100, 382), (206, 382), (314, 382, 376, 430, 376, 520), (376, 606, 318, 650, 226, 650), (48, 650)),
    ((38, 716), (246, 716), (420, 716, 520, 636, 520, 510), (520, 386, 432, 304, 280, 294), (546, 0), (376, 0),
     (92, 306), (92, 394), (218, 394), (324, 394, 378, 432, 378, 510), (378, 588, 322, 624, 236, 624), (38, 624)))
LIRA = (
    ((190, 0), (190, 716), (286, 716), (286, 72), (428, 78, 502, 170, 502, 324), (598, 324), (598, 112, 482, 0, 262, 0)),
    ((178, 0), (178, 716), (320, 716), (320, 104), (436, 112, 496, 188, 496, 316), (638, 316),
     (638, 116, 508, 0, 268, 0)))
LARI = (
    ((58, 0), (58, 70), (196, 70), (106, 116, 52, 200, 52, 304), (52, 468, 166, 578, 322, 578),
     (478, 578, 592, 468, 592, 304), (496, 304), (496, 418, 428, 508, 322, 508), (216, 508, 148, 418, 148, 304),
     (148, 158, 232, 70, 362, 70), (588, 70), (588, 0)),
    ((48, 0), (48, 98), (164, 98), (84, 142, 40, 216, 40, 312), (40, 480, 164, 592, 334, 592),
     (504, 592, 628, 480, 628, 304), (486, 304), (486, 414, 426, 490, 334, 490), (242, 490, 182, 414, 182, 312),
     (182, 178, 262, 98, 384, 98), (622, 98), (622, 0)))


def peso(f):
    """A deeper bowl makes room for three bands of white around two light bars."""
    take, k = f.take, f.narrow
    a, b, r = take(((116, 213, 630), (112, 251, 676)))
    x, y, bar = take((363, 380)), 451, take((70, 87))
    end, t = r - take((100, 140)), take((46, 53))
    outside = p((a, 0), (a, 716), (x, 716), (r-94, 716, r, 619, r, y),
                (r, 283, r-94, 186, x, 186), (b, 186), (b, 0))
    inside = p((b, 186+bar), (x-16, 186+bar), (end-66, 186+bar, end, 326, end, y),
               (end, 576, end-66, 716-bar, x-16, 716-bar), (b, 716-bar))
    bars = [box(32, level-t/2, r+82, level+t/2) for level in (y-69, y+69)]
    f.add('₱', (r+133)*k, *(move(g, 0, 0, k) for g in (cut(outside, inside), *bars)))


def currency(f):
    take, up, add, k = f.take, f.up, f.add, f.narrow
    line = take((56, 66))       # the weight of a bar

    def ticks(g, *xs, up_to=84, wide=take((66, 92))):
        """Short strokes above and below the letter."""
        _, low, _, high = g.bounds
        over = take((22, 30))
        return [box(x - wide / 2, y, x + wide / 2, y + up_to + over) for x in xs for y in (high - over, low - up_to)]

    # Lighten the letters under the bars in the stronger weights. Leave
    # a full sidebearing beyond the ends, including before round figures.
    for c, base, stretch in (('₦', 'N', 1.04), ('₩', 'W', 1)):
        _, g = echo(f, 'upper', base, (0, .79), stretch, 1)
        a, _, b, _ = g.bounds
        over = 58 if c == '₦' else 12
        left = take((36, 32))
        end = left + 2*over + b-a
        t = take((50, 58))
        add(c, end + take((52, 48)), move(g, left+over-a),
            *(box(left, level-t/2, end, level+t/2) for level in (274, 442)))

    peso(f)
    g = up('c')
    add('¢', art['c'][0], g, *ticks(g, take((316, 334)) * k))
    for c, base, x in ('₵', 'C', (355, 370)), ('₲', 'G', (424, 438)):
        centre, t = take(x) * k, take((59, 77))
        add(c, art[base][0], up(base), box(centre - t/2, -84, centre + t/2, 800))
    g = up('B')
    add('₿', art['B'][0] + take((10, 21)), g,
        *ticks(g, take((248, 236)) * k, take((376, 404)) * k, wide=take((64, 88))))

    g = up('C')
    thin = take((58, 74))
    lines = [p((x - 100, -78), (x + 78, 794), (x + 78 + thin, 794), (x - 100 + thin, -78)) for x in take(((336, 470), (344, 498)))]
    add('₡', art['C'][0], g, *(move(part, 0, 0, k) for part in lines))

    # The dong sign is a small đ on a line.
    g = up('đ')
    a, _, b, _ = g.bounds
    add('₫', art['đ'][0], g, box(a + 26, -138 - line / 2, b - take((58, 48)), -138 + line / 2))

    w = art['T'][0]
    g = up('T')
    a, _, b, _ = g.bounds
    l, r = stroke(f, g, 300)
    bar, low = take((70, 86)), take((500, 454))
    add('₸', w, box(a, 716 - bar, b, 716), box(a, low, b, low + bar), box(l, 0, r, 500))

    w = take((780, 806)) * k
    g = f.draw(SHEQEL)
    add('₪', w, g, move(g, w, 716, -1, -1))
    top, bar = take((650, 624)), take((62, 84))
    add('₹', take((582, 616)) * k, f.draw(RUPEE), *(
        box(48 * k, y, take((546, 582)) * k, y + t) for y, t in ((top, 716 - top), (take((492, 470)), bar))))
    tilt = [p(*((x * k, y + low) for x, y in ((52, 0), (52, high), (430, high + 132), (430, 132))))
            for high in (take((62, 79)),) for low in take(((430, 278), (436, 268)))]
    add('₺', take((640, 676)) * k, f.draw(LIRA), *tilt)
    post = take((54, 66))
    add('₾', take((644, 668)) * k, f.draw(LARI), *(
        box(x * k - post / 2, take((318, 316)), x * k + post / 2, 716) for x in take(((244, 400), (248, 420)))))

    # ¤ is a ring with a ray at each corner.
    size, t = take((186, 206)), take((64, 90))
    x, y = 310 * k, 346
    ring = cut(oval(x - size, y - size, x + size, y + size), oval(x - size + t, y - size + t, x + size - t, y + size - t))
    reach, half = size + take((92, 90)), t * .46
    rays = [p(*((x + a * s, y + b * z) for a, b in (
        (size * .6 - half, size * .6 + half), (reach * .8 - half, reach * .8 + half), (reach * .8 + half, reach * .8 - half),
        (size * .6 + half, size * .6 - half)))) for s in (-1, 1) for z in (-1, 1)]
    add('¤', 620 * k, ring, *rays)
