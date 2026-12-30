"""Arrows, and the signs for keys that menus set beside a capital: ⌘K, ⇧⌘P."""
from pen import H, V, box, shift, turn, mirror
from glyphs import CAP

MID = CAP / 2                                        # keys centre on the capitals
T = 76                                               # their stroke


def quarter(c): return [(-y, x) for x, y in c]       # a quarter turn to the left, for straight contours


def arrow(w, y, reach, t=84):
    """Pointing right, its tip at (w, y)."""
    h, d = t / 2, t * 1.38
    return [(w, y), (w - reach, y - reach), (w - reach - d, y - reach), (w - d - h, y - h), (0, y - h), (0, y + h), (w - d - h, y + h), (w - reach - d, y + reach), (w - reach, y + reach)]


def loop(cx, cy, x0, y0, rx, ry, sx, sy, hole=False):
    """Three quarters of an oval round cx, cy, closed by the square corner x0, y0. sx, sy say which way it points."""
    X, Y = cx + sx * rx, cy + sy * ry
    if (sx * sy > 0) != hole: return [(x0, y0), (x0, cy), V(cx, Y, .5523), H(X, cy, .5523), V(cx, y0, .5523)]
    return [(x0, y0), (cx, y0), H(X, cy, .5523), V(cx, Y, .5523), H(x0, cy, .5523)]


def back(c):
    """A straight contour the other way round: a white."""
    return c[::-1]


def add(G):
    G["→"] = 548, [shift(arrow(480, 336, 186), 34)]; G["←"] = 548, [mirror(G["→"][1][0], 274)]
    up = shift(quarter(arrow(600, 0, 176)), 210, 36); G["↑"] = 420, [up]; G["↓"] = 420, [turn(up, 210, 336)]

    # ⌘: four loops, square where they meet the middle
    lx, ly, rx, ry, h = 98, 112, 86, 97, T / 2; c = 344
    solids = [box(c - lx - h, MID - ly - ry, c - lx + h, MID + ly + ry), box(c + lx - h, MID - ly - ry, c + lx + h, MID + ly + ry), box(c - lx - rx, MID + ly - h, c + lx + rx, MID + ly + h), box(c - lx - rx, MID - ly - h, c + lx + rx, MID - ly + h)]
    whites = []
    for sx, sy in (1, 1), (1, -1), (-1, -1), (-1, 1):
        cx, cy = c + sx * (lx + rx), MID + sy * (ly + ry)
        solids.append(loop(cx, cy, c + sx * (lx - h), MID + sy * (ly - h), rx + h, ry + h, sx, sy))
        whites.append(loop(cx, cy, c + sx * (lx + h), MID + sy * (ly + h), rx - h, ry - h, sx, sy, True))
    G["⌘"] = 2 * c, solids + whites

    G["⌥"] = 602, [shift(k, 36) for k in ([(0, 574), (0, 650), (178, 650), (390, 142), (530, 142), (530, 66), (340, 66), (128, 574)], box(344, 574, 530, 650))]
    G["⇧"] = 582, [shift(k, 36) for k in ([(255, 706), (510, 356), (386, 356), (386, 20), (124, 20), (124, 356), (0, 356)], back([(255, 577), (362, 430), (310, 430), (310, 96), (200, 96), (200, 430), (148, 430)]))]
    G["⌃"] = 502, [shift([(0, 270), (163, 604), (267, 604), (430, 270), (334, 270), (215, 516), (96, 270)], 36)]
    y, h, q, x, r = 286, T / 2, 186, 372, 150; d = T * 1.38      # ↩: the shaft, and a turn 300 high
    G["↩"] = 636, [shift([(0, y), (q, y + q), (q + d, y + q), (d + h, y + h), (x, y + h), H(x + r - h, y + r, .5523), V(x, y + 2 * r - h, .5523), (276, y + 2 * r - h), (276, y + 2 * r + h), (x, y + 2 * r + h), H(x + r + h, y + r, .5523), V(x, y - h, .5523), (d + h, y - h), (q + d, y - q), (q, y - q)], 34)]
    G["⇥"] = 650, [shift(arrow(474, MID, 186, T), 36), box(536, MID - 186, 536 + T, MID + 186)]
    q, e = 51, 88                                    # half a stroke, along the diagonal
    cross = [(0, q), (e, q + e), (e + q, e), (q, 0), (e + q, -e), (e, -e - q), (0, -q), (-e, -e - q), (-e - q, -e), (-q, 0), (-e - q, e), (-e, e + q)]
    G["⌫"] = 756, [shift(k, 34) for k in ([(0, MID), (188, 660), (680, 660), (680, 56), (188, 56)], back([(95, MID), (226, 584), (604, 584), (604, 132), (226, 132)]), shift(cross, 408, MID))]

    R, Q = 294, 336; a, b = R - T, Q - T; n, d = 238, T * .35355     # ⎋: three quarters of a ring, and an arrow leaving it
    ring = [(0, b), (0, Q), H(R, 0, .5523), V(0, -Q, .5523), H(-R, 0, .5523), (-a, 0), V(0, -b, .5523), H(a, 0, .5523), V(0, b, .5523)]
    x, y = -R + 6, Q - 10; k = 354                    # the arrow's corner, and how far its shaft runs
    out = [(x, y), (x + n, y), (x + n, y - T), (x + T + 2 * d, y - T), (x + k + d, y - k + d), (x + k - d, y - k - d), (x + T, y - T - 2 * d), (x + T, y - n), (x, y - n)]
    G["⎋"] = 660, [shift(ring, 330, MID), shift(out, 330, MID)]
