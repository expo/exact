"""Arrows, and the signs for keys that menus set beside a capital: ⌘K, ⇧⌘P."""
from extra.outline import box, flip, Hole, shift, turn
from extra.parts import CAP

MID = CAP / 2      # keys centre on the capitals
T = 84             # the stroke, a little lighter than the bars of the capitals


def quarter(c):
    """a quarter turn to the left about the origin"""
    return [n if isinstance(n, float) else (-n[1], n[0], *(None if a is None else a + 90 for a in n[2:])) for n in c]


def arrow(w, y, reach=226, t=96):
    """pointing right, its tip at (w, y)"""
    h, d = t / 2, t * 1.38
    return [(w, y), (w - reach, y + reach), (w - reach - d, y + reach), (w - d - h, y + h), (0, y + h),
            (0, y - h), (w - d - h, y - h), (w - reach - d, y - reach), (w - reach, y - reach)]


def keys(sheet):
    glyph = sheet.glyph

    # arrows sit on the middle of the figures, as + does
    right = arrow(620, 336)
    glyph("arrowright", [right], 44, 44)
    glyph("arrowleft", [flip(right, 310)], 44, 44)
    up = shift(quarter(arrow(620, 0)), 274, 26)
    glyph("arrowup", [up], 40, 40)
    glyph("arrowdown", [turn(up, 274, 336)], 40, 40)

    # ⌘: four loops, square where they meet the middle
    line, r = 112, 97                                   # from the centre to a line, and the loop's radius
    a, b, c = line - T / 2, line + T / 2, line + r      # a line's inner and outer edge, the loop's centre
    def loop(corner, r):
        return [(corner, corner), (corner, c, None, 90), .5523, (c, c + r, 0), .5523, (c + r, c, -90), .5523, (c, corner, 180, None)]
    solids, whites = [box(a, -c, b, c), box(-b, -c, -a, c), box(-c, a, c, b), box(-c, -b, c, -a)], []
    solid, white = loop(a, r + T / 2), loop(b, r - T / 2)
    for _ in range(4):
        solids.append(shift(solid, 0, MID))
        whites.append(Hole(shift(white, 0, MID)))
        solid, white = quarter(solid), quarter(white)
    glyph("command", [shift(s, 0, MID) for s in solids[:4]] + solids[4:] + whites, 44, 44, "solids")

    glyph("option", [[(0, 566), (169, 566), (451, 66), (690, 66), (690, 150), (500, 150), (218, 650), (0, 650)], box(440, 566, 690, 650)], 44, 44)
    glyph("shift", [[(330, 706), (660, 356), (494, 356), (494, 20), (166, 20), (166, 356), (0, 356)],
                    Hole([(330, 584), (468, 438), (410, 438), (410, 104), (250, 104), (250, 438), (192, 438)])], 40, 40)
    glyph("control", [[(0, 270), (212, 604), (336, 604), (548, 270), (430, 270), (274, 516), (118, 270)]], 44, 44)

    y, h = 286, T / 2                                   # ↩: the shaft, and a turn 300 high
    glyph("return", [[(0, y), (206, y + 206), (322, y + 206), (116 + h, y + h), (480, y + h, None, 0), .5523, (480 + 150 - h, y + 150, 90), .5523, (480, y + 300 - h, 180, None), (372, y + 300 - h),
                      (372, y + 300 + h), (480, y + 300 + h, None, 0), .5523, (480 + 150 + h, y + 150, -90), .5523, (480, y - h, 180, None), (116 + h, y - h), (322, y - 206), (206, y - 206)]], 40, 44)
    glyph("tab", [arrow(600, MID, 216, T), box(630, MID - 216, 630 + T, MID + 216)], 44, 48)
    q, e = 57, 114
    glyph("delete", [[(0, MID), (230, 660), (860, 660), (860, 56), (230, 56)], Hole([(105, MID), (271, 576), (776, 576), (776, 140), (271, 140)]),
                     shift([(0, q), (e, q + e), (e + q, e), (q, 0), (e + q, -e), (e, -e - q), (0, -q), (-e, -e - q), (-e - q, -e), (-q, 0), (-e - q, e), (-e, e + q)], 536, MID)], 40, 48)

    R, p, n, d = 336, 326, 256, T * .35355              # ⎋: three quarters of a ring, and an arrow leaving it
    i = R - T
    ring = [(0, R, None, 0), .5523, (R, 0, -90), .5523, (0, -R, 180), .5523, (-R, 0, 90, None), (-i, 0, None, -90), .5523, (0, -i, 0), .5523, (i, 0, 90), .5523, (0, i, 180, None)]
    out = [(-p, p), (n - p, p), (n - p, p - T), (2 * d - p + T, p - T), (60 + d, d - 60), (60 - d, -60 - d), (T - p, p - T - 2 * d), (T - p, p - n), (-p, p - n)]
    glyph("escape", [shift(ring, 0, MID), shift(out, 0, MID)], 44, 44)
