"""Line drawing, blocks, braille and Powerline separators, computed for the cell in font units.

Join lines slightly past the boundary. Across weights all edges, including
fractional rows and columns, are taken from the same integer grid.
"""
import math
import re
import unicodedata

import pathops

from pen import Line, box as rectangle, cut, oval, poly
from parts import compose, post, ring

WIDE, TOP, BOTTOM = 500, 960, -250
TALL = TOP - BOTTOM

# The edges of the lines. A light line is the stem and the bar of the Regular; a double
# one is two of them, with the white of a light line between.
ACROSS = {"light": ((292, 352),), "heavy": ((262, 382),), "double": ((232, 292), (352, 412))}
UPRIGHT = {"light": ((219, 281),), "heavy": ((188, 312),), "double": ((157, 219), (281, 343))}
MIDDLE_X, MIDDLE_Y = 250, 322
LEFT, RIGHT = -8, WIDE+40
HIGH, LOW = TOP+21, BOTTOM-21

BOXES = [chr(c) for c in range(0x2500, 0x2580)]
BLOCKS = [chr(c) for c in range(0x2580, 0x25a0)]
SEXTANTS = [chr(c) for c in range(0x1fb00, 0x1fb3c)]
SEPARATORS = ["\ue0b0", "\ue0b1", "\ue0b2", "\ue0b3"]
ELBOW = "⎿"
FILLS = [ch for ch in BLOCKS + SEXTANTS if ch not in "░▒▓"]


def connected(ch):
    return f"u{ord(ch):04X}.join"


def extend_right(path):
    """Move the outside edge alone. The interior grid never shifts."""
    out = pathops.Path()
    for contour in path.contours:
        points = [(RIGHT if x == WIDE else x, y) for x, y in contour.points]
        out.addPath(polygon(*points))
    return out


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
        edge = {"left": LEFT, "right": RIGHT, "up": HIGH, "down": LOW}[side]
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
    reach = 171                         # from the corner to where the lines are straight
    # Outer corner first, seen as the sign that goes down and right.
    ox, ix = (x0, x1) if right else (x1, x0)
    oy, iy = (y1, y0) if not up else (y0, y1)
    sx, sy = (1 if right else -1), (1 if up else -1)
    edge_x, edge_y = (RIGHT if right else LEFT), (HIGH if up else LOW)
    cx, cy = ox + sx * (reach + 62), oy + sy * (reach + 60)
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
    """The cut runs across the whole diagonal, including both halves at the corner."""
    half = at(61 / 2 * math.hypot(WIDE, TALL) / TALL)
    dx = at((HIGH-TOP)*WIDE/TALL)
    points = [(-dx-half, LOW), (-dx+half, LOW), (WIDE+dx+half, HIGH), (WIDE+dx-half, HIGH)]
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

def shade(ch):
    """A quarter, a half and three quarters of a grid of 6 by 12."""
    test = {"░": lambda i, j: i % 2 == 0 and j % 2 == 0, "▒": lambda i, j: (i + j) % 2 == 0,
            "▓": lambda i, j: not (i % 2 and j % 2)}[ch]
    return [rect(column(i / 6), row(j / 12), column((i + 1) / 6), row((j + 1) / 12))
            for i in range(6) for j in range(12) if test(i, j)]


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


def edge_masks():
    """Compare edges on twenty-fourths, common to thirds and eighths."""
    masks = {}
    for ch in FILLS:
        pair = [0, 0]
        for piece in (block(ch) if ch in BLOCKS else sextant(ch)):
            x0, y0, x1, y1 = piece.bounds
            a, b = (round((y-BOTTOM)*24/TALL) for y in (y0, y1))
            occupied = (1 << b) - (1 << a)
            if x0 == 0:
                pair[0] |= occupied
            if x1 == WIDE:
                pair[1] |= occupied
        masks[ch] = pair
    return masks


def separator(ch):
    middle = (TOP + BOTTOM) // 2
    if ch in "\ue0b0\ue0b2":
        points = [(0, TOP), (WIDE, middle), (0, BOTTOM)]
    else:
        w = at(61 * math.hypot(WIDE, TALL / 2) / (TALL / 2))
        points = [(0, TOP), (w, TOP), (WIDE, middle), (w, BOTTOM), (0, BOTTOM), (WIDE - w, middle)]
    if ch in "\ue0b2\ue0b3":
        points = [(WIDE - x, y) for x, y in reversed(points)]
    return [polygon(*points)]


def braille(f):
    """Share the left column of each pattern with its translated right column."""
    keys = [chr(0x2800+i) for i in range(256)]
    top = row(7/8)
    f.put(keys[1], oval(49, top-76, 201, top+76, .66))
    for bits, ch in enumerate(keys[2:], 2):
        left, right = bits & 0x47, bits & 0xb8
        if right:
            repeat = ((right & 0x38) >> 3) | ((right & 0x80) >> 1)
            parts = [keys[left]] if left else []
            parts.append((keys[repeat], 250, 0))
        else:
            parts = [(keys[1], 0, row((7-2*i)/8)-top)
                     for i, bit in enumerate((1, 2, 4, 64)) if bit & bits]
        compose(f, ch, *parts)


def status(f):
    from pen import join as unite
    p, put = f.p, f.put
    a, b = 124, 375
    v, h = p(56, 76), p(54, 70)
    t, r = p(45, 56), p(94, 103)

    def knot(x, y):
        return ring(x-r, y-r, x+r, y+r, t, t, .6)

    put("\ue0a0", unite(knot(a, 63), knot(a, 692), knot(b, 553),
        post(a, 63+r-10, 692-r+10, v),
        Line(a, 228).h(235).hv(b+v/2, 399, .74).v(553-r+10)
        .h(b-v/2).v(399).vh(235, 228+h, .78).h(a).end()))
    x, z, d = p(212, 198), p(454, 469), p(120, 168)
    put("\ue0a1", unite(poly(51, 787, 51+v, 787, 51+v, 380+h, 277, 380+h, 277, 380, 51, 380),
        poly(x, -74, x, 315, x+v, 315, z-v, -74+d, z-v, 315, z, 315, z, -74,
             z-v, -74, x+v, 315-d, x+v, -74)))
    a, r = p(104, 88), p(72, 82)
    u = 500-a
    put("\ue0a2", cut(unite(rectangle(p(48, 33), 0, p(452, 467), 413),
        Line(a, 396).v(568).vh(250, 736, .74).hv(u, 568, .74).v(396)
        .h(u-v).v(565).vh(250, 736-h, .78).hv(a+v, 565, .78).v(396).end()),
        oval(250-r, 249-r, 250+r, 249+r, .61), poly(207, 84, 220, 222, 280, 222, 293, 84)))


def draw(f):
    for group, make in ((BOXES, box), (BLOCKS, block), (SEXTANTS, sextant), (SEPARATORS, separator)):
        for ch in group:
            # Keep the squares of the checkerboard separate. A union can
            # trace the same corner twice in a single contour.
            pieces = make(ch)
            f.put(ch, pieces if ch in "░▒" else join(pieces))
            f.radius[ch] = 0
            if ch in FILLS and f.paths[ch].bounds[2] == WIDE:
                f.put(connected(ch), extend_right(f.paths[ch]))
                f.radius[connected(ch)] = 0
    f.put(ELBOW, join(crossing({"up": "light", "right": "light"})))
    f.radius[ELBOW] = 0
    braille(f)
    status(f)
