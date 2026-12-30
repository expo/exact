"""Combining marks, and where they sit: the anchors of every letter, and i and j without their dots.

The marks are the accents already drawn. The seats are found on the finished outlines."""
from unicodedata import category, name, normalize

import pathops
from pen import A, V, draw, shift
from glyphs import AIR, CAP, X
from shared import put, raw
from accents import OVER, UNDER_TAIL

ABOVE = {0x300: "grave", 0x301: "acute", 0x302: "circumflex", 0x303: "tilde", 0x304: "macron", 0x306: "breve",
         0x307: "dotaccent", 0x308: "dieresis",
         0x309: "hook", 0x30A: "ring", 0x30B: "hungarumlaut", 0x30C: "caron"}
BELOW = {0x323: "dotbelow", 0x326: "commabelow"}
JOINED = {0x327: ("cedilla", 6), 0x328: ("ogonek", 0), 0x31B: ("horn", 0)}               # and where in each its anchor is
FLAT = (0x300,
        0x301, 0x302, 0x303, 0x306, 0x308, 0x309, 0x30C)      # two marks on a capital are the flat ones, so that both stay in the line
NARROW = (0x302, 0x303, 0x304, 0x306, 0x30C)                         # and over i and j these are the narrow ones
MIDDLE = -228                                        # marks are drawn over a letter that stands before them
GAP, SMALL_GAP = 34, 20                              # between a mark and the one above it, and between flat ones
SUNK = 12                                            # how much lower a flat mark starts
FOOT = 604                                           # where the marks above begin
SEATS = OVER | dict(b=97, k=97, d=343, t=128, f=150)
UNDOTTED = {"i": "ı", "j": "dotlessj"}


def is_letter(c):
    return len(c) == 1 and category(c)[0] == "L" and name(c, "").split()[0] in ("LATIN", "GREEK", "CYRILLIC")


def outline(contours):
    path = pathops.Path()
    for c in contours:
        draw(path.getPen(), c)
    path.simplify()
    return path


def strokes(shape, y):
    """The left and right side of each stroke at the height y."""
    slab = pathops.Path()
    draw(slab.getPen(), [(-3000, y - 1), (-3000, y + 1), (3000, y + 1), (3000, y - 1)])
    return sorted(part.bounds[::2] for part in pathops.op(shape, slab, pathops.PathOp.INTERSECTION).contours)


def clear(shape, middle):
    """Where a mark below fits beside what goes under the line, as near to the middle as may be."""
    ink = [side for y in range(-200, -39, 20) for side in strokes(shape, y)]
    room = 59 + 34
    for step in range(0, 600, 6):
        for x in (middle + step, middle - step):
            if all(right < x - room or left > x + room for left, right in ink):
                return x
    return middle


def seats(G, c, alike):
    """The anchors of one letter: above, below, and for the marks that join it."""
    base = normalize("NFD", c)[0]
    base = alike.get(base, base)
    shape = outline(G[UNDOTTED.get(c, c)][1])
    x0, _, x1, _ = outline(G[UNDOTTED.get(base, base)][1]).bounds
    middle, (_, y0, _, y1) = (x0 + x1) / 2, shape.bounds
    aside = SEATS[base] + AIR // 2 if base in SEATS else middle
    if base == "i" and G[c][0] > G["i"][0]:           # î and ï are wider than i
        aside = middle = G[c][0] / 2
    if base.isupper() and y1 < CAP + 20:
        above = X + 160
    elif X <= y1 < X + 30:
        above = X
    else:
        above = min(y1 + GAP, 980) + X - FOOT
    feet, top = strokes(shape, 10), CAP if base.isupper() else X
    heads = strokes(shape, top - 50)
    joint = min(feet, key=lambda side: max(side[0] - middle, middle - side[1], 0))
    return dict(above=(aside, above), below=(clear(shape, middle) if y0 < -40 else middle, 0),
                cedilla=(min(max(middle, joint[0] + 46), joint[1] - 46), 0), ogonek=(feet[-1][1] - 40, 0), horn=(heads[-1][1], top))


def add(G, M):
    """The marks as glyphs without width."""
    M["commabelow"] = [shift(k, -G["Ș"][0] / 2) for k in G["Ș"][1][-1:]]
    M["horn"] = [[(6, 672), (82, 672), (82, 638), A(-12, 468, 270, 218, .60, .5), (-34, 530), A(6, 628, 36, 90, .55, .62)]]
    for c, m in (ABOVE | BELOW).items():
        G[chr(c)] = 0, [shift(k, MIDDLE) for k in M[m]]
    for c in FLAT:
        G[f"uni{c:04X}.low"] = 0, [shift(k, MIDDLE) for k in M[ABOVE[c] + ".low"]]
    for c in NARROW:
        G[f"uni{c:04X}.i"] = 0, [shift(k, MIDDLE) for k in M[ABOVE[c] + ".i"]]
    for c, (m, x) in JOINED.items():
        G[chr(c)] = 0, [shift(k, MIDDLE - x) for k in M[m]]
    w, cs = raw(G, "j")
    put(G, "dotlessj", w, cs[:1])


def features(G, name, alike):
    """The feature code that sets marks on letters and on each other."""
    kinds = {chr(c): "above" for c in ABOVE} | {chr(c): "below" for c in BELOW} | {chr(c): m for c, (m, _) in JOINED.items()}
    low, narrow = ([f"uni{c:04X}.{end}" for c in each] for each, end in ((FLAT, "low"), (NARROW, "i")))
    kinds |= dict.fromkeys(low + narrow, "above")
    code, over = [], {}
    for c, kind in kinds.items():
        flat = c in low
        y = {"above": X, "horn": X}.get(kind, 0) + SUNK * flat
        if kind == "above":
            over[c] = round(outline(G[c][1]).bounds[3]) + X - FOOT + (SMALL_GAP + SUNK if flat else GAP)
        code.append(f"markClass {name(c)} <anchor {MIDDLE} {y}> @{kind};")

    names = lambda each: " ".join(name(c) for c in each)
    letters = [c for c in G if is_letter(c)]
    capitals = [c for c in letters if c.isupper() and normalize("NFD", c) == c]
    dotless = f"{name('ı')} dotlessj"
    code.append(f"""@TOPS = [{names(map(chr, ABOVE))}];
@LOWS = [{names(map(chr, BELOW))}];
@CAPITALS = [{names(capitals)}];
@HIGH = [{names(map(chr, FLAT))}];
@FLAT = [{' '.join(low)}];
@WIDE = [{names(map(chr, NARROW))}];
@NARROW = [{' '.join(narrow)}];
lookup parted {{
  sub {name('ị')} by {name('ı')} {name(chr(0x323))};
  sub {name('į')} by {name('ı')} {name(chr(0x328))};
  sub {name('Ê')} by E {name(chr(0x302))};
}} parted;
feature ccmp {{
  lookup undotted {{
    lookupflag UseMarkFilteringSet @TOPS;
    sub [i j]' @TOPS by [{dotless}];
    sub [{names('ịįÊ')}]' lookup parted @TOPS;
  }} undotted;
  lookup slender {{
    lookupflag UseMarkFilteringSet @TOPS;
    sub [{dotless}] @WIDE' by @NARROW;
    sub [{dotless}] @TOPS @WIDE' by @NARROW;
  }} slender;
  lookup lower {{
    lookupflag UseMarkFilteringSet @TOPS;
    sub @CAPITALS @HIGH' @TOPS by @FLAT;
  }} lower;
  lookup upper {{
    lookupflag 0;
    sub @FLAT @HIGH' by @FLAT;
  }} upper;
  lookup shortened {{
    lookupflag UseMarkFilteringSet @LOWS;
    sub [g y]' @LOWS by [g.short y.short];
  }} shortened;
}} ccmp;""")

    rows = {name(c): seats(G, c, alike) for c in letters}
    rows["dotlessj"] = rows["j"]
    for c in "gy":
        dx, dy = UNDER_TAIL[c]
        rows[c + ".short"] = rows[c] | dict(below=(rows[c]["above"][0] + dx, dy))
    code.append("feature mark {")
    for kind in dict.fromkeys(kinds.values()):
        code.append(f"  lookup {kind} {{")
        code += [f"    pos base {glyph} <anchor {round(row[kind][0])} {round(row[kind][1])}> mark @{kind};" for glyph, row in rows.items()]
        code.append(f"  }} {kind};")
    code.append("} mark;\nfeature mkmk {\n  lookup stacked {")
    code += [f"    pos mark {name(c)} <anchor {MIDDLE} {y}> mark @above;" for c, y in over.items()]
    code.append("  } stacked;\n} mkmk;")
    return "\n".join(code)
