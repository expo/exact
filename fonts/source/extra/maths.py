"""Mathematical signs. They stand on the middle of the figures, as + does, with its strokes."""
from extra.european import called
from extra.outline import box, flip, Hole, shift
from extra.parts import CAP, HC

SAME = {0x2126: called('Ω'), 0x2206: called('Δ')}
LETTERS = '¬∂∏∑√∞∫≈≠≤≥'
M, T, W = 336, 96, 468           # the middle, the stroke and the width of +


def maths(sheet):
    drawn = sheet.glyphs

    def glyph(c, contours, left=48, right=48, union=False):
        sheet.glyph(called(c), contours, left, right, union)

    h = T / 2
    glyph('¬', [[(0, M - h), (0, M + h), (W, M + h), (W, M - 190), (W - T, M - 190), (W - T, M - h)]])
    wave = [(0, 266), (0, 284, 90), (.6, .6), (126, 396, 0), (.5, .5), (244, 356, -24), (.5, .5), (334, 332, 0), (.6, .6), (382, 390, 90, None), (468, 390),
            (468, 372, -90), (.6, .6), (342, 246, 180), (.5, .5), (222, 288, 156), (.5, .5), (132, 312, 180), (.6, .6), (86, 266, 270, None)]
    glyph('≈', [shift(wave, 0, 106), shift(wave, 0, -90)])
    glyph('≠', drawn['equal'][0] + [[(76, M - 262), (178, M - 262), (392, M + 262), (290, M + 262)]], union=True)
    c, half = 404, 214
    over = [(0, c + half), (0, c + half - 108), (324, c), (0, c - half + 108), (0, c - half), (W, c - 50), (W, c + 50)]
    glyph('≥', [over, box(0, 0, W, T)])
    glyph('≤', [flip(over, W / 2), box(0, 0, W, T)])

    glyph('∞', [[(0, M, 90), (.61, .61), (172, M + 176, 0), (.55, .5), (356, M + 78, -42, 42), (.5, .55), (540, M + 176, 0), (.61, .61), (712, M, -90), (.61, .61),
                 (540, M - 176, 180), (.55, .5), (356, M - 78, 138, 222), (.5, .55), (172, M - 176, 180), (.61, .61)],
                Hole([(112, M, 90), (.6, .6), (184, M + 88, 0), (.55, .5), (292, M, -46, 226), (.5, .55), (184, M - 88, 180), (.6, .6)]),
                Hole([(600, M, 90), (.6, .6), (528, M + 88, 180), (.55, .5), (420, M, 226, -46), (.5, .55), (528, M - 88, 0), (.6, .6)])], 40, 40)
    glyph('√', [[(0, 330), (0, 416), (166, 416), (276, 156), (452, 806), (640, 806), (640, 722), (518, 722), (322, 0), (196, 0), (62, 330)]], 20, 24)
    glyph('∫', [[(146, 40, -90), (.62, .62), (-72, -156, 180), (.5, .5), (-150, -145, 171, None), (-150, -50, None, -13), (.5, .5), (-92, -62, 0), (.6, .62), (6, 52, 90),
                 (6, 632, 90), (.62, .62), (224, 828, 0), (.5, .5), (302, 817, -9, None), (302, 722, None, 167), (.5, .5), (244, 734, 180), (.6, .62),
                 (146, 620, 270)]], 30, 30)
    glyph('∂', [flip(part, 264) for part in drawn['six'][0]], 34, 38)

    # Sums and products are taller than the letters they come from.
    top, low = CAP + 60, -104
    glyph('∑', [[(0, low), (0, low + 88), (262, 340), (6, top - 84), (6, top), (596, top), (596, top - HC), (218, top - HC), (456, 346), (196, low + HC),
                 (612, low + HC), (612, low)]], 28, 26)
    glyph('∏', [[(0, top), (704, top), (704, top - HC), (620, top - HC), (620, low), (474, low), (474, top - HC), (230, top - HC), (230, low), (84, low),
                 (84, top - HC), (0, top - HC)]], 24, 24)
