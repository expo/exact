"""Line drawing, blocks, braille and Powerline separators, computed for the cell in font units.

Lay out the grid on the nominal cell. After the pieces are joined, extend only
the edges that meet a neighbour. Both weights use the same grid and overhang.
"""
import math
import re
import unicodedata

import pathops

import pen

WIDE, TOP, BOTTOM = 643, 960, -250
TALL = TOP - BOTTOM
BLEED = 28
# Text with fractional advances sometimes uses a ninth column at 13 px
# and an eleventh at 16. Allow for both, even with grid fitting turned off.
RIGHT_BLEED = 50
FULL = "block.join"

# The edges of the lines. A light line is the stem and the bar of the Regular; a double
# one is two of them, with the white of a light line between.
ACROSS = {"light": ((289, 358),), "heavy": ((254, 393),), "double": ((220, 289), (358, 427))}
UPRIGHT = {"light": ((284, 359),), "heavy": ((246, 397),), "double": ((209, 284), (359, 434))}
MIDDLE_X, MIDDLE_Y = 321.5, 323.5

BOXES = [chr(c) for c in range(0x2500, 0x2580)]
BLOCKS = [chr(c) for c in range(0x2580, 0x25a0)]
SEXTANTS = [chr(c) for c in range(0x1fb00, 0x1fb3c)]
BRAILLE = [chr(c) for c in range(0x2801, 0x2900)]
SEPARATORS = ["\ue0b0", "\ue0b1", "\ue0b2", "\ue0b3"]
ELBOW = "⎿"
WIDE_JOINS = frozenset([*BOXES, *BLOCKS, *SEXTANTS, FULL])


def at(v):
    return math.floor(v + .5)


def column(part):
    """A place across the cell, from 0 to 1."""
    return at(WIDE * part)


def row(part):
    """A place up the cell, from 0 to 1."""
    return at(BOTTOM + TALL * part)


def polygon(*points):
    path = pathops.Path()
    path.moveTo(*points[0])
    for p in points[1:]:
        path.lineTo(*p)
    path.close()
    return path


def rect(x0, y0, x1, y1):
    return polygon((x0, y0), (x0, y1), (x1, y1), (x1, y0))


def join(shapes):
    """One path without inner edges, on whole numbers, with no point on a straight line."""
    path = pathops.Path()
    for s in shapes:
        if not s.clockwise:
            s.reverse()
        path.addPath(s)
    path.simplify(fix_winding=True, keep_starting_points=False, clockwise=True)
    return path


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
        for w in words:
            for side in sides.get(w, ()):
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
        rails = across[weight]
        for i, (low, high) in enumerate(rails):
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
            elif weight != "double" and opposite not in arm and len(met) == 2 and "double" in (
                    arm[first], arm[second]):
                stop = met[0][-1 if ahead else 0]
                start = stop[0] if ahead else stop[1]
            elif opposite not in arm and met:
                stops = [m[0 if ahead else -1][0 if ahead else 1] for m in met]
                start = min(stops) if ahead else max(stops)
            else:
                start = at(MIDDLE_X) if flat else at(MIDDLE_Y)
            a, b = sorted((start, edge))
            out.append(rect(a, low, b, high) if flat else rect(low, a, high, b))
    return out


def dashes(count, weight, flat):
    """Dashes with half a gap at each end, so that they run on evenly."""
    length = WIDE if flat else TALL
    step = length / count
    gap = step * (.3 if count == 2 else .36)
    out = []
    for i in range(count):
        a, b = at(i * step + gap / 2), at((i + 1) * step - gap / 2)
        low, high = (ACROSS if flat else UPRIGHT)[weight][0]
        out.append(rect(a, low, b, high) if flat else rect(low, BOTTOM + a, high, BOTTOM + b))
    return out


def arc(vertical, horizontal):
    """A light corner with the squarish turn of the letters."""
    (x0, x1), (y0, y1) = UPRIGHT["light"][0], ACROSS["light"][0]
    right, up = horizontal == "right", vertical == "up"
    reach = 236                         # from the corner to where the lines are straight
    # Outer corner first, seen as the sign that goes down and right.
    ox, ix = (x0, x1) if right else (x1, x0)
    oy, iy = (y1, y0) if not up else (y0, y1)
    sx, sy = (1 if right else -1), (1 if up else -1)
    edge_x, edge_y = (WIDE if right else 0), (TOP if up else BOTTOM)
    cx, cy = ox + sx * (reach + 75), oy + sy * (reach + 69)
    outer, inner = .64, .66
    path = pathops.Path()
    path.moveTo(ox, edge_y)
    path.lineTo(ox, cy)
    path.cubicTo(ox, cy - (cy - oy) * outer, cx - (cx - ox) * outer, oy, cx, oy)
    path.lineTo(edge_x, oy)
    path.lineTo(edge_x, iy)
    path.lineTo(cx, iy)
    path.cubicTo(cx - (cx - ix) * inner, iy, ix, cy - (cy - iy) * inner, ix, cy)
    path.lineTo(ix, edge_y)
    path.close()
    return [path]


def diagonal(rising):
    """From corner to corner. The ends are cut by the cell, so that long diagonals run on."""
    half = at(72 / 2 * math.hypot(WIDE, TALL) / TALL)
    drop = at(half * TALL / WIDE)
    points = [(0, BOTTOM), (0, BOTTOM + drop), (WIDE - half, TOP), (WIDE, TOP), (WIDE, TOP - drop), (half, BOTTOM)]
    if not rising:
        points = [(WIDE - x, y) for x, y in points]
    return [polygon(*points)]


def box(ch):
    name = unicodedata.name(ch)
    dash = re.search(r"(LIGHT|HEAVY) (DOUBLE|TRIPLE|QUADRUPLE) DASH (HORIZONTAL|VERTICAL)", name)
    if dash:
        count = {"DOUBLE": 2, "TRIPLE": 3, "QUADRUPLE": 4}[dash[2]]
        return dashes(count, dash[1].lower(), dash[3] == "HORIZONTAL")
    if " ARC " in name:
        return arc("down" if "DOWN" in name else "up", "right" if "RIGHT" in name else "left")
    if "DIAGONAL" in name:
        cross = "CROSS" in name
        return ((diagonal(True) if cross or "UPPER RIGHT TO LOWER LEFT" in name else [])
                + (diagonal(False) if cross or "UPPER LEFT TO LOWER RIGHT" in name else []))
    return crossing(arms(name))


# ---- Blocks ----

# A cell boundary runs down the centre of a dot. Both half-dots have
# the same phase, including when the terminal overlaps the last column.
SHADE_X = (0, 1, 3, 5, 7, 9, 11, 12)
SHADE_Y = tuple(range(13))


def shade(ch):
    """Stagger the dots and holes so every column gets the same amount of ink."""
    def ink(i, j):
        if ch == "▒":
            return (i + j) % 2 == 0
        dot = j % 2 == 0 and (i + j // 2) % 2 == 0
        return dot if ch == "░" else not dot

    x = [column(i / 12) for i in SHADE_X]
    y = [row(j / 12) for j in SHADE_Y]
    return [rect(a, low, b, high) for i, (a, b) in enumerate(zip(x, x[1:]))
            for j, (low, high) in enumerate(zip(y, y[1:])) if ink(i, j)]


def block(ch):
    n = ord(ch) - 0x2580
    if ch in "░▒▓":
        return shade(ch)
    if n == 0:
        return [rect(0, row(.5), WIDE, TOP)]
    if n <= 8:
        return [rect(0, BOTTOM, WIDE, row(n / 8))]
    if n <= 15:
        return [rect(0, BOTTOM, column((16 - n) / 8), TOP)]
    if ch == "▐":
        return [rect(column(.5), BOTTOM, WIDE, TOP)]
    if ch == "▔":
        return [rect(0, row(7 / 8), WIDE, TOP)]
    if ch == "▕":
        return [rect(column(7 / 8), BOTTOM, WIDE, TOP)]
    x, y = column(.5), row(.5)
    quarters = {"UPPER LEFT": (0, y, x, TOP), "UPPER RIGHT": (x, y, WIDE, TOP),
                "LOWER LEFT": (0, BOTTOM, x, y), "LOWER RIGHT": (x, BOTTOM, WIDE, y)}
    return [rect(*quarters[part]) for part in unicodedata.name(ch).replace("QUADRANT ", "").split(" AND ")]


def sextant(ch):
    out = []
    for digit in unicodedata.name(ch).split("-")[1]:
        down, across = divmod(int(digit) - 1, 2)
        out.append(rect(column(across / 2), row((2 - down) / 3), column((across + 1) / 2), row((3 - down) / 3)))
    return out


def braille(ch):
    """The dots stand on one grid from cell to cell. Their shape is that of the full stop."""
    r, t = 88, .62
    out = []
    for bit, (x, y) in enumerate(((0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3))):
        if not (ord(ch) - 0x2800) >> bit & 1:
            continue
        x, y = column((2 * x + 1) / 4), row(1 - (2 * y + 1) / 8)
        path, k = pathops.Path(), r * (1 - t)
        path.moveTo(x, y + r)
        path.cubicTo(x + r - k, y + r, x + r, y + r - k, x + r, y)
        path.cubicTo(x + r, y - r + k, x + r - k, y - r, x, y - r)
        path.cubicTo(x - r + k, y - r, x - r, y - r + k, x - r, y)
        path.cubicTo(x - r, y + r - k, x - r + k, y + r, x, y + r)
        path.close()
        out.append(path)
    return out


def separator(ch):
    middle = (TOP + BOTTOM) // 2
    if ch in "\ue0b0\ue0b2":
        points = [(0, TOP), (WIDE, middle), (0, BOTTOM)]
    else:
        w = at(72 * math.hypot(WIDE, TALL / 2) / (TALL / 2))
        points = [(0, TOP), (w, TOP), (WIDE, middle), (w, BOTTOM), (0, BOTTOM), (WIDE - w, middle)]
    if ch in "\ue0b2\ue0b3":
        points = [(WIDE - x, y) for x, y in reversed(points)]
    return [polygon(*points)]


def paths():
    """Every sign that is the same in both weights."""
    out = {}
    for signs, make in ((BOXES, box), (BLOCKS, block), (SEXTANTS, sextant), (BRAILLE, braille),
                        (SEPARATORS, separator)):
        for ch in signs:
            out[ch] = join(make(ch))
    out[ELBOW] = join(crossing({"up": "light", "right": "light"}))
    # Keep a nominal one-cell block for applications that measure U+2588 to
    # determine the grid. The default ccmp feature selects the joining form.
    out[FULL] = out["█"]
    return out


def extend_edges(ch, glyph):
    """Keep internal subdivisions and the ends of isolated dashes untouched."""
    if ch in BRAILLE or ch in ("░", "▒", "▓", "█", "\ue0b1", "\ue0b3"):
        return
    for i, (x, y) in enumerate(glyph.coordinates):
        # On a solid separator only the broad side meets a neighbouring fill.
        if x == 0 and ch != "\ue0b2":
            x -= BLEED
        elif x == WIDE and ch != "\ue0b0":
            x += RIGHT_BLEED if ch in WIDE_JOINS else BLEED
        if y == BOTTOM:
            y -= BLEED
        elif y == TOP:
            y += BLEED
        glyph.coordinates[i] = x, y


# ---- The Powerline letters, which follow the text ----

def draw(k):
    pick, stroke, stem, bar = k.pick, k.stroke, k.stem, k.bar

    @k.glyph("\ue0a0")
    def _():
        v, h = pick((.98, .92), (1.4, 1.22))
        r = pick(1.5, 1.68)
        w = pick(.8, 1.02)
        a, b = 2.35, 6.75
        low, high, side = .85, 9.55, 7.7

        def knot(x, y): return k.roundel(x - r, y - r, x + r, y + r, w, w, .6, .6)
        return (knot(a, low) + knot(a, high) + knot(b, side) + stem(a, low + r - .1, high - r + .1, v)
                + stroke((b, side - r + .1, "d", v), (b, 5.35, "d", v), (.72, .7), (4.55, 3.55, "l", h),
                         (a, 3.55, "l", h)))

    @k.glyph("\ue0a1")
    def _():
        v, h = pick((.98, .92), (1.38, 1.2))
        a, b, c = pick((1.35, 4.35, 7.95), (1.3, 4.2, 7.9))
        return (stem(a, 5.4, 11., v) + bar(5.4 + h / 2, a - v / 2, 4.9, h) + stem(b, -1.1, 4.5, v) + stem(c, -1.1, 4.5, v)
                + pen.line(b, pick(3.35, 3.05), c, pick(.05, .35), pick(.9, 1.16), "vv"))

    @k.glyph("\ue0a2")
    def _():
        v, h = pick((1.02, .95), (1.5, 1.28))
        a = pick(2.2, 2.1)
        arch = stroke((a, 5.4, "u", v), (a, 7.7, "u", v), (.72, .76), (4.5, 10.3 - h / 2, "r", h), (.76, .72),
                      (9 - a, 7.7, "d", v), (9 - a, 5.4, "d", v))
        body = pen.box(pick(.95, .7), 0., pick(8.05, 8.3), 5.75)
        # The keyhole: a round over a slot that widens to its foot.
        s, d, e = pick((.98, .42, .62), (1.12, .5, .74))
        hole = pen.outline((4.5 - e, 1.2), (4.5 + e, 1.2), (4.5 + d, 2.75), (4.5 + s, 2.95, 4.5 + s, 3.2, 4.5 + s, 3.62),
                           (4.5 + s, 4.3, 4.5 + .62 * s, 4.62, 4.5, 4.62),
                           (4.5 - .62 * s, 4.62, 4.5 - s, 4.3, 4.5 - s, 3.62),
                           (4.5 - s, 3.2, 4.5 - s, 2.95, 4.5 - d, 2.75))
        return pen.cut(arch + body, hole)
