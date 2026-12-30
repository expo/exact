"""Grid fitting for the later characters, with the zones of hint.py.

Letters take the same landmarks as the approved ones, so that a line of Greek or Russian
stands on the same rows as a line of English. A mark above a letter moves as one with its
fellows. The lines and blocks of cells.py have zones of their own, the same in both
weights and at every size, so that cells always meet.
"""
from itertools import combinations
import unicodedata

from fontTools.ttLib.tables.ttProgram import Program

import cells
import marks
import programs
from hint import SIZES, fit
from pen import U

TALL_LOWER = "đħŧłþðĸſɓƙɗƒďľťŀßбђδζθλξβф"
DEEP = "ɋĳŋƴɖƒþɣĵģγηρςζξφχψβфђүұỵ"
DOTTED = {"i", "j", "ĳ", "į", "ị", "ɨ", "j.short"}
# Letters that only a mark calls for; other forms with a name are marks and stay as drawn.
MODELS = {"dotlessj": "j", "i.dotbelow": "i", "i.ogonek": "i", "g.short": "g", "y.short": "y",
          "j.short": "j", "dotlessj.short": "j"}

# Lines and blocks: name of the zone and its place in font units.
EDGES = {"cell_top": cells.TOP, "cell_bottom": cells.BOTTOM, "light0": 289, "light1": 358, "heavy0": 254, "heavy1": 393,
         "double0": 220, "double1": 427}


def plain(key):
    """The letter itself, then its marks."""
    return unicodedata.normalize("NFD", key if len(key) == 1 else MODELS.get(key, "-"))


def zones_of(key):
    """The landmarks a letter may touch. A point must also lie on one to be moved."""
    base = plain(key)[0]
    if not base.isalpha():
        return []
    out = ["base", "bottom"]
    if base.isupper():
        return out + ["cap", "top", "high0", "high1"]
    out += ["lower", "shoulder", "bar0", "bar1"]
    if base in TALL_LOWER or base in "bdfhkl":
        out += ["cap", "top"]
    if base in DEEP or base in "gjpqy":
        out += ["tail", "turn"]
    if base == "g":
        return ["lower", "tail", "g_shoulder", "g_turn", "g_waist0", "g_waist1", "g_low0", "g_low1"]
    if base in "mwшщ":
        out += ["m_shoulder", "w_bottom"]
    if key in DOTTED:
        out += ["dot", "dotfoot"]
    return out


def landmarks(glyph):
    """The heights that a finished letter moves, and the control value of each."""
    if not hasattr(glyph, "program"):
        return {}
    program = Program()
    program.fromBytecode(glyph.program.getBytecode())
    code = [line.split()[0] for line in program.getAssembly()]
    if "SVTCA[0]" not in code or "MIAP[0]" not in code:
        return {}
    numbers = [int(word) for word in code[code.index("SVTCA[0]"):code.index("MIAP[0]")] if word.isdigit()]
    return {glyph.coordinates[point][1]: zone for point, zone in zip(numbers[::2], numbers[1::2])}


def touch(glyph, goal, accent):
    """The points to move and the zones they go to; and the accents, as (height, lowest point, contour)."""
    xy, ends, flags = glyph.coordinates, glyph.endPtsOfContours, glyph.flags
    moves, floating, first = [], [], 0
    for n, end in enumerate(ends):
        low = min(range(first, end + 1), key=lambda i: xy[i][1])
        if accent and xy[low][1] > accent[0]:
            floating.append((xy[low][1], low, n))
            first = end + 1
            continue
        for i in range(first, end + 1):
            y = xy[i][1]
            before, after = xy[i - 1 if i > first else end][1], xy[i + 1 if i < end else first][1]
            if not flags[i] & 1 or (before - y) * (after - y) < 0:
                continue
            zone = goal(y)
            if zone is not None:
                moves += [i, zone]
        first = end + 1
    return moves, sorted(floating)


def details(size, bold):
    """Design and fitted heights for marks with two clearances to maintain."""
    k = size / 14
    cap = fit(size, bold)["cap"][1]
    h, floor, diameter = marks.Y_DOT[bold]
    mid = (floor + h + marks.Y_BOTTOM) / 2
    # One clear interval on each side of the dot. Let the tail use
    # a fourth row when the descender can accommodate it.
    down = 4 if size >= 15 else 3
    center = -1 if down == 4 else -.5
    stroke = max(.9, h * k)
    r = min(diameter * k / 2, (.88 if bold else .8) if down == 3 else 1.09)
    eye = .54 if bold else .62
    width = max(1.4, 1.28 * k)
    # Let the crests and troughs of the wave fall on different
    # rows. If both are inside the same pixel it reads as a macron.
    top = 3.06 if size <= 13 else max(3.98, 3.54 * k)
    return {
        "cup0": (floor, 1.), "cup1": (floor + h, 1. + stroke),
        "return0": (marks.Y_BOTTOM, -down - max(0, stroke - 1)),
        "return1": (marks.Y_BOTTOM + h, 1 - down),
        "below0": (mid - diameter / 2, center - r), "below1": (mid + diameter / 2, center + r),
        "halo0": (11.22, cap + 1), "halo1": (13.82, cap + 1 + 2 * width),
        "eye0": (11.9, cap + 1 + width - eye), "eye1": (13.1, cap + 1 + width + eye),
        "first_mark": (10.73, cap + max(.95, .9 * k)),
        "hat": (10.73, cap + (.72 if size <= 13 else 1.08)),
        "tone": (12.6, cap + top - .77 * k),
        "tone_bar": (13.05, cap + (4.38 if size >= 16 else 3.55) - (.49 if bold else .4) * k),
    }


def letter_table(size, bold):
    return fit(size, bold) | details(size, bold)


def accent_moves(glyph, key, floating, ids):
    """Treat the ring's eye and the two tiers of a stack independently."""
    moves = []
    if key in ("Ů", "uni030A.cap"):
        for (_, point, n), label in zip(floating, ("halo", "eye")):
            first = glyph.endPtsOfContours[n - 1] + 1 if n else 0
            last = glyph.endPtsOfContours[n]
            high = max(range(first, last + 1), key=lambda i: glyph.coordinates[i][1])
            moves.extend((point, ids[label + "0"], high, ids[label + "1"]))
    elif key in marks.STACKS:
        lower = "first_mark" if key in "ǕǗǙǛ" else "hat"
        upper = "tone_bar" if key == "Ǖ" else "tone"
        for height, point, _ in floating:
            moves.extend((point, ids[lower if height < 850 else upper]))
    return moves


def letter(glyph, key, table, ids, model, part=False):
    """An accented letter does as its plain letter, the model; the others go by their zones."""
    zones = zones_of(key)
    if not zones:
        return None

    if key == "ỵ":
        model = {round(table[zone][0] * U): ids[zone] for zone in
                 ("cup0", "cup1", "return0", "return1", "below0", "below1", "lower")}

    def goal(y):
        if model:
            return next((zone for height, zone in model.items() if abs(height - y) <= 1), None)
        far, zone = min((abs(y - table[z][0] * U), z) for z in zones)
        return ids[zone] if far < 10 else None

    parts = plain(key)
    marked = any(unicodedata.combining(c) >= 230 for c in parts)
    high = parts[0].isupper() or parts[0] in "hkld"
    accent = (714 if high else 500, "hi_accent" if high else "lo_accent") if marked else None
    moves, floating = touch(glyph, goal, accent)
    extra = accent_moves(glyph, key, floating, ids)
    if extra:
        moves.extend(extra)
        floating = []
    if not moves and not (part and floating):
        return None
    return instructions(moves, floating, ids[accent[1]] if floating else None)


def instructions(moves, floating, row):
    code = ["PUSH[]", "0", "RS[]", "IF[]", "SVTCA[0]"]
    if moves:
        code += ["PUSH[]", " ".join(map(str, moves))] + ["MIAP[0]"] * (len(moves) // 2)
    if floating:
        # The lowest accent goes to its row and the others follow it.
        _, point, _ = floating[0]
        code += ["PUSH[]", f"{point} {row}", "MIAP[0]"]
        for _, _, other in floating[1:]:
            code += ["PUSH[]", str(other), "SHC[1]"]
    return code + ["IUP[0]", "EIF[]"]


def cap_mark(glyph, key, ids):
    """Fit a combining accent to the same row as a precomposed one."""
    _, floating = touch(glyph, lambda _: None, (714, "hi_accent"))
    moves = accent_moves(glyph, key, floating, ids)
    return instructions(moves, [] if moves else floating, ids["hi_accent"])


def shade(glyph, ids):
    """Fit the repeat to the cell, preserving fractional dot sizes inside it."""
    cols = {cells.column(i / 12): i for i in cells.SHADE_X}
    rows = {cells.row(j / 12): j for j in cells.SHADE_Y}
    pairs = []
    for a, b in glyph.coordinates:
        i, j = cols[a], rows[b]
        row = "rim" if i in (0, 1, 11, 12) and 0 < j < 12 else "shade_y"
        pairs.extend((ids[f"shade_x{i}"], ids[f"{row}{j}"]))
    return programs.shade(pairs)


def cell_sign(glyph, key, ids):
    """Every edge on a whole pixel, and the lines as thick as the size allows."""
    if key in ("░", "▒", "▓"):
        return shade(glyph, ids)
    places = {y: ids[zone] for zone, y in EDGES.items()}
    # Hinted terminals already agree on whole rows. Preserve the overlap
    # in the outlines, but avoid darkening the ends of vertical strokes.
    places[cells.TOP + cells.BLEED] = ids["cell_top"]
    places[cells.BOTTOM - cells.BLEED] = ids["cell_bottom"]
    assert 1 < min(places.values()) and max(places.values()) < programs.LEFT
    rules = []
    for i, (x, y) in enumerate(glyph.coordinates):
        rule = places.get(y, glyph.flags[i] & 1)
        if x <= 0:
            rule += programs.LEFT
        elif x >= cells.WIDE:
            rule += programs.RIGHT
        elif x == cells.column(.5):
            rule += programs.HALF
        rules.append(rule)
    return programs.cell(rules)


def rim_rows(height):
    """Share the extra rows between dots and gaps in a 12-row repeat.

    At text sizes two adjacent cells can share a column. Use whole pixels
    there so drawing a half-dot twice cannot darken it. First minimize
    errors in coverage, then in the placement of each dot.
    """
    def stops(extra):
        return [i + sum(j < i for j in extra) for i in cells.SHADE_Y]

    def cost(extra):
        quarter = 3 + sum(i % 4 == 0 for i in extra)
        half = 6 + sum(i % 2 == 0 for i in extra)
        drift = sum((12 * y - i * height)**2 for i, y in enumerate(stops(extra)))
        return abs(4 * quarter - height), abs(2 * half - height), drift

    return stops(min(combinations(range(12), height - 12), key=cost))


def grid_zones(font, ids):
    """Fill even the wider cells in a run of rounded fractional advances."""
    end = ids["right_edge"]
    code = [*programs.push([end, end]), "RCVT[]", "CEILING[]", "WCVTP[]"]
    for axis, stops in (("x", cells.SHADE_X), ("y", cells.SHADE_Y)):
        low, high = ("base", "right_edge") if axis == "x" else ("cell_bottom", "cell_top")
        ids[f"shade_{axis}0"], ids[f"shade_{axis}12"] = ids[low], ids[high]
        for i in stops[1:-1]:
            zone = ids[f"shade_{axis}{i}"] = len(font["cvt "].values)
            font["cvt "].values.append(0)
            code += [*programs.push([zone, ids[high]]), "RCVT[]", *programs.push([ids[low]]), "RCVT[]",
                     "SUB[]", *programs.push([64 * i]), "MUL[]", *programs.push([64 * 12]), "DIV[]",
                     *programs.push([ids[low]]), "RCVT[]", "ADD[]"]
            if axis == "x" and i == 1:
                code += [*programs.push([64]), "MAX[]"]
            elif axis == "x" and i == 11:
                code += [*programs.push([end]), "RCVT[]", *programs.push([64]), "SUB[]", "MIN[]"]
            code.append("WCVTP[]")

    for i in range(1, 12):
        zone = ids[f"rim{i}"] = len(font["cvt "].values)
        font["cvt "].values.append(0)
        code += [*programs.push([zone, ids[f"shade_y{i}"]]), "RCVT[]", "WCVTP[]"]
    for size in SIZES:
        height = round(cells.TALL * size / 1000)
        base = round(cells.TOP * size / 1000) - height
        code += ["MPPEM[]", *programs.push([size]), "EQ[]", "IF[]"]
        for i, y in enumerate(rim_rows(height)[1:-1], 1):
            code += [*programs.push([ids[f"rim{i}"], 64 * (base + y)]), "WCVTP[]"]
        code.append("EIF[]")
    return code


def line_zones(ids):
    """Sets the line zones once per size, in the control program."""
    def scaled(units, name): return ["PUSH[]", f"{ids[name]} {ids[name]}", "RCVT[]", "ROUND[00]", "WCVTP[]"]
    first = scaled(960, "cell_top")
    # The bottom is a whole line below the top, whatever its own place would be.
    first += ["PUSH[]", f"{ids['cell_bottom']} {ids['cell_top']}", "RCVT[]", "PUSH[]", str(ids["cell_tall"]), "RCVT[]",
              "ROUND[00]", "SUB[]", "WCVTP[]"]
    first += scaled(289, "light0")
    thick = ["PUSH[]", str(ids["light_rule"]), "RCVT[]", "ROUND[00]", "PUSH[]", "64", "MAX[]"]
    first += ["PUSH[]", str(ids["light_rule"]), *thick, "WCVTP[]"]

    def sum_of(target, a, b, op="ADD[]"):
        return ["PUSH[]", f"{ids[target]} {ids[a]}", "RCVT[]", "PUSH[]", str(ids[b]), "RCVT[]", op, "WCVTP[]"]
    first += sum_of("light1", "light0", "light_rule")
    first += sum_of("double0", "light0", "light_rule", "SUB[]")
    first += sum_of("double1", "light1", "light_rule")
    # A heavy line is at least a pixel more than a light one, and that pixel goes above.
    first += ["PUSH[]", str(ids["heavy_rule"]), "PUSH[]", str(ids["heavy_rule"]), "RCVT[]", "ROUND[00]",
              "PUSH[]", str(ids["light_rule"]), "RCVT[]", "PUSH[]", "64", "ADD[]", "MAX[]", "WCVTP[]"]
    extra = ["PUSH[]", str(ids["heavy_rule"]), "RCVT[]", "PUSH[]", str(ids["light_rule"]), "RCVT[]", "SUB[]"]
    first += ["PUSH[]", f"{ids['heavy1']} {ids['light1']}", "RCVT[]", *extra, "PUSH[]", "32", "MUL[]", "ROUND[00]",
              "ADD[]", "WCVTP[]"]
    first += sum_of("heavy0", "heavy1", "heavy_rule", "SUB[]")
    return first


# The open intervals between rails matter more than their precise distance
# from the baseline. Naira and hryvnia share a pair. The peso needs room
# for four horizontal strokes within the height of its bowl.
RAILS = {
    "₦": ((3.87, "lower_rail"), (6.13, "upper_rail")),
    "₴": ((3.81, "lower_rail"), (6.19, "upper_rail")),
    "₩": ((6.15, "upper_rail"),),
    "₱": ((3.3, "bowl"), (5.42, "peso_low"), (7.46, "peso_high")),
    "₸": ((7.2, "peso_high"),),
    **dict.fromkeys("⇐⇒⇔", ((3.32, "arrow_low"), (5.74, "arrow_high"))),
}


def text_zones(font, ids, bold):
    """Reserve open rows between parallel rails and between accents."""
    def edges(y, width):
        return y - width / 2, y + width / 2

    code = []
    for size in SIZES:
        k = size / 14
        cap = fit(size, bold)["cap"][1]
        lower = int(cap * .385)
        line = max(.92, k * (.87 if bold else .76))
        bowl = max(1., k * (1.16 if bold else .92))
        arch = max(1., k * (1.24 if bold else .97))
        levels = {
            "lower_rail": edges(lower + .5, line),
            "upper_rail": edges(cap - lower - .5, line),
            "bowl": edges(min(cap - 7, 3) + .5, bowl),
            "peso_low": edges(min(cap - 5, 6) + .5, line),
            "peso_high": edges(cap - 2.5, line),
            "lari_arch": (round(9.3 * k) - arch, round(9.3 * k)),
            "lari_stems": (round(5.38 * k), round(11.18 * k)),
        }
        # Centre the parallel shafts on separate pixel rows, with a
        # little freedom to follow the axis of the original arrows.
        step = 1 if size <= 14 else 1.5
        axis = 4.53 * k
        mid = round(axis + step - .5) + .5 - step
        shaft = max(.78, k * (.98 if bold else .78))
        for side, label in ((-1, "arrow_low"), (1, "arrow_high")):
            center = .75 * (mid + side * step) + .25 * (axis + side * 1.21 * k)
            levels[label] = edges(center, shaft)

        code += ["MPPEM[]", *programs.push([size]), "EQ[]", "IF[]"]
        for zone, (_, y) in details(size, bold).items():
            code += [*programs.push([ids[zone], round(64 * y)]), "WCVTP[]"]
        for name, pair in levels.items():
            for side, edge in enumerate(pair):
                zone = name + str(side)
                if zone not in ids:
                    ids[zone] = len(font["cvt "].values)
                    font["cvt "].values.append(0)
                code += [*programs.push([ids[zone], round(64 * edge)]), "WCVTP[]"]
        code.append("EIF[]")
    return code


def rails(glyph, key, ids):
    def goal(y):
        if abs(y) <= 5:
            return ids["base"]
        if abs(y - 714) <= 5:
            return ids["cap"]
        if key == "₾":
            if abs(y - 5.38 * U) < 2:
                return ids["lari_stems0"]
            if abs(y - 11.18 * U) < 2:
                return ids["lari_stems1"]
            if 7.8 * U < y < 8.5 * U:
                return ids["lari_arch0"]
            if 9.2 * U < y < 9.4 * U:
                return ids["lari_arch1"]
            return None
        for center, zone in RAILS[key]:
            if abs(y - center * U) <= .67 * U:
                return ids[zone + str(int(y > center * U))]
        return None

    moves, _ = touch(glyph, goal, None)
    return instructions(moves, [], None)


def install(font, names, added, cell, bold):
    table = letter_table(SIZES.start, bold)
    ids = {zone: i for i, zone in enumerate(fit(SIZES.start, bold))}
    assert len(ids) == len(font["cvt "].values)
    # Cell edges come first so their indices fit in the low six bits.
    lines = {**EDGES, "cell_tall": cells.TALL, "light_rule": 69, "heavy_rule": 139,
             "right_edge": cells.WIDE}
    accents = {zone: round(y * U) for zone, (y, _) in details(SIZES.start, bold).items()}
    for zone, value in (lines | accents).items():
        ids[zone] = len(ids)
        font["cvt "].values.append(value)
    prep = font["prep"].program
    code = prep.getAssembly() + line_zones(ids) + text_zones(font, ids, bold) + grid_zones(font, ids)
    prep.fromAssembly(code)
    prep.getBytecode()

    longest = font["maxp"].maxSizeOfInstructions
    for key, name in sorted(added.items(), key=lambda item: len(plain(item[0]))):
        glyph = font["glyf"][name]
        if key in cell:
            code = cell_sign(glyph, key, ids)
        elif key in RAILS or key == "₾":
            code = rails(glyph, key, ids)
        elif key.endswith((".cap", ".side", ".third", ".quarter")):
            code = cap_mark(glyph, key, ids)
        else:
            base = plain(key)[0]
            code = letter(glyph, key, table, ids, landmarks(font["glyf"][names[base]]) if base != key else {})
        if not code:
            continue
        glyph.program = Program()
        glyph.program.fromAssembly(code)
        longest = max(longest, len(glyph.program.getBytecode()))
    font["maxp"].maxSizeOfInstructions = longest
    font["maxp"].maxStackElements = max(font["maxp"].maxStackElements, 512)
    return ids
