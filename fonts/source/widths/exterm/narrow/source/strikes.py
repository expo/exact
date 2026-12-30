"""Fill fractional terminal columns even when the renderer rounds each cell
in isolation and ignores horizontal TrueType hints. At 13 and 15 ppem
the half-em is half a pixel short. Store just those two sizes of the
rectangular fills, with two bits for coverage of the interior edges.
"""
from itertools import groupby

from fontTools.ttLib import newTable
from fontTools.ttLib.tables import E_B_D_T_ as raster, E_B_L_C_ as strikes

import cells


def fill(ch, width, height, font):
    # Divide a pixel into thirds to get the four ink levels of a 2-bit strike.
    ink = [0] * (width * height)
    for piece in cells.block(ch) if ch in cells.BLOCKS else cells.sextant(ch):
        left, low, right, high = piece.bounds
        a, b = (cells.at(x * width * 3 / cells.WIDE) for x in (left, right))
        top, bottom = (cells.at((cells.TOP-y) * height / cells.TALL) for y in (high, low))
        for row in range(top, bottom):
            for third in range(a, b):
                ink[row*width + third//3] += 1
    data = bytearray((width * height + 3) // 4)
    for i, value in enumerate(ink):
        data[i//4] |= value << (6 - 2*(i % 4))
    glyph = raster.ebdt_bitmap_format_5(None, font)
    glyph.imageData = bytes(data)
    return glyph


def line(width, height, top):
    lm = strikes.SbitLineMetrics()
    lm.ascender = lm.maxBeforeBL = top
    lm.descender = lm.minAfterBL = top - height
    lm.widthMax, lm.caretSlopeNumerator = width, 1
    lm.caretSlopeDenominator = lm.caretOffset = 0
    lm.minOriginSB = lm.minAdvanceSB = lm.pad1 = lm.pad2 = 0
    return lm


def install(font, names):
    bitmap = font["EBDT"] = newTable("EBDT")
    lookup = font["EBLC"] = newTable("EBLC")
    lookup.version = bitmap.version = 2.0
    lookup.strikes, bitmap.strikeData = [], []
    for px in (13, 15):
        width = cells.at(px * cells.WIDE / 1000)
        height = cells.at(px * cells.TALL / 1000)
        top = cells.at(px * cells.TOP / 1000)
        strike = strikes.Strike()
        table = strike.bitmapSizeTable
        table.hori, table.vert = line(width, height, top), line(width, height, top)
        table.colorRef, table.flags, table.bitDepth = 0, 1, 2
        table.ppemX = table.ppemY = px
        metrics = strikes.BigGlyphMetrics()
        metrics.height, metrics.width = height, width
        metrics.horiBearingX, metrics.horiBearingY = 0, top
        metrics.vertBearingX, metrics.vertBearingY = -(width//2), 0
        metrics.horiAdvance, metrics.vertAdvance = width, height

        # The contextual outlines and the ordinary ones share the bitmap.
        images = {names[c]: fill(c, width, height, font) for c in cells.FILLS}
        indices = {k: font.getGlyphID(k) for k in images}
        for c in cells.FILLS:
            alt = cells.connected(c)
            if alt in names:
                images[names[alt]] = images[names[c]]
                indices[names[alt]] = indices[names[c]]
        keys = sorted(images, key=font.getGlyphID)

        def consecutive(item):
            i, key = item
            return font.getGlyphID(key)-i, indices[key]-i

        for _, group in groupby(enumerate(keys), consecutive):
            idx = strikes.eblc_index_sub_table_2(None, font)
            idx.indexFormat, idx.imageFormat = 2, 5
            idx.imageSize = (width * height + 3) // 4
            idx.metrics = metrics
            idx.names = [key for i, key in group]
            strike.indexSubTables.append(idx)
        lookup.strikes.append(strike)
        bitmap.strikeData.append(images)
