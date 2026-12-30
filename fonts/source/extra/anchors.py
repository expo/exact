"""Where combining marks sit: the anchors of every letter, and i and j without their dots.

The seats are found on the finished outlines. The marks themselves are the accents already drawn."""
from unicodedata import category, name, normalize

import pathops

from extra.accents import ASIDE, LEAN, RISE, UNDER_TAIL
from extra.parts import CAP, X

ABOVE = dict(zip(range(0x300, 0x305), ('grave', 'acute', 'circumflex', 'tilde', 'macron.mark'))) | {
    0x306: 'breve.mark', 0x307: 'dotaccent.mark', 0x308: 'dieresis', 0x309: 'hook.mark', 0x30A: 'ring', 0x30B: 'hungarumlaut.mark', 0x30C: 'caron.mark'}
BELOW = {0x323: 'dotbelow.mark', 0x326: 'commabelow.mark'}
# Two marks on a capital are the flat ones, so that both stay in the line.
LOW = {0x300: 'grave.low', 0x301: 'acute.low', 0x302: 'circumflex.low', 0x303: 'tilde.low', 0x306: 'breve.low', 0x308: 'dieresis.low', 0x309: 'hook.low', 0x30C: 'caron.low'}
JOINED = {0x327: ('cedilla', 113), 0x328: ('ogonek.mark', 154), 0x31B: ('horn.mark', 66)}      # and where in each its anchor is
MIDDLE = -300                    # marks are drawn over a letter that stands before them
GAP, SMALL_GAP = 36, 20          # between a mark and the one above it, and between flat ones
SUNK = 12                        # how much lower a flat mark starts
FOOT = 602                       # where the marks above begin
UNDOTTED = {'i': 'dotlessi.wide', 'j': 'dotlessj.wide'}
# How far the seat above stands from the middle of the ink, where a letter leans to one side.
SEATS = ASIDE | dict(C=14, G=14, D=-14, R=-20, L=-138, J=60, h=-174, b=-150, k=-150, l=-55, d=170, c=8, r=6, f=30, t=-30)


def glyph_name(c):
    return f'uni{c:04X}'


def is_letter(c):
    return category(chr(c))[0] == 'L' and name(chr(c), '').split()[0] in ('LATIN', 'GREEK', 'CYRILLIC')


def outline(glyphs, glyph):
    path = pathops.Path()
    glyphs[glyph].draw(path.getPen(glyphSet=glyphs))
    return path


def strokes(shape, y):
    """The left and right side of each stroke at the height y."""
    slab = pathops.Path()
    pen = slab.getPen()
    pen.moveTo((-3000, y - 1))
    pen.lineTo((-3000, y + 1))
    pen.lineTo((3000, y + 1))
    pen.lineTo((3000, y - 1))
    pen.closePath()
    return sorted(part.bounds[::2] for part in pathops.op(shape, slab, pathops.PathOp.INTERSECTION).contours)


def clear(shape, middle):
    """Where a mark below fits beside what goes under the line, as near to the middle as may be."""
    ink = [side for y in range(-200, -39, 20) for side in strokes(shape, y)]
    room = 70 + 44
    for step in range(0, 600, 6):
        for x in (middle + step, middle - step):
            if all(right < x - room or left > x + room for left, right in ink):
                return x
    return middle


def seats(shape, base, middle):
    """The anchors of one letter: above, below, and for the marks that join it."""
    x0, y0, x1, y1 = shape.bounds
    aside = SEATS.get(base, 0)
    if base.isupper() and y1 < CAP + 20:
        above = X + RISE
    elif X <= y1 < X + 30:
        above = X
    else:
        above = min(y1 + GAP + X - FOOT, 980 + X - FOOT)
    below = clear(shape, middle) if y0 < -40 else middle
    feet = strokes(shape, 10)
    top = CAP if base.isupper() else X
    heads = strokes(shape, top - 50)
    joint = min(feet, key=lambda side: max(side[0] - middle, middle - side[1], 0))
    return dict(above=(middle + aside, above), below=(below, 0),
                cedilla=(min(max(middle, joint[0] + 60), joint[1] - 60), 0),
                ogonek=(feet[-1][1] - 58, 0), horn=(heads[-1][1], top))


def marks(font):
    """The feature code that sets marks on letters and on each other."""
    glyphs, cmap = font.getGlyphSet(), font.getBestCmap()
    kinds = {glyph_name(c): kind for each, kind in ((ABOVE, 'above'), (BELOW, 'below')) for c in each}
    flat = {glyph_name(c): glyph_name(c) + '.low' for c in LOW}
    kinds |= dict.fromkeys(flat.values(), 'above') | {glyph_name(0x327): 'cedilla', glyph_name(0x328): 'ogonek', glyph_name(0x31B): 'horn'}
    code, over = [], {}
    for glyph, kind in kinds.items():
        x0, _, x1, y1 = outline(glyphs, glyph).bounds
        x, y = MIDDLE, {'above': X, 'horn': X}.get(kind, 0)
        if kind == 'above':
            x = round((x0 + x1) / 2) - LEAN.get(chr(int(glyph[3:7], 16)), 0)
            low = glyph in flat.values()
            y += SUNK * low
            over[glyph] = x, round(y1) + X - FOOT + (SMALL_GAP + SUNK if low else GAP)
        code.append(f'markClass {glyph} <anchor {x} {y}> @{kind};')

    tops, lows = (' '.join(map(glyph_name, each)) for each in (ABOVE, BELOW))
    capitals = ' '.join(dict.fromkeys(g for c, g in cmap.items() if is_letter(c) and chr(c).isupper() and normalize('NFD', chr(c)) == chr(c)))
    code.append(f"""@TOPS = [{tops}];
@LOWS = [{lows}];
@CAPITALS = [{capitals}];
@HIGH = [{' '.join(flat)}];
@FLAT = [{' '.join(flat.values())}];
lookup parted {{
  sub {glyph_name(0x1ECB)} by dotlessi.wide {glyph_name(0x323)};
  sub iogonek by dotlessi.wide {glyph_name(0x328)};
  sub Ecircumflex by E {glyph_name(0x302)};
}} parted;
feature ccmp {{
  lookup undotted {{
    lookupflag UseMarkFilteringSet @TOPS;
    sub [i j]' @TOPS by [dotlessi.wide dotlessj.wide];
    sub [{glyph_name(0x1ECB)} iogonek Ecircumflex]' lookup parted @TOPS;
  }} undotted;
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

    rows = {}
    for c, glyph in cmap.items():
        if not is_letter(c) or glyph in rows:
            continue
        base = normalize('NFD', chr(c))[0]
        letter = UNDOTTED.get(base, cmap[ord(base)])
        x0, _, x1, _ = outline(glyphs, letter).bounds
        rows[glyph] = seats(outline(glyphs, UNDOTTED.get(glyph, glyph)), base, round((x0 + x1) / 2))
        if glyph in UNDOTTED:
            rows[UNDOTTED[glyph]] = rows[glyph]
        if glyph in 'gy':
            dx, dy = UNDER_TAIL[glyph]
            rows[glyph + '.short'] = rows[glyph] | dict(below=(rows[glyph]['above'][0] + dx, dy))
    code.append('feature mark {')
    for kind in dict.fromkeys(kinds.values()):
        code.append(f'  lookup {kind} {{')
        code += [f'    pos base {glyph} <anchor {round(row[kind][0])} {round(row[kind][1])}> mark @{kind};' for glyph, row in rows.items()]
        code.append(f'  }} {kind};')
    code.append('} mark;\nfeature mkmk {\n  lookup stacked {')
    code += [f'    pos mark {glyph} <anchor {x} {y}> mark @above;' for glyph, (x, y) in over.items()]
    code.append('  } stacked;\n} mkmk;')
    return '\n'.join(code)


def combining_marks(sheet):
    """The marks as glyphs without width, drawn where a letter of middling width has just been."""
    horn = [(8, X + 142), (100, X + 142), (100, X + 106, -90), (.6, .5), (-16, X - 60, 214, None), (-66, X), (.4, .6), (8, X + 96, 90)]
    sheet.glyph('horn.mark', [horn], 0, 0)
    named = {glyph_name(c): mark for c, mark in (ABOVE | BELOW).items()} | {glyph_name(c) + '.low': mark for c, mark in LOW.items()}
    for glyph, mark in named.items():
        width = max(n[0] for part in sheet.glyphs[mark][0] for n in part if not isinstance(n, float))
        sheet.overlaid[glyph] = mark, MIDDLE - width / 2
    for c, (mark, origin) in JOINED.items():
        sheet.overlaid[glyph_name(c)] = mark, MIDDLE - origin
