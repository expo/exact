"""Signs for documents and apps: references, primes, arrows, shapes that sit with the small letters, and more keys."""
from math import cos, pi, sin

from extra.european import called
from extra.keys import arrow, quarter, T as LINE
from extra.outline import box, flip, Hole, scale, shift, turn
from extra.parts import CAP, X

SAME = {0xAD: 'hyphen', 0xAF: 'macron.mark', 0x2010: 'hyphen', 0x2011: 'hyphen', 0x2015: 'emdash'}
LETTERS = '¦§¶†‡‰′″℗℠↔↕↖↗↘↙↪↵⇪⏎⏏␣■□▲▼◆○●★☆♥✓✗'
# Advances of the spaces. The figure space is as wide as a figure in a table, and the one for punctuation as a full stop.
SPACES = {0x2002: 500, 0x2003: 1000, 0x2007: 580, 0x2008: 266, 0x2009: 166, 0x200A: 83, 0x202F: 166}


def disc(cx, cy, d):
    r = d / 2
    return [(cx - r, cy, 90), .5523, (cx, cy + r, 0), .5523, (cx + r, cy, -90), .5523, (cx, cy - r, 180), .5523]


def star(cx, cy, r, inner):
    points = [(r if i % 2 == 0 else r * inner, pi / 2 - i * pi / 5) for i in range(10)]
    return [(cx + length * cos(a), cy + length * sin(a)) for length, a in points]


def signs(sheet):
    drawn = sheet.glyphs

    def glyph(c, contours, left, right, union=False):
        sheet.glyph(called(c), contours, left, right, union)

    # --------------------------------------------------------------- references
    glyph('¦', [box(0, 400, 96, 830), box(0, -170, 96, 260)], 90, 90)
    half = [(402, 600, None, 162), (.5, .5), (250, 646, 180), (.6, .6), (158, 584, -90), (.6, .5), (278, 484, -28), (.5, .6), (446, 318, -90), (.6, .5),
            (300, 150, 215, None), (232, 192), (.5, .6), (312, 300, 90), (.6, .5), (190, 398, 152), (.5, .6), (16, 566, 90), (.6, .6), (240, 728, 0), (.5, .5),
            (402, 690, -18, None)]
    glyph('§', [half, turn(half, 223, 300)], 34, 34, True)
    glyph('¶', [[(500, CAP), (220, CAP, 180), (.6, .6), (0, 512, 270), (.6, .6), (208, 312, 0, None), (208, -120), (302, -120), (302, 628), (406, 628), (406, -120),
                 (500, -120)]], 26, 50)
    # Both daggers share the head and flared bar. Taper the long
    # blade a little, and reflect the head to make the second bar.
    head = [(290, 736), (280, 522), (456, 532), (456, 424), (280, 434)]
    side = head + [(272, -120)]
    glyph('†', [side + flip(side, 228)[::-1]], 28, 28)
    side = head + [(x, 616 - y) for x, y in reversed(head)]
    glyph('‡', [side + turn(side, 228, 308)], 28, 28)
    percent = drawn['percent'][0]
    glyph('‰', percent + [shift(c, 384) for c in percent[2:4]], 34, 34)
    prime = [(96, CAP), (232, CAP), (92, 452), (0, 452)]
    glyph('′', [prime], 34, 24)
    glyph('″', [prime, shift(prime, 206)], 34, 24)

    def reduced(name, k, x, y):
        return [shift(scale(c, k), x, y) for c in drawn[name][0]]

    glyph('℗', [*drawn['copyright'][0][:2], *reduced('P', .54, 246, 164)], 44, 44)
    glyph('℠', [*reduced('S', .44, 0, 401), *reduced('M', .44, 282, 401)], 24, 40)

    # --------------------------------------------------------------- arrows
    glyph('↔', [shift(arrow_both(760, 210), 0, 336)], 44, 44)
    glyph('↕', [shift(quarter(arrow_both(740, 196)), 0, -34)], 40, 40)
    t, size, leg = 96, 500, 330
    d = t * .35355                                  # half the stroke, measured along x and y
    b = size - t - 2 * d
    corner = [(size, size), (size, size - leg), (size - t, size - leg), (size - t, b), (2 * d, 0), (0, 2 * d), (b, size - t), (size - leg, size - t), (size - leg, size)]
    rising = shift(corner, 0, 86)
    glyph('↗', [rising], 44, 44)
    glyph('↙', [turn(rising, size / 2, 336)], 44, 44)
    falling = flip(rising, size / 2)
    glyph('↖', [falling], 44, 44)
    glyph('↘', [turn(falling, size / 2, 336)], 44, 44)

    # --------------------------------------------------------------- keys
    glyph('↪', [flip(drawn['return'][0][0], 336)], 44, 40)
    y, w, h = 246, 590, LINE / 2
    glyph('↵', [[(0, y), (206, y + 206), (322, y + 206), (116 + h, y + h), (w - LINE, y + h), (w - LINE, 660), (w, 660), (w, y - h), (116 + h, y - h),
                 (322, y - 206), (206, y - 206)]], 40, 48)
    glyph('⏎', [[(0, 250), (280, 530), (280, 375), (510, 375), (510, 690), (760, 690), (760, 125), (280, 125), (280, -30)],
                Hole([(119, 250), (196, 327), (196, 291), (594, 291), (594, 606), (676, 606), (676, 209), (196, 209), (196, 173)])], 40, 48)
    glyph('⇪', [[(330, 734), (660, 394), (494, 394), (494, 172), (166, 172), (166, 394), (0, 394)],
                Hole([(330, 612), (468, 476), (410, 476), (410, 256), (250, 256), (250, 476), (192, 476)]), box(166, 0, 494, LINE)], 40, 40)
    glyph('⏏', [[(0, 270), (320, 630), (640, 270)], box(0, 86, 640, 184)], 44, 44)
    glyph('␣', [[(0, 130), (0, -70), (520, -70), (520, 130), (520 - LINE, 130), (520 - LINE, LINE - 70), (LINE, LINE - 70), (LINE, 130)]], 40, 40)

    # --------------------------------------------------------------- shapes as tall as the small letters
    glyph('■', [box(0, 0, X, X)], 50, 50)
    glyph('□', [box(0, 0, X, X), Hole(box(LINE, LINE, X - LINE, X - LINE))], 50, 50)
    glyph('▲', [[(0, 0), (300, 548), (600, 0)]], 40, 40)
    glyph('▼', [[(0, X), (600, X), (300, X - 548)]], 40, 40)
    glyph('◆', [[(0, 265), (305, 570), (610, 265), (305, -40)]], 40, 40)
    glyph('●', [disc(290, 265, 580)], 44, 44)
    glyph('○', [disc(290, 265, 580), Hole(disc(290, 265, 580 - 2 * LINE))], 44, 44)
    glyph('★', [star(330, 244, 346, .45)], 36, 36)
    glyph('☆', [star(330, 244, 346, .45), Hole(star(330, 244, 176, .46))], 36, 36)
    glyph('♥', [[(296, -14, 224, 136), (.4, .55), (0, 356, 90), (.6, .6), (158, 552, 0), (.6, .6), (296, 452, -62, 62), (.6, .6), (434, 552, 0), (.6, .6),
                 (592, 356, -90), (.55, .4)]], 44, 44)
    # strokes of the pen that end square, unlike those of x
    glyph('✓', [[(0, 229), (96, 307), (242, 130), (512, 593), (600, 539), (240, -8), (195, -8)]], 36, 30)
    glyph('✗', [[(0, 476), (98, 564), (533, 65), (449, -9)], [(20, 44), (527, 602), (603, 530), (70, -4)]], 36, 30, True)


def arrow_both(w, reach):
    """an arrow with a head at either end, along the x axis"""
    # The two heads surround a short shaft. Give them longer arms
    # and take a little weight off the stroke at both junctions.
    head = arrow(w, 0, reach, t=90)
    upper, lower = head[:4], head[-3:]
    return upper + [(w - x, y) for x, y in reversed(upper)] + [(w - x, y) for x, y in reversed(lower)] + lower
