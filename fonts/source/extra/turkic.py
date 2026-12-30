"""Cyrillic letters for Kazakh, Kyrgyz, Tatar and Tajik, made from the Slavic ones."""
from extra.european import called
from extra.outline import box
from extra.parts import CAP, cut, H, HC, SC

SAME = {0x4AE: 'Y', 0x4BB: 'h', 0x4D8: called('Ə'), 0x4D9: called('ə')}

LETTERS = 'ҒғҖҗҚқҢңүҰұҲҳҶҷҺӢӣӨөӮӯ'
LEFT_SIDE = dict(zip('ҖҗҚқҢңүҰұҲҳҶҷҺӢӣӨөӮӯ', 'XxHnHnvYvXxUuHHnOoVu'))
RIGHT_SIDE = dict(zip('ҒғүҰұҺӢӣӨөӮӯ', ['gamma', 'r', 'v', 'Y', 'v', 'H', 'H', 'h', 'O', 'o', 'V', 'y']))


def turkic(sheet):
    drawn = sheet.glyphs

    def glyph(c, contours, left, right, union=False):
        sheet.glyph(called(c), contours, left, right, union)

    def footed(c, base, stem, foot, bar, wide, deep):
        """c is base with the foot of ц or Ц. stem is where its last stroke leaves the bar, foot the right side of the foot."""
        contours, left, _ = drawn[called(base)]
        glyph(c, contours + [[(stem - 40, bar), (foot, bar), (foot, deep), (foot - wide, deep), (foot - wide, 0), (stem - 40, 0)]], left, 18, True)

    for c, base, stem, foot in ('ң', 'н', 492, 564), ('қ', 'к', 472, 566), ('ҳ', 'x', 468, 566), ('ҷ', 'ч', 480, 552):
        footed(c, base, stem, foot, H, 100, -136)
    for c, base, stem, foot in ('Ң', 'H', 554, 634), ('Қ', 'K', 560, 676), ('Ҳ', 'X', 552, 668), ('Ҷ', 'Ч', 556, 636):
        footed(c, base, stem, foot, HC, 112, -160)
    zhe = max(n[0] for n in drawn[called('ж')][0][0] if len(n) > 1)
    footed('җ', 'ж', zhe - 40, zhe + 60, H, 100, -136)
    zhe = max(n[0] for n in drawn[called('Ж')][0][0] if len(n) > 1)
    footed('Җ', 'Ж', zhe - 50, zhe + 62, HC, 112, -160)

    # --------------------------------------------------------------- bars
    glyph('Ғ', drawn[called('Г')][0] + [box(-112, 312, 336, 398)], 14, 14, True)
    glyph('ғ', drawn[called('г')][0] + [box(-88, 220, 288, 298)], 12, 10, True)
    glyph('Ұ', drawn['Y'][0] + [box(72, 176, 508, 262)], 2, 2, True)
    glyph('ұ', drawn[called('γ')][0] + [box(56, -52, 448, 26)], 5, 5, True)
    glyph('Ө', drawn['O'][0] + [box(80, 314, 602, 404)], 39, 39, True)
    glyph('ө', drawn['o'][0] + [box(80, 226, 444, 304)], 36, 36, True)

    # The capital takes the stance and stems of H. Its shoulder
    # joins low on the stem, distinct from the high arch of h.
    r = 554
    glyph('Һ', [[(0, 0), *cut(0, SC, CAP + 2), (SC, 424, None, 32), (.6, .5), (338, 480, 0),
                 (.64, .63), (r, 282, -90), (r, 0), (r - SC, 0), (r - SC, 260, 90), (.64, .64),
                 (282, 384, 180), (.5, .6), (SC, 334, 218, None), (SC, 0)]], 60, 60)

    # A glyph of its own, because its neighbours are Cyrillic and are kerned otherwise.
    sheet.composed[called('ү')] = called('γ'), called('γ'), []
    for c, base, rise in ('ӣ', 'и', 0), ('Ӣ', 'И', 162), ('ӯ', 'y', 0), ('Ӯ', 'У', 162):
        sheet.composed[called(c)] = called(base), called(base), [('macron.mark', 0, rise)]
