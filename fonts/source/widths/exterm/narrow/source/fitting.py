"""Grid fitting for the additions, sharing Narrow's existing writing lines."""
from collections import defaultdict
from unicodedata import category
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

import cells
import fit
from marks import DOTS, MACRON, form


LINES = set(cells.BOXES) | {cells.ELBOW}
FILLS = set(cells.BLOCKS + cells.SEXTANTS + cells.SEPARATORS)
FILLS.update(cells.connected(c) for c in cells.FILLS)
EDGES = {"top": 960, "bottom": -250, "height": cells.TALL, "right": 500,
         "light0": 292, "light1": 352, "heavy0": 262, "heavy1": 382,
         "double0": 232, "double1": 412, "light": 60, "heavy": 120}


def grid(ids):
    """Use the same full pixels for both weights, even outside the text hint range."""
    code = ["SVTCA[0]"]

    def set_value(target, *ops):
        code.extend([f"PUSH[] {ids[target]}", *ops, "WCVTP[]"])

    def read(key):
        return f"PUSH[] {ids[key]} RCVT[]"

    # Round the line height just once. Rounding top and bottom separately
    # darkens the end of every vertical when the two edge pixels coincide.
    set_value("top", read("top"), "ROUND[00]")
    set_value("bottom", read("top"), read("height"), "ROUND[00]", "SUB[]")
    set_value("right", read("right"), "CEILING[]")
    set_value("light0", read("light0"), "ROUND[00]")
    set_value("light", read("light"), "ROUND[00]", "PUSH[] 64", "MAX[]")
    set_value("heavy", read("heavy"), "ROUND[00]", read("light"), "PUSH[] 64", "ADD[]", "MAX[]")
    set_value("light1", read("light0"), read("light"), "ADD[]")
    set_value("double0", read("light0"), read("light"), "SUB[]")
    set_value("double1", read("light1"), read("light"), "ADD[]")
    set_value("heavy1", read("light1"), read("heavy"), read("light"), "SUB[]",
              "PUSH[] 32", "MUL[]", "ROUND[00]", "ADD[]")
    set_value("heavy0", read("heavy1"), read("heavy"), "SUB[]")
    return code


def snap(places, points, axis):
    """Batch points that go to a known line and points that round independently."""
    line, nearest = [], []
    for i, coordinate in points:
        if coordinate in places:
            line.extend((i, places[coordinate]))
        else:
            nearest.append(i)
    if not line and not nearest:
        return []
    stack = nearest + line
    return [f"SVTCA[{axis}]", "PUSH[] " + " ".join(map(str, stack)),
            *(["MIAP[0]"]*(len(line)//2)), *(["MDAP[1]"]*len(nearest))]


def cell(g, key, ids):
    edges = {960: ids["top"], -250: ids["bottom"], cells.HIGH: ids["top"], cells.LOW: ids["bottom"]}
    if key in "░▒▓":
        return snap(edges, [(i, y) for i, (_, y) in enumerate(g.coordinates) if y in edges], 0)
    if key in LINES:
        edges.update({y: ids[zone] for zone, y in EDGES.items() if zone[-1].isdigit()})
    ys = [(i, y) for i, (x, y) in enumerate(g.coordinates)
          if y in edges or (key in FILLS and g.flags[i] & 1)]
    xs = [(i, x) for i, (x, y) in enumerate(g.coordinates)
          if x in (cells.LEFT, cells.WIDE, cells.RIGHT) or (key in FILLS and x == 250)]
    code = snap(edges, ys, 0)
    if key in "╭╮╯╰":
        code.append("IUP[0]")
    return code + snap({500: ids["right"], cells.RIGHT: ids["right"]}, xs, 1)


def text(g, key, b, ids):
    """Fit new stems and bowls. Composites take their hints from the parts."""
    extra = {"y.return": "y", "dotlessj": "j", "i.ogonek": "ı",
             "n.apostrophe": "n", "d.short": "d"}
    ch = extra.get(key, key)
    if len(ch) != 1 or not category(ch).startswith("L") or ch in "ªºⁿ":
        return []
    zones = fit.lines(b)
    levels = zones["low"] + zones["cap"]
    if not ch.isupper() and ch not in "θλζξ":
        levels += zones["x"]
    if ch in "yŋŊʋɖƑƒɣƴјjђζηρςξφχψβф":
        levels += zones["tail"] + [(-192, "tail")]
    if ch in "нвзеэєөьъыњљңɛə":
        levels += [(205 if b else 221, "bar1"), (286 if b else 281, "bar2")]
    if ch in "шщ":
        levels += [(76 if b else 57, "floor")]
    if ch == "į":
        levels += [(594 if b else 602, "dot"), (726 if b else 716, "cap")]
    moves = []
    start = 0
    for end in g.endPtsOfContours:
        for i in range(start, end+1):
            if not g.flags[i] & 1:
                continue
            y = g.coordinates[i][1]
            before = g.coordinates[i-1 if i > start else end][1]
            after = g.coordinates[i+1 if i < end else start][1]
            if (before-y)*(after-y) < 0:
                continue
            label = fit.near(y, levels)
            if label:
                moves.extend((i, ids[label]))
        start = end+1
    if not moves:
        return []
    return ["PUSH[] " + " ".join(map(str, moves)), *(["MIAP[0]"]*(len(moves)//2)), "IUP[0]"]


def accent(g, ids):
    """Move the entire accent, keeping counters and diacritic pairs together."""
    point = min(range(len(g.coordinates)), key=lambda i: g.coordinates[i][1])
    label = "highMark" if g.yMin > 740 else "accent"
    code = [f"PUSH[] {point} {ids[label]} MIAP[0]"]
    start = 0
    for i, end in enumerate(g.endPtsOfContours):
        if not start <= point <= end:
            code.append(f"PUSH[] {i} SHC[1]")
        start = end+1
    return code + ["IUP[0]"]


def stack_levels(z, bold):
    """Fit two accents in the three to five rows above the rounded cap.

    The wave needs ink on either side of a pixel boundary. The macron
    gets a row to itself, with the same stroke depth as the single mark.
    """
    cap = round(.714*z)
    a, b, c, d = {
        3: (.65, 1.80, 2.30, 3.43),
        4: (.78, 2.16, 2.76, 4.26),
        5: (.86, 2.53, 3.44, 5.12),
    }[z-cap]
    diameter = min(z*(.120 if bold else .102), c-.98)
    half = z*(.034 if bold else .026)
    return dict(lower0=cap+a, lower1=cap+b, upper0=cap+c, upper1=cap+d,
                dots0=cap+a, dots1=cap+a+diameter,
                macron0=z-.5-half, macron1=z-.5+half)


def stack(g, key, ids):
    rows = {form(MACRON, "upper"): "macron", form(DOTS, "lower"): "dots"}
    row = rows.get(key, key.rsplit(".", 1)[-1])
    moves = []
    start = 0
    for end in g.endPtsOfContours:
        points = [(g.coordinates[i][1], i) for i in range(start, end+1) if g.flags[i] & 1]
        moves.extend((min(points)[1], ids[row+"0"], max(points)[1], ids[row+"1"]))
        start = end+1
    return ["PUSH[] " + " ".join(map(str, moves)), *(["MIAP[0]"]*(len(moves)//2)), "IUP[0]"]


def pack(font, routines):
    """Repeated programs, particularly those of cells, can share one FDEF."""
    library = []
    index = 0
    longest = font["maxp"].maxSizeOfInstructions
    for code, glyphs in routines.items():
        program = Program()
        program.fromAssembly(list(code))
        length = len(program.getBytecode())
        if (length-3)*(len(glyphs)-1) > 8:
            library.extend([f"PUSH[] {index} FDEF[]", *code, "ENDF[]"])
            program = Program()
            program.fromAssembly([f"PUSH[] {index} CALL[]"])
            index += 1
        for g in glyphs:
            g.program = program
        longest = max(longest, len(program.getBytecode()))
    font["fpgm"] = newTable("fpgm")
    font["fpgm"].program = Program()
    font["fpgm"].program.fromAssembly(library)
    font["maxp"].maxFunctionDefs = index
    font["maxp"].maxSizeOfInstructions = longest
    font["maxp"].maxStackElements = 128


def install(font, names, added, bold):
    cvt = font["cvt "].values
    ids = {k: i for i, k in enumerate(fit.levels(14, bold))}
    assert len(cvt) == len(ids)
    stacked = dict.fromkeys(stack_levels(14, bold), 0)
    for key, y in {**EDGES, "highMark": 793, **stacked}.items():
        ids[key] = len(cvt)
        cvt.append(y)
    prep = font["prep"].program
    code = list(prep.getAssembly()) + grid(ids)
    for z in range(11, 19):
        y = max(.792*z, round(.714*z)+1)
        code.append(f"MPPEM[] PUSH[] {z} EQ[] IF[]")
        for key, value in dict(highMark=y, **stack_levels(z, bold)).items():
            code.append(f"PUSH[] {ids[key]} {round(value*64)} WCVTP[]")
        code.append("EIF[]")
    prep.fromAssembly(code)
    prep.getBytecode()

    routines = defaultdict(list)
    for key in sorted(added):
        glyph = font["glyf"][names[key]]
        if glyph.isComposite() or not glyph.numberOfContours:
            continue
        if key in LINES or key in FILLS:
            code = cell(glyph, key, ids)
        else:
            if key.endswith((".lower", ".upper")):
                code = stack(glyph, key, ids)
            elif 574 <= glyph.yMin <= 600 or 782 <= glyph.yMin <= 808:
                code = accent(glyph, ids)
            else:
                code = text(glyph, key, bold, ids)
            if code:
                code = ["PUSH[] 0 RS[] IF[] SVTCA[0]", *code, "EIF[]"]
        if code:
            routines[tuple(code)].append(glyph)
    pack(font, routines)
