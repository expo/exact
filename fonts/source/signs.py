"""Signs of text and arithmetic, spaces, and accents that stand alone."""
from accents import AT, CEDILLA, DOTS, MACRON
from compose import compose
from drawing import art, box, cut, p
from frame import mirror, move
from hooked import SPLIT, stroke

LETTERS = '¦§¨¬\u00ad¯´¶¸\u2002\u2003\u2007\u2008\u2009\u200a\u202f‐‑―†‡′″Ω∂∆∏∑√∞∫≈≠≤≥'

SECTION = (
    ((462, 684), (434, 616), (388, 646, 336, 662, 280, 662), (212, 662, 172, 634, 172, 588),
     (172, 536, 226, 508, 308, 472), (426, 420, 498, 372, 498, 286), (498, 216, 452, 164, 366, 132), (322, 186),
     (384, 210, 412, 242, 412, 276), (412, 322, 366, 350, 266, 394), (148, 446, 84, 494, 84, 582),
     (84, 676, 164, 730, 288, 730), (354, 730, 412, 714, 462, 684)),
    ((500, 680), (460, 582), (414, 612, 358, 630, 300, 630), (244, 630, 210, 610, 210, 576),
     (210, 536, 262, 512, 340, 478), (462, 424, 544, 372, 544, 278), (544, 200, 492, 144, 394, 108), (336, 194),
     (396, 218, 420, 242, 420, 270), (420, 308, 374, 336, 270, 382), (142, 438, 72, 488, 72, 584),
     (72, 684, 164, 734, 308, 734), (380, 734, 446, 716, 500, 680)))
PILCROW = (
    ((262, 716), (524, 716), (524, -112), (452, -112), (452, 648), (376, 648), (376, -112), (304, -112), (304, 316),
     (262, 316), (128, 316, 40, 396, 40, 516), (40, 636, 128, 716, 262, 716)),
    ((280, 716), (584, 716), (584, -116), (486, -116), (486, 624), (414, 624), (414, -116), (316, -116), (316, 306),
     (280, 306), (134, 306, 34, 388, 34, 511), (34, 634, 134, 716, 280, 716)))
PRODUCT = (((60, -112), (60, 716), (716, 716), (716, -112), (620, -112), (620, 642), (156, 642), (156, -112)),
           ((50, -112), (50, 716), (742, 716), (742, -112), (596, -112), (596, 614), (196, 614), (196, -112)))
SUM = (
    ((36, -112), (36, -46), (330, 312), (48, 650), (48, 716), (576, 716), (576, 642), (180, 642), (444, 316),
     (166, -38), (596, -38), (596, -112)),
    ((28, -112), (28, -14), (296, 306), (40, 620), (40, 716), (604, 716), (604, 614), (238, 614), (472, 312),
     (222, -10), (622, -10), (622, -112)))
ROOT = (
    ((14, 338), (152, 394), (276, 128), (440, 800), (636, 800), (636, 730), (496, 730), (316, -20), (244, -20),
     (114, 306), (38, 274)),
    ((8, 342), (174, 408), (290, 186), (438, 800), (662, 800), (662, 702), (522, 702), (352, -20), (240, -20),
     (110, 282), (44, 254)))
INFINITY = (
    ((430, 366), (482, 432, 552, 468, 632, 468), (742, 468, 818, 398, 818, 299), (818, 200, 742, 130, 632, 130),
     (552, 130, 482, 166, 430, 232), (378, 166, 308, 130, 228, 130), (118, 130, 42, 200, 42, 299),
     (42, 398, 118, 468, 228, 468), (308, 468, 378, 432, 430, 366)),
    ((456, 380), (508, 450, 584, 490, 670, 490), (792, 490, 878, 414, 878, 300), (878, 186, 792, 110, 670, 110),
     (584, 110, 508, 150, 456, 220), (404, 150, 328, 110, 242, 110), (120, 110, 34, 186, 34, 300),
     (34, 414, 120, 490, 242, 490), (328, 490, 404, 450, 456, 380)))
INFINITY_EYE = (
    ((382, 299), (342, 362, 290, 398, 230, 398), (164, 398, 120, 360, 120, 299), (120, 238, 164, 200, 230, 200),
     (290, 200, 342, 236, 382, 299)),
    ((390, 300), (356, 358, 308, 390, 250, 390), (186, 390, 146, 356, 146, 300), (146, 244, 186, 210, 250, 210),
     (308, 210, 356, 242, 390, 300)))
AT_MOST = (
    ((63, 400), (542, 584), (542, 505), (158, 363), (542, 221), (542, 142), (63, 326)),
    ((52, 432), (588, 636), (588, 526), (196, 382), (588, 238), (588, 128), (52, 332)))
PRIME = (((108, 716), (204, 716), (118, 470), (52, 470)), ((106, 716), (242, 716), (134, 440), (44, 440)))
# An arm of the dagger, as one of the asterisk.
ARM = (((-24, -10), (-37, 190), (37, 190), (24, -10)), ((-34, -10), (-54, 196), (54, 196), (34, -10)))

SPACES = {'\u2002': 500, '\u2003': 1000, '\u2007': 600, '\u2009': 167, '\u202f': 167, '\u200a': 83}


def spaces(f):
    for c, width in SPACES.items():
        f.add(c, width)
    f.add('\u2008', art['.'][0])


def standing(f):
    """Accents and strokes that stand alone."""
    w, g = art['`'][0], f.up('`')
    f.add('´', w, mirror(g, w))
    for c, mark, width in ('¨', DOTS, w + 40), ('¯', MACRON, w + 70), ('¸', CEDILLA, w):
        compose(c, width, (mark, width / 2 - AT, 0))
    for c, like in '\u00ad-', '‐-', '‑-', '―—', '\u2126Ω', '∆Δ':
        compose(c, art[like][0], (like, 0, 0))
    a, low, b, high = f.up('|').bounds
    f.add('¦', art['|'][0], box(a, low, b, 208), box(a, 368, b, high))


def text_signs(f):
    take, add, draw, k = f.take, f.add, f.draw, f.narrow
    w = take((582, 616)) * k
    half = draw(SECTION)
    add('§', w, half, move(half, w, 598, -1, -1))
    add('¶', take((608, 654)) * k, draw(PILCROW))
    w = take((232, 268)) * k
    prime = draw(PRIME)
    add('′', w, prime)
    step = take((158, 196)) * k
    add('″', w + step, prime, move(prime, step))

    # The arms of a dagger widen to their ends.
    arm = draw(ARM)
    x, y = take((226, 250)) * k, take((500, 492))
    up, side = move(arm, x, y, k), arm.transform(0, -1, 1, 0, x, y)
    long = move(arm, x, y, -k, take((-3.1, -3.0)))
    add('†', 2 * x, up, side, mirror(side, 2 * x), long)
    both = up, side, mirror(side, 2 * x)
    waist = take((25, 36)) * k
    add('‡', 2 * x, *both, *(move(part, 0, 642, 1, -1) for part in both), box(x - waist, 642 - y, x + waist, y))


def arithmetic(f):
    take, up, add, draw, k = f.take, f.up, f.add, f.draw, f.narrow
    w = art['−'][0]
    minus = up('−')
    a, low, b, high = minus.bounds
    t, axis = high - low, (high + low) / 2
    add('¬', w, minus, box(b - take((74, 104)), axis - take((168, 180)), b, high))
    # Two full tildes run darker than the adjacent horizontal operators.
    wave = move(up('~'), 0, 0, 1, take((.87, .91)))
    rise = take((98, 112))
    level = axis - (wave.bounds[1] + wave.bounds[3]) / 2
    add('≈', w, *(move(wave, 0, level + y, 1, 1) for y in (-rise, rise)))
    tilt, over = take((104, 104)), take((276, 300))
    half = take((36, 48))
    add('≠', w, up('='), p((w / 2 - tilt - half, axis - over), (w / 2 + tilt - half, axis + over),
                           (w / 2 + tilt + half, axis + over), (w / 2 - tilt + half, axis - over)))
    less = draw(AT_MOST)
    foot = box(a, 0, b, t)
    add('≤', w, less, foot)
    add('≥', w, mirror(less, w), foot)

    w = art['6'][0]
    add('∂', w, mirror(up('6'), w))
    add('∏', take((776, 792)) * k, draw(PRODUCT))
    add('∑', take((628, 654)) * k, draw(SUM))
    add('√', take((650, 676)) * k, draw(ROOT))
    w = take((860, 912)) * k
    eye = draw(INFINITY_EYE)
    add('∞', w, cut(cut(draw(INFINITY), eye), mirror(eye, w)))

    # ∫ has the head of f and the tail of j.
    head, tail = f.above(up('f'), SPLIT), f.below(up('j'), 100)
    (l, r), (c, d) = stroke(f, head, SPLIT + 1), stroke(f, tail, 90)
    wide = (r - l - 1.2) / (d - c)
    tail = move(tail, l + .6 - wide * c, 0, wide)
    room = take((44, 40)) - tail.bounds[0]
    shaft = box(l + .3, 90, r - .3, SPLIT + 2)
    add('∫', room + head.bounds[2] + (76 if f.lean else 30), *(move(part, room) for part in (head, shaft, tail)))


def signs(f):
    spaces(f)
    standing(f)
    text_signs(f)
    arithmetic(f)
