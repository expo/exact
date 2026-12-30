"""Instructions for the later characters.

A letter takes the rows of fit.py for its baseline, x-height, capitals and tail. Every other
level stroke gets a row of its own, chosen here for each size so that white stays between it
and its neighbours. A mark moves as far as the top of the letters does. Like the approved
instructions, all this works at 10 to 19 pixels.

Lines and blocks have rules of their own, for every size: they fill whole pixels, and their
rows and columns are worked out in the control program.
"""
from itertools import product
from unicodedata import combining

from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

import accents
import cells
from fit import zones

SIZES = range(10, 20)
BASE, X, CAP, DESC = 0, 2, 4, 6                     # numbers of fit.py; the far side of the stroke is the next one
NEAR = 14                                           # edges so close are one edge, one round and one flat
PLAIN = set("↔↕↖↗↘↙") | {"\ue0a0", "\ue0a1", "\ue0a2"}   # like the approved arrows, left as drawn


def assemble(code):
    program = Program()
    program.fromAssembly(" ".join(map(str, code)))
    program.getBytecode()
    return program


def push(*numbers):
    return ["PUSH[]", *numbers]


# ---- Letters and signs ----

class Edge:
    """Level points of one height with the ink on one side."""

    def __init__(self, top):
        self.top, self.points, self.ys, self.spans = top, [], [], []

    @property
    def y(self):
        return max(self.ys, key=self.ys.count)

    def over(self, other):
        return any(a < d and c < b for a, b in self.spans for c, d in other.spans)


def edges(glyph):
    """The level edges from the bottom up, and the points of each contour."""
    xy, flags, found, first, loops = glyph.coordinates, glyph.flags, [], 0, []
    for end in glyph.endPtsOfContours:
        loops.append(range(first, end + 1))
        for i in loops[-1]:
            (xa, ya), (x, y), (xb, yb) = xy[i - 1 if i > first else end], xy[i], xy[i + 1 if i < end else first]
            if flags[i] & 1 and (ya - y) * (yb - y) >= 0 and xa != xb:
                found.append((y, xb > xa, i, (min(xa, x, xb), max(xa, x, xb))))
        first = end + 1
    out = []
    for y, top, i, span in sorted(found):
        edge = next((e for e in out if e.top == top and y - e.ys[0] <= NEAR), None)
        if edge is None:
            edge = Edge(top)
            out.append(edge)
        edge.points.append(i)
        edge.ys.append(y)
        edge.spans.append(span)
    return out, loops


def landmark(edge, key):
    low, high = min(edge.ys), max(edge.ys)
    if not edge.top:
        return BASE if -9 <= low and high <= 3 else DESC if -218 <= low and high <= -196 else None
    if 712 <= low and high <= 727:
        return CAP
    return X if 497 <= low and high <= 510 and key[0].islower() else None


def strokes(found, thick):
    """Pairs of edges with the ink of one stroke between them."""
    out, used = [], set()
    for low in found:
        if low.top:
            continue
        for high in found:
            if high.top and id(high) not in used and .5 * thick < high.y - low.y < 1.45 * thick and low.over(high):
                out.append((low, high))
                used.add(id(high))
                break
    return out


def settle(free, fixed, wish, thin):
    """The middle of each free stroke, on the middle of a pixel row.

    free holds (lower edge, upper edge, thickness) and fixed (lower edge, upper edge, bottom, top)."""
    best = None
    for shift in product((0, -64, 64), repeat=len(free)):
        put, cost = list(fixed), 0
        for (low, high, thick), move in zip(free, shift):
            middle = wish((low.y + high.y) / 2)
            row = int(middle // 64) * 64 + 32 + move
            cost += ((row - middle) / 64) ** 2
            thick = min(thick, 64) if thin else thick
            put.append((low, high, row - thick // 2, row + thick // 2))
        put.sort(key=lambda p: p[0].y)
        whites = []
        for n, (low, high, _, top) in enumerate(put):
            above = next((p for p in put[n + 1:] if p[0].over(high)), None)
            if above:
                white = (above[2] - top) / 64
                cost += 40 * max(0, .95 - white)
                whites.append((above[0].y - high.y, white))
        for (a, p), (b, q) in zip(whites, whites[1:]):
            cost += .5 * abs((p - q) - (a - b) * (p + q) / max(1, a + b))    # as uneven as drawn, not more
        if best is None or cost < best[0]:
            best = cost, put, min((w for _, w in whites), default=9)
    return best[1], best[2]


class Slots:
    """Control values, one number for all edges that keep to the same rows."""

    def __init__(self, bold):
        self.bold = bold
        self.approved = {size: zones(size, bold) for size in SIZES}
        self.numbers = {}
        for n in range(len(self.approved[10])):
            self.numbers.setdefault(tuple(self.approved[size][n] for size in SIZES), n)
        self.first = self.count = len(self.approved[10])

    def number(self, values):
        values = tuple(values)
        if values not in self.numbers:
            self.numbers[values] = self.count
            self.count += 1
        return self.numbers[values]

    def later(self):
        """The values that came after those of fit.py, in the order of their numbers."""
        return [values for values, n in self.numbers.items() if n >= self.first]


def stand(glyph, key, slots):
    """The program of a letter or a sign, or None when it has no level strokes."""
    height = 80 if slots.bold else 58
    found, loops = edges(glyph)
    pairs = strokes(found, height)
    marks = {id(e): mark for e in found if (mark := landmark(e, key)) is not None}
    places = {id(e): [] for e in found}
    for size in SIZES:
        zone = slots.approved[size]
        scale = size * .064
        fixed, free, known = [], [], {}
        for e in found:
            if id(e) in marks:
                known[e.y] = zone[marks[id(e)]]
        for low, high in pairs:
            # In steps of an eighth of a pixel, so that many strokes share a control value.
            thick = max(52, round((high.y - low.y) * scale * (1.0375 if slots.bold else 1.0345) / 8) * 8)
            if id(low) in marks:
                bottom = zone[marks[id(low)]]
                fixed.append((low, high, bottom, bottom + thick if abs(high.y - low.y - height) > 9 else bottom + zone[1]))
            elif id(high) in marks:
                top = zone[marks[id(high)]]
                fixed.append((low, high, top - thick if abs(high.y - low.y - height) > 9 else top - zone[1], top))
            else:
                free.append((low, high, zone[1] if abs(high.y - low.y - height) <= 9 else thick))
        known = known or {0: 0}

        def wish(y):
            below, above = [k for k in known if k <= y], [k for k in known if k > y]
            if below and above:
                a, b = max(below), min(above)
                return known[a] + (known[b] - known[a]) * (y - a) / (b - a)
            k = max(below) if below else min(above)
            return known[k] + (y - k) * scale

        put, white = settle(free, fixed, wish, False)
        if white < .95 and zone[1] > 64:
            put, _ = settle(free, fixed, wish, True)
        done = {id(e): known[e.y] for e in found if id(e) in marks}
        for low, high, bottom, top in put:
            done.setdefault(id(low), bottom)
            done.setdefault(id(high), top)
        for e in found:
            if id(e) in done:
                places[id(e)].append(done[id(e)])
    moves = [(i, slots.number(places[id(e)])) for e in found if places[id(e)] for i in e.points]
    if not moves:
        return None
    code = [*push(0), "RS[]", "IF[]", "SVTCA[0]", *push(*(n for move in moves for n in move)),
            *["MIAP[0]"] * len(moves)]
    touched = {i for i, _ in moves}
    loose = [i for loop in loops if not touched & set(loop) for i in loop if any(i in e.points for e in found)]
    if loose:
        ys = {i: glyph.coordinates[i][1] for i in touched}
        a, b = min(ys, key=ys.get), max(ys, key=ys.get)
        if ys[a] < ys[b]:
            code += [*push(b, a), "SRP1[]", "SRP2[]", *push(*loose), *["IP[]"] * len(loose)]
    return assemble([*code, "IUP[0]", "EIF[]"])


# ---- Marks ----

def lift(glyph, zone, slots):
    """Moves the whole mark with the top of its letters, and its foot to a whole row."""
    foot, top = min(y for _, y in glyph.coordinates), 717 if zone == CAP else 503
    rows = []
    for size in SIZES:
        scale = size * .064
        there = foot * scale + slots.approved[size][zone] - top * scale
        rows.append(round((round((there + 6) / 64) * 64 - foot * scale) / 4) * 4)
    slot = slots.number(rows)
    return assemble([*push(0), "RS[]", "IF[]", "SVTCA[0]", *push(0, 0, 0), "GC[0]", *push(slot), "RCVT[]", "ADD[]",
                     "SCFS[]", "SRP2[]",
                     *push(*range(len(glyph.endPtsOfContours))), *["SHC[0]"] * len(glyph.endPtsOfContours), "EIF[]"])


def tiers(size, cap, second):
    """The feet and tops of two marks that climb over a capital, in pixels.

    The upper one has whole rows, two for a tilde wherever they fit, so that its wave can be seen."""
    top = int(1.01 * size)
    room = top - cap
    if second == accents.TILDE:
        white, middle, upper = {3: (0, 1.1, 1.2), 4: (.25, 2, 2)}.get(room, (1, room - 2, room - 2))
        return cap + white, cap + middle, cap + upper, top
    # The dots stand on the row where those of Ü do.
    dots, after = cap + 1, cap + 1 + max(1, .092 * size)
    if second == accents.MACRON:
        upper = cap + min(room - 1, 3)
        return dots, after, upper, upper + max(1, .057 * size)
    return dots, after, after, top


def climb(glyph, second, slots):
    """Stretches each mark of a pair over a capital between two rows of its own."""
    rows = [[round(row * 16) * 4 for row in tiers(size, slots.approved[size][CAP] // 64, second)] for size in SIZES]
    places = [slots.number(column) for column in zip(*rows)]
    xy, first, code = glyph.coordinates, 0, [*push(0), "RS[]", "IF[]", "SVTCA[0]"]
    for end in glyph.endPtsOfContours:
        points = sorted(range(first, end + 1), key=lambda i: xy[i][1])
        low, *between, high = points
        foot, head = places[:2] if xy[low][1] < 850 else places[2:]
        code += [*push(high, head, low, foot), "MIAP[0]", "MIAP[0]", *push(low, high), "SRP1[]", "SRP2[]",
                 *push(*between), *["IP[]"] * len(between)]
        first = end + 1
    return assemble([*code, "EIF[]"])


def climbing(key):
    """The upper mark of such a pair, or None."""
    pairs = {accents.stack(first, second, True): second for first, seconds in accents.CLIMBING.items()
             for second in seconds}
    return pairs.get(key)


def follows(key):
    """What a mark moves with, 0 for one that stays, None for what is no mark."""
    if key == "tick" or key.endswith((".cap", ".side", ".third", ".quarter")):
        return CAP
    if key in accents.ABOVE or key.endswith(".short") or key == "dialytikatonos.iota" or key.startswith("uni03") and "." not in key:
        return X
    return 0 if combining(key[0]) or key.startswith("uni03") else None


# ---- Lines and blocks ----

CELL = ["top", "bottom", "right"] + [f"{way}{name}" for way in "yx" for name in (
    "light0", "light1", "heavy0", "heavy1", "double0", "double1")]
BETWEEN, STORE = 0, 1                   # numbers of the functions: for the shades, and for the control values


def get(n):
    return [*push(n), "RCVT[]"]


def put(n, *code):
    return [*push(n), *code, "WCVTP[]"]


def cell_rules(first):
    """Sets the rows and columns of the lines, in the control program."""
    values = dict.fromkeys(CELL, 0)
    values.update(top=cells.TOP, bottom=cells.BOTTOM, right=cells.WIDE)
    values.update(wide=cells.WIDE, tall=cells.TALL, ymiddle=cells.MIDDLE_Y,
                  xmiddle=cells.MIDDLE_X,
                  ylight=58, xlight=60, yheavy=116, xheavy=120)
    ids = {name: first + n for n, name in enumerate(values)}
    top, bottom, right, wide, tall = (ids[name] for name in ("top", "bottom", "right", "wide", "tall"))
    code = put(top, *get(top), "CEILING[]") + put(bottom, *get(bottom), "FLOOR[]")
    # On the right to the next whole pixel: less leaves a seam wherever a cell is rounded up.
    code += put(right, *get(right), "CEILING[]")
    # The shades fill the cell as a terminal rounds it, since they would show an overlap.
    code += put(wide, *get(wide), "ROUND[00]") + put(tall, *get(bottom), *get(tall), "ROUND[00]", "ADD[]")
    for way in "yx":
        middle, light, heavy = (ids[way + name] for name in ("middle", "light", "heavy"))
        a, b = ids[way + "light0"], ids[way + "light1"]
        code += put(light, *get(light), "ROUND[00]", *push(64), "MAX[]")
        code += put(heavy, *get(heavy), "ROUND[00]", *get(light), *push(64), "ADD[]", "MAX[]")
        for name, thick in (("light", light), ("heavy", heavy)):
            code += put(ids[f"{way}{name}0"], *get(middle), *get(thick), *push(32), "MUL[]", "SUB[]", "ROUND[00]")
            code += put(ids[f"{way}{name}1"], *get(ids[f"{way}{name}0"]), *get(thick), "ADD[]")
        code += put(ids[way + "double0"], *get(a), *get(light), "SUB[]")
        code += put(ids[way + "double1"], *get(b), *get(light), "ADD[]")
    return ids, list(values.values()), code


def cell_sign(glyph, key, ids):
    """Every edge on a whole pixel. The columns too, for which a glyph must ask."""
    y_places = {cells.TOP: "top", cells.TOP + cells.PAST_Y: "top", cells.BOTTOM: "bottom",
                cells.BOTTOM - cells.PAST_Y: "bottom"}
    x_places = {cells.WIDE: "right", cells.WIDE + cells.PAST_X: "right"}
    line = key in cells.BOXES
    if line:
        for way, table, places in (("y", cells.ACROSS, y_places), ("x", cells.UPRIGHT, x_places)):
            (a, b), (c, d), (e, _), (_, f) = *table["light"], *table["heavy"], *table["double"]
            names = zip((a, b, c, d, e, f), ("light0", "light1", "heavy0", "heavy1", "double0", "double1"))
            places.update({y: way + name for y, name in names})
    code = push(4, 3) + ["INSTCTRL[]"]
    for axis, places in ((0, y_places), (1, x_places)):
        known, left, others = [], [], []
        for i, point in enumerate(glyph.coordinates):
            value = point[1 - axis]
            if not glyph.flags[i] & 1:
                continue
            if value in places:
                known += [i, ids[places[value]]]
            elif axis and value <= 0:
                left += [i, 0]
            elif not line:              # the ends of dashes stay where they are
                others.append(i)
        code += [f"SVTCA[{axis}]"]
        moves = (known, len(known) // 2, "MIAP[0]"), (left, len(left) // 2, "SCFS[]"), (others, len(others), "MDAP[1]")
        for points, count, step in moves:
            code += [*push(*points), *[step] * count] if points else []
        code += [f"IUP[{axis}]"]
    return assemble(code)


def shade(glyph, ids):
    """Stretches the whole pattern to the cell in pixels."""
    xy = glyph.coordinates
    code = push(4, 3) + ["INSTCTRL[]"]
    for axis, low, high in ((0, "bottom", "tall"), (1, None, "wide")):
        ends = [f(range(len(xy)), key=lambda i: xy[i][1 - axis]) for f in (min, max)]
        code += [f"SVTCA[{axis}]", *push(ends[0], *([ids[low]] if low else [0])), "MIAP[0]" if low else "SCFS[]",
                 *push(ends[1], ids[high]), "MIAP[0]", *push(*ends), "SRP1[]", "SRP2[]",
                 *push(len(xy) - 1, len(xy), BETWEEN), "LOOPCALL[]", "POP[]"]
    return assemble(code)


def install(font, names, glyphs, composed, bold):
    slots, glyf = Slots(bold), font["glyf"]
    drawn = {*cells.BOXES, *cells.BLOCKS, *cells.SEXTANTS, *cells.SEPARATORS, cells.JOINED}
    signs = []
    for key, glyph in glyphs.items():
        if key in composed or glyph.numberOfContours < 1 or key in PLAIN or key in ("\u202f", "braille.dot"):
            continue
        if key in drawn:
            if key not in "╱╲╳":
                signs.append(key)
            continue
        zone, second = follows(key), climbing(key)
        if second:
            program = climb(glyph, second, slots)
        else:
            program = stand(glyph, key, slots) if zone is None else lift(glyph, zone, slots) if zone else None
        if program:
            glyph.program = program
    values = [0] * (slots.count - slots.first)
    ids, more, rules = cell_rules(slots.count)
    for key in signs:
        glyphs[key].program = shade(glyphs[key], ids) if key in cells.SHADES else cell_sign(glyphs[key], key, ids)
    font["cvt "].values.extend(values + more)
    font["fpgm"] = newTable("fpgm")
    font["fpgm"].program = assemble([
        # Puts one point between the two that are set, and counts down to the next.
        *push(BETWEEN), "FDEF[]", "DUP[]", "IP[]", *push(1), "SUB[]", "ENDF[]",
        # Keeps a control value under the number that is in storage 1, and counts that down.
        *push(STORE), "FDEF[]", *push(1), "RS[]", "SWAP[]", "WCVTP[]", *push(1,
            1), "RS[]", *push(1), "SUB[]", "WS[]", "ENDF[]"])
    font["maxp"].maxFunctionDefs = 2
    font["maxp"].maxStorage = 2
    prep = font["prep"].program
    code = [" ".join(prep.getAssembly())]
    later = slots.later()
    for n, size in enumerate(SIZES):
        code += ["MPPEM[]", *push(size), "EQ[]", "IF[]"]
        for part in range(0, len(later), 200):
            some = [values[n] for values in later[part:part + 200]]
            code += [*push(1, slots.first + part + len(some) - 1), "WS[]", *push(*some), *push(len(some), STORE),
                     "LOOPCALL[]"]
        code += ["EIF[]"]
    font["prep"].program = assemble(code + rules)
    programs = [glyf.glyphs[name].program for name in glyf.glyphs if hasattr(glyf.glyphs[name], "program")]
    font["maxp"].maxSizeOfInstructions = max(len(p.getBytecode()) for p in programs)
    font["maxp"].maxStackElements = 256
