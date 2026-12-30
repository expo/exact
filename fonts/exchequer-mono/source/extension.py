"""Shared drawings for the two fixed-width styles."""
import pathops
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

from draw import join, make_glyph, move
import alphabet, cyrillic, greek, diacritics, positioning
import cells, currencies, indices, keys, relations


class Sheet(dict):
    """Keep drawings centred on 300 until the final three-unit shift."""

    def __init__(self, font):
        super().__init__()
        self.font = font
        self.sources = font.getGlyphSet()
        self.names = {chr(c): name for c, name in font.getBestCmap().items()}
        self.old = set(self.names)
        self.parts = {}
        self.bold = font["OS/2"].usWeightClass == 700
        self.x = self.w(548, 552)
        self.over = self.w(13, 14)
        self.stem = self.w(94, 140)
        self.cap = self.w(96, 146)
        self.round = self.w(98, 148)
        self.bar = self.w(76, 106)

    def w(self, regular, bold):
        return bold if self.bold else regular

    def __missing__(self, key):
        path = pathops.Path()
        self.sources[self.names[key]].draw(TransformPen(path.getPen(), (1, 0, 0, 1, -3, 0)))
        self[key] = path
        return path

    def compose(self, key, *parts):
        """Parts are keys or (key, dx, dy). Keep a path for subsequent joins."""
        placed = [(p, 0, 0) if isinstance(p, str) else p for p in parts]
        self.parts[key] = placed
        self[key] = join(*(move(self[c], x, y) for c, x, y in placed))

    def share(self, letters, models):
        for ch, model in zip(letters, models, strict=True):
            self.compose(ch, model)

    def save(self):
        f = self.font
        order = f.getGlyphOrder()
        glyf = f['glyf']
        for key, path in self.items():
            if key in self.old:
                continue
            if len(key) == 1:
                name = f'uni{ord(key):04X}' if ord(key) < 65536 else f'u{ord(key):X}'
            else:
                name = key
            assert name not in glyf, name
            self.names[key] = name
            if key in self.parts:
                pen = TTGlyphPen(glyf)
                for ref, dx, dy in self.parts[key]:
                    pen.addComponent(self.names[ref], (1, 0, 0, 1, dx, dy))
                glyph = pen.glyph(componentFlags=0)
            else:
                glyph = make_glyph(move(path, 3, 0) if path else None, .4)
            glyf.glyphs[name] = glyph
            order.append(name)
            glyph.recalcBounds(glyf)
            f["hmtx"].metrics[name] = (606, getattr(glyph, 'xMin', 0))
        f.setGlyphOrder(order)
        glyf.glyphOrder = order
        f['maxp'].numGlyphs = len(order)

        cmap = {ord(c): n for c, n in self.names.items() if len(c) == 1}
        for table in f['cmap'].tables:
            if table.isUnicode():
                table.cmap.update({cp: n for cp, n in cmap.items() if cp < 65536})
        for platform, encoding in ((0, 4), (3, 10)):
            table = CmapSubtable.newSubtable(12)
            table.platformID, table.platEncID = platform, encoding
            table.language, table.cmap = 0, cmap
            f["cmap"].tables.append(table)
        f['OS/2'].recalcUnicodeRanges(f)
        f['OS/2'].recalcCodePageRanges(f)


def extend(font):
    g = Sheet(font)
    for module in (greek, alphabet, cyrillic, diacritics, indices, currencies,
                   relations, keys, cells, positioning):
        module.draw(g)
    g.save()
    cells.fit_edges(g)
    positioning.install(g)
