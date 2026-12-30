"""Shared TrueType routines for the added glyphs.

A line or block uses one byte per point. Shades use two, one for
each axis. The earlier letters keep their original programs.
"""
from collections import Counter

from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program


def program(code):
    p = Program()
    p.fromAssembly(code)
    return p


def push(values):
    return ["PUSH[]", " ".join(map(str, values))]


# Work backwards in point order. INSTCTRL is local to the cell glyph:
# ask subpixel interpreters to honour its horizontal moves too.
def grid_loop(function):
    return [*push([4, 3]), "INSTCTRL[]", "SVTCA[0]", "DUP[]", *push([function]), "LOOPCALL[]", "POP[]"]


# In a rule byte the high two bits control x. In the low six, 0 leaves
# y alone, 1 rounds it, and higher numbers are control value indices.
LEFT, RIGHT, HALF = 64, 128, 192


def cell_point(ids):
    def move(flag, zone):
        target = ["MDAP[1]"] if zone is None else [*push([ids[zone]]), "MIAP[0]"]
        return [*push([flag]), "SUB[]", *push([2]), "CINDEX[]", *target]

    return [
        *push([1]), "SUB[]", "SWAP[]",              # ... point rule
        "DUP[]", *push([LEFT]), "GTEQ[]", "IF[]", "SVTCA[1]",
        "DUP[]", *push([HALF]), "GTEQ[]", "IF[]", *move(HALF, None),
        "ELSE[]", "DUP[]", *push([RIGHT]), "GTEQ[]", "IF[]", *move(RIGHT, "right_edge"),
        "ELSE[]", *move(LEFT, "base"), "EIF[]", "EIF[]", "SVTCA[0]", "EIF[]",
        "DUP[]", "IF[]",
        "DUP[]", *push([1]), "EQ[]", "IF[]", "POP[]", "DUP[]", "MDAP[1]",
        "ELSE[]", *push([2]), "CINDEX[]", "SWAP[]", "MIAP[0]", "EIF[]",
        "ELSE[]", "POP[]", "EIF[]",                 # ... point
    ]


# Each shade point is an (x zone, y zone) pair. Pull the zones up past
# the counter, keeping it on the stack for the next point.
SHADE_POINT = [
    *push([1]), "SUB[]",
    "SVTCA[0]", "DUP[]", *push([3]), "MINDEX[]", "MIAP[0]",
    "SVTCA[1]", "DUP[]", *push([3]), "MINDEX[]", "MIAP[0]",
]


def cell(rules):
    return [*push([*rules, len(rules), 0]), "CALL[]"]


def shade(pairs):
    return [*push([*pairs, len(pairs) // 2, 2]), "CALL[]"]


def call(args, number):
    return program([*push([*args, number]), "CALL[]"])


def compact(font, names, zones):
    """Share common hint sequences, then factor out the letter fitting loop."""
    glyphs = [font["glyf"][n] for n in names if hasattr(font["glyf"][n], "program")]
    counts = Counter(bytes(g.program.getBytecode()) for g in glyphs)
    routines = [grid_loop(1), cell_point(zones), grid_loop(3), SHADE_POINT]
    calls = {}
    loops = {}

    def define(body):
        routines.append(body)
        return len(routines) - 1

    for glyph in glyphs:
        data = bytes(glyph.program.getBytecode())
        if not data or data[-1] == 0x2b:               # cell, already a CALL
            continue
        if data in calls:
            glyph.program = calls[data]
            continue
        p = Program()
        p.fromBytecode(data)
        body = p.getAssembly()
        if (len(data) - 3) * (counts[data] - 1) > 8:
            calls[data] = glyph.program = call([], define(body))
            continue
        # A letter with no floating marks is a list of (point, zone)
        # pairs. Move the conditional and all the MIAPs into one routine.
        words = [line.split("/*")[0].replace(" ", "").strip() for line in body]
        count = words.count("MIAP[0]")
        if not count or words[-count - 2:] != ["MIAP[0]"] * count + ["IUP[0]", "EIF[]"]:
            continue
        args = [int(word) for word in words[words.index("SVTCA[0]") + 1:] if word.isdigit()]
        assert len(args) == count * 2
        if count not in loops:
            loops[count] = define([*push([0]), "RS[]", "IF[]", "SVTCA[0]", *(["MIAP[0]"] * count),
                                   "IUP[0]", "ELSE[]", "CLEAR[]", "EIF[]"])
        glyph.program = call(args, loops[count])

    fpgm = font["fpgm"] = newTable("fpgm")
    code = []
    for i, routine in enumerate(routines):
        code += [*push([i]), "FDEF[]", *routine, "ENDF[]"]
    fpgm.program = program(code)
    limits = font["maxp"]
    limits.maxFunctionDefs = len(routines)
    limits.maxSizeOfInstructions = max(len(g.program.getBytecode()) for g in font["glyf"].glyphs.values()
                                       if hasattr(g, "program"))
