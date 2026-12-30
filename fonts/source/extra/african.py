"""Hooked and open letters for Hausa, Ewe and Yoruba, and three small letters of older spellings.

The hooks turn back at the shoulder like those of Ƙ and Ƴ. The open letters are other letters seen in a mirror."""
from extra.european import called
from extra.outline import flip, Hole, scale, shift
from extra.parts import CAP, cut, O, S, SC, X

SAME = {0x189: called('Đ'), 0x25B: called('ε'), 0x138: called('к')}

LETTERS = 'ŉſƁƆƊƐƑƒƔƘƙƲƳƴɓɔɖɗɣʋ'
LEFT_SIDE = dict(zip('ƆƐƒƔƳƴɖɗɣʋ', 'SSfVYuoovu'))
RIGHT_SIDE = dict(zip('ſŉƁƆƊƐƑƒƔƲɓɔɣʋ', 'fnBODEFfVUoovo'))


def african(sheet):
    drawn = sheet.glyphs

    def glyph(c, contours, left, right, union=False):
        sheet.glyph(called(c), contours, left, right, union)

    # --------------------------------------------------------------- the head of f on an ascender
    glyph('ſ', [[(0, 0), (0, 592, 90), (.62, .62), (202, 784, 0), (.5, .5), (290, 773, -11, None),
                 (290, 676, None, 169), (.5, .5), (232, 686, 180), (.6, .6), (S, 592, 270), (S, 0)]], 52, -12)

    # From inside to outside, up a stem and back. Leave a counter
    # between the stem and the hanging end, even on the shorter hooks.
    def head(x, top, reach, drop):
        shoulder = top - 192
        r = x + reach
        return [(x + S, shoulder, 90), (.6, .6), (x + (S + reach - 104) / 2, top - 96, 0), (.6, .6),
                (r - 104, top - 148, -90), (r - 104, top - drop), (r, top - drop),
                (r, top - 146, 90), (.6, .6), (x + 204, top, 180), (.62, .62), (x, shoulder, 270)]

    b, white = drawn['b'][0]
    glyph('ɓ', [[*b[:8], *head(0, 798, 394, 178)], white], 52, 36)
    d, white = drawn['d'][0]
    glyph('ɗ', [[(496, 0), *head(348, 798, 368, 194), *d[4:]], white], 36, -46)
    y = drawn['y'][0][0]
    glyph('ƴ', [[y[0], *head(348, 734, 338, 180), *y[3:]]], 47, 6)

    # The ascender is still that of k. Turn its rising diagonal over
    # at the x-height, leaving a notch above the descending diagonal.
    k = drawn['k'][0][0]
    arm = [(314, 490, 52), (.5, .6), (460, 582, 0), (.6, .6), (602, 448, -90), (602, 384),
           (502, 384), (502, 434, 90), (.6, .6), (458, 486, 180), (.6, .4), (396, 446, 230, None)]
    glyph('ƙ', [[*k[:5], *arm, *k[7:]]], 52, 14)

    # --------------------------------------------------------------- the tail of j below a stem
    j = drawn['j'][0][0]
    hook = [(S, 40), *j[1:-1], (0, 40)]
    f = drawn['f'][0][0]
    glyph('ƒ', [f, shift(hook, 74)], -62, 0, True)
    glyph('ɖ', drawn['d'][0] + [shift(flip(hook, S / 2), 348)], 36, -96, 'solids')
    glyph('Ƒ', drawn['F'][0] + [[(SC, 40), (SC, -40, -90), (.62, .62), (-50, -230, 180), (.5, .5), (-130, -220, 171, None), (-130, -130, None, -13), (.5, .5),
                                 (-70, -142, 0), (.6, .62), (0, -32, 90), (0, 40)]], -70, 14, True)

    # --------------------------------------------------------------- a curl at the shoulder of a capital
    curl = [(40, CAP), (-14, CAP, 180), (.6, .6), (-208, 550, -90), (-208, 492), (-100, 492), (-100, 536, 90), (.6, .6), (0, 622, 0), (40, 622)]
    glyph('Ɓ', drawn['B'][0] + [curl], 14, 30, 'solids')
    glyph('Ɗ', drawn['D'][0] + [curl], 14, 39, 'solids')
    glyph('Ƙ', [[(0, 0), *cut(0, SC, CAP + 2), (SC, 382), (392, 640, 50), (.5, .6), (550, CAP + O, 0), (.6, .6), (704, 588, -90), (704, 520), (598, 520),
                 (598, 572, 90), (.6, .6), (550, 626, 180), (.6, .4), (468, 584, 230, None), (350, 454), (616, 0), (440, 0), (248, 332), (SC, 228), (SC, 0)]], 60, 9)
    glyph('Ƴ', [[(0, CAP), (186, CAP), (318, 410), (406, 620, 67), (.5, .6), (556, CAP + O, 0), (.6, .6), (704, 588, -90), (704, 520), (598, 520),
                 (598, 572, 90), (.6, .6), (556, 626, 180), (.6, .4), (500, 568, 244, None), (370, 284), (370, 0), (370 - SC, 0), (370 - SC, 284)]], 2, 0)

    # --------------------------------------------------------------- open letters
    glyph('Ɔ', [flip(c, 298) for c in drawn['C'][0]], 20, 39)
    glyph('ɔ', [flip(c, 219) for c in drawn['c'][0]], 22, 36)
    glyph('Ɛ', [flip(c, 260) for c in drawn['three'][0]], 36, 24)
    glyph('ʋ', [[(0, X), (S, X), (S, 230, -90), (.62, .6), (262, 70, 0), (.6, .62), (366, 262, 90), (.62, .5), (276, 440, 142, None), (322, 536, None, -26), (.5, .6),
                 (514, 262, -90), (.61, .61), (248, -O, 180), (.61, .61), (0, 226, 90)]], 47, 34)
    glyph('Ʋ', [[*cut(0, SC, CAP + 2), (SC, 300, -90), (.62, .6), (326, 82, 0), (.6, .62),
                 (482, 350, 90), (.62, .58), (384, 616, 180), (.52, .56), (328, 584, 229, None),
                 (290, 680, None, 43), (.55, .54), (408, 728, 0), (.6, .62), (640, 350, -90),
                 (.61, .61), (312, -O, 180), (.61, .61), (0, 292, 90)]], 56, 39)

    # --------------------------------------------------------------- gamma: two strokes that meet and part again in a loop
    glyph('ɣ', [[(0, X), (166, X), (276, 214), (384, X), (490, X), (346, 100), (.3, .6), (400, -84, -90), (.6, .6), (244, -228, 180), (.6, .6), (92, -92, 90),
                 (.6, .3), (170, 78, None, None)],
                Hole([(250, 48), (.3, .6), (178, -86, -90), (.6, .6), (244, -156, 0), (.6, .6), (290, -90, 90), (.6, .3)])], 5, 5)
    glyph('Ɣ', [[(0, CAP), (186, CAP), (326, 420), (462, CAP), (582, CAP), (408, 312), (.3, .6), (470, 144, -90), (.6, .6), (290, -O, 180), (.6, .6),
                 (110, 134, 90), (.6, .3), (208, 312)],
                Hole([(302, 268), (.3, .6), (204, 142, -90), (.6, .6), (290, 66, 0), (.6, .6), (344, 142, 90), (.6, .3)])], 2, 2)

    small = scale(drawn['comma'][0][0], .8)
    glyph('ŉ', [shift(small, -180, 626), *drawn['n'][0]], 34, 47)
