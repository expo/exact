"""Lossless sharing of finished outlines in both weights.

Keep every part at its absolute design coordinates. A translated component
would be scaled and rounded twice at small sizes. The two masters use the
same cuts and component names, including when their hints differ.
"""
from collections import Counter
from itertools import groupby

from fontTools.ttLib.tables._g_l_y_f import Glyph, GlyphComponent, GlyphCoordinates
from fontTools.ttLib.tables.ttProgram import Program

import cells
import fitting
import programs
from hint import SIZES


def composite(parts):
    glyph = Glyph()
    glyph.numberOfContours = -1
    glyph.components = []
    for name in parts:
        part = GlyphComponent()
        part.glyphName = name
        part.x = part.y = part.flags = 0
        glyph.components.append(part)
    return glyph


def dots(font, names):
    """Build each braille cell from the eight original, individually fitted dots."""
    glyf = font["glyf"]
    for mask in range(1, 256):
        if mask.bit_count() == 1:
            continue
        # Reuse a whole column wherever possible. Each column is at most four dots.
        left, right = mask & 0x47, mask & 0xb8
        pieces = [left, right] if left and right else [1 << i for i in range(8) if mask & (1 << i)]
        glyph = composite(names[chr(0x2800 + i)] for i in pieces)
        glyph.recalcBounds(glyf)
        glyf[names[chr(0x2800 + mask)]] = glyph


def section(glyph, start, end):
    """Copy a run of complete contours, retaining point order."""
    first = glyph.endPtsOfContours[start - 1] + 1 if start else 0
    last = glyph.endPtsOfContours[end - 1] + 1
    part = Glyph()
    part.numberOfContours = end - start
    part.coordinates = GlyphCoordinates(glyph.coordinates[first:last])
    part.flags = glyph.flags[first:last]
    part.endPtsOfContours = [i - first for i in glyph.endPtsOfContours[start:end]]
    part.program = Program()
    part.recalcBounds(None)
    return part


def signature(glyph):
    return (tuple(glyph.coordinates), tuple(glyph.endPtsOfContours),
            bytes(glyph.flags), bytes(glyph.program.getBytecode()))


def sections(glyph, key):
    """Locate separate accents above and below a letter."""
    base = fitting.plain(key)[0]
    high = 714 if base.isupper() or base in "hkld" else 500
    groups = []
    first = 0
    for end in glyph.endPtsOfContours:
        y = [q[1] for q in glyph.coordinates[first:end + 1]]
        # The dot in ỵ sits inside the return and straddles the baseline.
        under = max(y) < (100 if key == "ỵ" else 0)
        groups.append("over" if min(y) > high else "under" if under else "body")
        first = end + 1
    i = 0
    for kind, run in groupby(groups):
        end = i + len(list(run))
        yield kind, i, end
        i = end


def letters(fonts, names, added, zones):
    """Find worthwhile common bodies and accents after curve fitting and hinting."""
    glyfs = [f["glyf"] for f in fonts]
    tables = [fitting.letter_table(SIZES.start, bold) for bold in (False, True)]
    originals = {}
    for name in fonts[0].getGlyphOrder():
        pair = [g[name] for g in glyfs]
        if all(g.numberOfContours > 0 for g in pair):
            originals.setdefault(tuple(map(signature, pair)), name)

    # Include the hint programs in the identity. The same contours carrying
    # different instructions need separate entries even if the ink matches.
    parts, plans = {}, {}
    counts = Counter()
    for key, name in added.items():
        if len(key) != 1 or not key.isalpha() or len(fitting.plain(key)) < 2:
            continue
        pair = [g[name] for g in glyfs]
        cuts = list(sections(pair[0], key))
        if len(cuts) < 2 or cuts != list(sections(pair[1], key)):
            continue
        base = names.get(fitting.plain(key)[0])
        if not base:
            continue
        plan = []
        for _, start, end in cuts:
            pieces = []
            for glyph, glyf, table, ids in zip(pair, glyfs, tables, zones):
                part = section(glyph, start, end)
                if glyph.program.getBytecode():
                    code = fitting.letter(part, key, table, ids, fitting.landmarks(glyf[base]), part=True)
                    if code:
                        part.program.fromAssembly(code)
                pieces.append(part)
            sig = tuple(map(signature, pieces))
            parts.setdefault(sig, pieces)
            counts[sig] += 1
            plan.append(sig)
        plans[name] = plan

    # A component has its own metrics, post name and loca entry. Leave one-off
    # drawings flat when storing those would cost more than they save.
    def cost(sig):
        if sig in originals:
            return 0
        return (len(parts[sig][0].compile(None)) + 16) / counts[sig]

    shared = dict(originals)
    for name, plan in plans.items():
        # Keep ỵ in two parts even though its full return and round dot
        # both have special instructions and cannot be reused elsewhere.
        packed_size = 10 + 6 * len(plan) + sum(map(cost, plan))
        if name != names["ỵ"] and packed_size >= len(glyfs[0][name].compile(None)):
            continue
        for sig in plan:
            if sig in shared:
                continue
            label = shared[sig] = f"p{len(shared) - len(originals)}"
            for font, glyph in zip(fonts, parts[sig]):
                font["glyf"][label] = glyph
                font["hmtx"][label] = cells.WIDE, glyph.xMin
        for glyf in glyfs:
            glyph = composite(shared[sig] for sig in plan)
            glyph.recalcBounds(glyf)
            glyf[name] = glyph


def duplicates(fonts, new):
    """A spacing sign and a mark sometimes have the very same drawing.

    An unhinted original can also supply a hinted copy. Keep its instructions
    on the composite, so the two uses still fit to different rows.
    """
    glyfs = [font["glyf"] for font in fonts]
    exact, bare = {}, {}
    for name in fonts[0].getGlyphOrder():
        pair = [glyf[name] for glyf in glyfs]
        if not all(g.numberOfContours > 0 for g in pair):
            continue
        sig = tuple(map(signature, pair))
        shape = tuple(s[:-1] for s in sig)
        model = exact.get(sig) or bare.get(shape)
        if model and name in new:
            for glyf, original in zip(glyfs, pair):
                glyph = composite([model])
                if sig not in exact and original.program.getBytecode():
                    glyph.program = original.program
                glyph.recalcBounds(glyf)
                glyf[name] = glyph
        else:
            exact[sig] = name
            if not any(s[-1] for s in sig):
                bare[shape] = name


def pack(fonts, names, added, zones):
    start = len(fonts[0].getGlyphOrder())
    letters(fonts, names, added, zones)
    new = [*added.values(), *fonts[0]["glyf"].glyphOrder[start:]]
    duplicates(fonts, set(new))
    for font, ids in zip(fonts, zones):
        dots(font, names)
        order = font["glyf"].glyphOrder
        font.setGlyphOrder(order)
        font["maxp"].numGlyphs = len(order)
        programs.compact(font, new, ids)
