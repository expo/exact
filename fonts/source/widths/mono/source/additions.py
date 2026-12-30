"""Append the new designs after the released glyphs, pairing both weights."""
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables._g_l_y_f import Glyph

from letters import Weight
from pen import glyph_pair


def name(key, cmap):
    if len(key) != 1:
        return key
    cp = ord(key)
    return cmap.get(cp, f'uni{cp:04X}' if cp < 65536 else f'u{cp:05X}')


def component_glyph(parts, pairs, cmap):
    pen = TTGlyphPen(pairs)
    for part in parts:
        key, x, y = (part, 0, 0) if isinstance(part, str) else part
        ref = name(key, cmap)
        assert ref in pairs and int(x) == x and int(y) == y
        pen.addComponent(ref, (1, 0, 0, 1, x, y))
    return pen.glyph(componentFlags=0)


def append(pairs, cmap, modules):
    """A drawing is a Shape, a tuple of placements, or the empty Braille cell."""
    for module in modules:
        sheets = [module.draw(Weight(bold)) for bold in (False, True)]
        assert list(sheets[0]) == list(sheets[1])
        for key, a in sheets[0].items():
            b = sheets[1][key]
            label = name(key, cmap)
            assert label not in pairs, label
            if a is None:
                glyphs = Glyph(), Glyph()
            elif isinstance(a, tuple):
                assert [part[0] if isinstance(part, tuple) else part for part in a] == [
                    part[0] if isinstance(part, tuple) else part for part in b]
                glyphs = tuple(component_glyph(parts, pairs, cmap) for parts in (a, b))
            else:
                try:
                    glyphs = glyph_pair(a, b)
                except Exception as exc:
                    raise ValueError(f'Incompatible drawings for {key}') from exc
            pairs[label] = glyphs
            if len(key) == 1:
                cmap[ord(key)] = label
