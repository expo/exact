"""Line drawing, blocks, braille and Powerline separators, computed for the cell in font units.

The cell goes from 0 to 430 and from -250 to 960. What must join the next cell reaches a
little past it, so that no seam shows where a terminal rounds the cell up. Only the shades and the
full block are drawn to the exact cell; before another block a second form of it, JOINED, goes further.
The lines are the same in Regular and Bold, so that a table joins across the weights.
"""
from math import floor, hypot
import re
import unicodedata

import pathops

from ink import cut, join, path, poly, roundel

WIDE, TOP, BOTTOM = 430, 960, -250
TALL = TOP - BOTTOM
PAST_X, PAST_Y = 26, 30                 # how far a joining edge reaches past the cell

# The edges of the lines. A light line is the stem and the hyphen of the Regular; a double
# one is two of them, with the white of a light line between.
ACROSS = {"light": ((293, 351),), "heavy": ((264, 380),), "double": ((235, 293), (351, 409))}
UPRIGHT = {"light": ((185, 245),), "heavy": ((155, 275),), "double": ((125, 185), (245, 305))}
MIDDLE_X, MIDDLE_Y = 215, 322

SHARED = {"⎿": "└"}
BOXES = [chr(c) for c in range(0x2500, 0x2580)]
SHADES = "░▒▓"
JOINED, OVERLAP = "block.joined", 100   # █ before a sign of FULL_LEFT covers the pixel that both share
FULL_LEFT = "█▉▊▋▌▍▎"
BLOCKS = [chr(c) for c in range(0x2580, 0x25a0)]
SEXTANTS = [chr(c) for c in range(0x1fb00, 0x1fb3c)]
BRAILLE = [chr(c) for c in range(0x2801, 0x2900)]
SEPARATORS = ["\ue0b0", "\ue0b1", "\ue0b2", "\ue0b3"]


def at(v):
    return floor(v + .5)


def column(part):
    """A place across the cell, from 0 to 1."""
    return at(WIDE * part)


def row(part):
    """A place up the cell, from 0 to 1."""
    return at(BOTTOM + TALL * part)


def rect(x0, y0, x1, y1):
    return path((x0, y0), (x0, y1), (x1, y1), (x1, y0))


def reach(x0, y0, x1, y1):
    """A rectangle whose sides on the edge of the cell go past it."""
    return rect(x0 - PAST_X if x0 == 0 else x0, y0 - PAST_Y if y0 == BOTTOM else y0,
                x1 + PAST_X if x1 == WIDE else x1, y1 + PAST_Y if y1 == TOP else y1)


# ---- Lines ----

def arms(name):
    """'DOWN LIGHT AND RIGHT HEAVY' gives {'down': 'light', 'right': 'heavy'}."""
    weights = {"LIGHT": "light", "HEAVY": "heavy", "SINGLE": "light", "DOUBLE": "double"}
    sides = {"LEFT": ["left"], "RIGHT": ["right"], "UP": ["up"], "DOWN": ["down"],
             "HORIZONTAL": ["left", "right"], "VERTICAL": ["up", "down"]}
    out, weight = {}, None
    for part in name.replace("BOX DRAWINGS ", "").split(" AND "):
        words = part.split()
        weight = next((weights[w] for w in words if w in weights), weight)
        for word in words:
            for side in sides.get(word, ()):
                out[side] = weight
    return out


def crossing(arm):
    """The rectangles of a sign whose arms meet in the middle.

    Each rail of an arm runs to the far side of the rail it turns into. Where a double
    line passes, a rail stops at the nearer of its two rails, so that the middle stays open.
    """
    out = []
    for side, weight in arm.items():
        flat = side in ("left", "right")
        along, across = (UPRIGHT, ACROSS) if flat else (ACROSS, UPRIGHT)
        first, second = ("up", "down") if flat else ("right", "left")
        ahead = side in ("right", "up")
        opposite = {"left": "right", "right": "left", "up": "down", "down": "up"}[side]
        edge = {"left": 0, "right": WIDE, "up": TOP, "down": BOTTOM}[side]
        for i, (low, high) in enumerate(across[weight]):
            near, far = (second, first) if i == 0 else (first, second)
            met = [along[arm[s]] for s in (first, second) if s in arm]
            if weight == "double" and near in arm:
                # An inside corner: stop at the rail that faces this arm.
                stop = along[arm[near]][-1 if ahead else 0]
                start = stop[0] if ahead else stop[1]
            elif weight == "double" and far in arm and opposite not in arm:
                # The outside of a corner: go round the farthest rail.
                stop = along[arm[far]][0 if ahead else -1]
                start = stop[0] if ahead else stop[1]
            elif weight != "double" and opposite not in arm and len(met) == 2 and "double" in (arm[first],
                arm[second]):
                stop = met[0][-1 if ahead else 0]
                start = stop[0] if ahead else stop[1]
            elif opposite not in arm and met:
                stops = [m[0 if ahead else -1][0 if ahead else 1] for m in met]
                start = min(stops) if ahead else max(stops)
            else:
                start = MIDDLE_X if flat else MIDDLE_Y
            a, b = sorted((start, edge))
            out.append(reach(a, low, b, high) if flat else reach(low, a, high, b))
    return out


def dashes(count, weight, flat):
    """Dashes with half a gap at each end, so that they run on evenly."""
    step = (WIDE if flat else TALL) / count
    gap = step * (.3 if count == 2 else .38)
    low, high = (ACROSS if flat else UPRIGHT)[weight][0]
    out = []
    for i in range(count):
        a, b = at(i * step + gap / 2), at((i + 1) * step - gap / 2)
        out.append(rect(a, low, b, high) if flat else rect(low, BOTTOM + a, high, BOTTOM + b))
    return out


def arc(vertical, horizontal):
    """A light corner with the squarish turn of the letters."""
    (x0, x1), (y0, y1) = UPRIGHT["light"][0], ACROSS["light"][0]
    right, up = horizontal == "right", vertical == "up"
    ox, ix = (x0, x1) if right else (x1, x0)
    oy, iy = (y0, y1) if up else (y1, y0)
    sx, sy = 1 if right else -1, 1 if up else -1
    edge_x, edge_y = (WIDE + PAST_X if right else -PAST_X), (TOP + PAST_Y if up else BOTTOM - PAST_Y)
    cx, cy = ox + sx * 226, oy + sy * 236       # where the two lines are straight again
    outer, inner = .66, .68
    return [path((ox, edge_y), (ox, cy), (ox, cy - (cy - oy) * outer, cx - (cx - ox) * outer, oy, cx, oy),
                 (edge_x, oy), (edge_x, iy),
                 (cx, iy), (cx - (cx - ix) * inner, iy, ix, cy - (cy - iy) * inner, ix, cy), (ix, edge_y))]


def diagonal(rising):
    """From corner to corner, and on past the corners in the same direction."""
    half = at(60 / 2 * hypot(WIDE, TALL) / TALL)
    x, y = 12, at(12 * TALL / WIDE)
    points = [(-x - half, BOTTOM - y), (WIDE + x - half, TOP + y), (WIDE + x + half, TOP + y), (half - x, BOTTOM - y)]
    return [path(*(points if rising else [(WIDE - p, q) for p, q in points]))]


def box(ch):
    name = unicodedata.name(ch)
    dash = re.search(r"(LIGHT|HEAVY) (DOUBLE|TRIPLE|QUADRUPLE) DASH (HORIZONTAL|VERTICAL)", name)
    if dash:
        return dashes({"DOUBLE": 2, "TRIPLE": 3, "QUADRUPLE": 4}[dash[2]], dash[1].lower(), dash[3] == "HORIZONTAL")
    if " ARC " in name:
        return arc("down" if "DOWN" in name else "up", "right" if "RIGHT" in name else "left")
    if "DIAGONAL" in name:
        both = "CROSS" in name
        return ((diagonal(True) if both or "UPPER RIGHT TO LOWER LEFT" in name else [])
                + (diagonal(False) if both or "UPPER LEFT TO LOWER RIGHT" in name else []))
    return crossing(arms(name))


# ---- Blocks ----

COLUMNS, ROWS = 12, 72
STAGGER = 0, 2, 1, 3


def shade(ch):
    """A quarter, a half and three quarters of a grid, for an even grey.

    The rows are finer than a pixel of text, and each is out of step with the next, so that
    together they leave no pattern across the cell."""
    out = []
    for j in range(ROWS):
        step = STAGGER[j % 4]
        inked = {"░": lambda i: i % 4 == step, "▒": lambda i: (i + j) % 2 == 0, "▓": lambda i: i % 4 != step}[ch]
        start = None
        for i in range(COLUMNS + 1):
            if i < COLUMNS and inked(i):
                start = i if start is None else start
            elif start is not None:
                out.append(rect(column(start / COLUMNS), row(j / ROWS), column(i / COLUMNS), row((j + 1) / ROWS)))
                start = None
    return out


def block(ch):
    n = ord(ch) - 0x2580
    if ch in SHADES:
        return shade(ch)
    if ch == "█":
        return [rect(0, BOTTOM, WIDE, TOP)]
    if n == 0:
        return [reach(0, row(.5), WIDE, TOP)]
    if n < 8:
        return [reach(0, BOTTOM, WIDE, row(n / 8))]
    if n <= 15:
        return [reach(0, BOTTOM, column((16 - n) / 8), TOP)]
    if ch == "▐":
        return [reach(column(.5), BOTTOM, WIDE, TOP)]
    if ch == "▔":
        return [reach(0, row(7 / 8), WIDE, TOP)]
    if ch == "▕":
        return [reach(column(7 / 8), BOTTOM, WIDE, TOP)]
    x, y = column(.5), row(.5)
    quarters = {"UPPER LEFT": (0, y, x, TOP), "UPPER RIGHT": (x, y, WIDE, TOP),
                "LOWER LEFT": (0, BOTTOM, x, y), "LOWER RIGHT": (x, BOTTOM, WIDE, y)}
    return [reach(*quarters[part]) for part in unicodedata.name(ch).replace("QUADRANT ", "").split(" AND ")]


def sextant(ch):
    out = []
    for digit in unicodedata.name(ch).split("-")[1]:
        down, across = divmod(int(digit) - 1, 2)
        out.append(reach(column(across / 2), row((2 - down) / 3), column((across + 1) / 2), row((3 - down) / 3)))
    return out


def braille(ch):
    """The places of the dots, on one grid from cell to cell."""
    places = (0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)
    return [(column((2 * x + 1) / 4), row(1 - (2 * y + 1) / 8)) for bit,
            (x, y) in enumerate(places) if (ord(ch) - 0x2800) >> bit & 1]


def separator(ch):
    middle = (TOP + BOTTOM) // 2
    if ch in "\ue0b0\ue0b2":
        points = [(-PAST_X, TOP), (0, TOP), (WIDE, middle), (0, BOTTOM), (-PAST_X, BOTTOM)]
    else:
        side = at(60 * hypot(WIDE, TALL / 2) / (TALL / 2))
        points = [(0, TOP), (side, TOP), (WIDE, middle), (side, BOTTOM), (0, BOTTOM), (WIDE - side, middle)]
    return [path(*(points if ch in "\ue0b0\ue0b1" else [(WIDE - x, y) for x, y in points]))]


def together(shapes):
    whole = pathops.Path()
    for shape in shapes:
        whole.addPath(shape)
    return whole


def tidy(shapes):
    """One drawing without inner edges."""
    whole = together(shapes)
    whole.simplify(fix_winding=True, keep_starting_points=False, clockwise=True)
    return whole


def paths():
    """Every sign that is the same in both weights, but for braille."""
    out = {}
    for signs, make in ((BOXES, box), (BLOCKS, block), (SEXTANTS, sextant), (SEPARATORS, separator)):
        for ch in signs:
            out[ch] = together(make(ch)) if ch in SHADES else tidy(make(ch))
    out[JOINED] = tidy([rect(0, BOTTOM - PAST_Y, WIDE + OVERLAP, TOP + PAST_Y)])
    return out


def braille_dot():
    """The dot, with its middle on the origin."""
    return roundel(0, 0, 64, 64, .62)


# ---- The Powerline letters, which follow the text ----

def draw(k, f):
    w, bar, stem, stroke = f.w, f.bar, f.stem, f.stroke
    s, t = w(58, 82), w(54, 72)
    r = w(68, 76)
    u = w(46, 58)
    a, b = w(92, 92), w(338, 340)

    def knot(x, y): return f.ring(x - r, y - r - 6, x + r, y + r + 6, u, u, .6, .6)

    low, high, side = 40, 676, 540
    k["\ue0a0"] = join(knot(a, low), knot(a, high), knot(b, side), stem(a, low + r - 4, high - r + 4, s),
                       stroke((b, side - r + 4, "d", s), (b, 382, "d", s), (.74, .74), (w(212, 212), 254, "l", t),
                              (a, 254, "l", t)))
    a, b, c = w(48, 44) + s / 2, w(196, 184) + s / 2, w(392, 398) - s / 2
    k["\ue0a1"] = join(stem(a, 386, 790, s), bar(386 + t / 2, a, w(222, 220), t), stem(b, -80, 324, s),
                       stem(c, -80, 324, s),
                       poly((b - s / 2, 324), (b - s / 2 + w(62, 84), 324), (c + s / 2, -80),
                            (c + s / 2 - w(62, 84), -80), r=0))
    s, t = w(60, 88), w(56, 76)
    a = w(74, 62) + s / 2
    arch = stroke((a, 360, "u", s), (a, 540, "u", s), (.74, .76), (215, 730 - t / 2, "r", t), (.76, .74),
                  (430 - a, 540, "d", s), (430 - a, 360, "d", s))
    x, d, e = w(42, 48), w(17, 20), w(26, 31)
    hole = path((215 - e, 88), (215 + e, 88), (215 + d, 196), (215 + x, 212, 215 + x, 230, 215 + x, 262),
                (215 + x, 314, 215 + .62 * x, 336, 215, 336), (215 - .62 * x, 336, 215 - x, 314, 215 - x, 262),
                (215 - x, 230, 215 - x, 212, 215 - d, 196))
    k["\ue0a2"] = cut(join(arch, poly((w(24, 12), 0), (w(24, 12), 410), (430 - w(24, 12), 410), (430 - w(24, 12), 0),
                                      r=0)), hole)
