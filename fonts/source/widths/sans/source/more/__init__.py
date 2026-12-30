"""The characters that the wide sibling was given later, in all four drawings."""
from . import accents, anchors, currency, hooked, kerning, pointers, signs, small, steppe
from .frame import Sheet

# In the order in which they are drawn. Marks come first, because letters elsewhere carry them.
PARTS = [accents, hooked, steppe, small, currency, signs, pointers]
CHARS = ''.join(part.LETTERS for part in PARTS)
UPRIGHT = pointers.LETTERS      # in the italics too


def draw(sheets, upright, leaning):
    """Draw on both weights. `sheets` holds their approved letters, `upright` those of the uprights."""
    given = [dict(f) for f in sheets]
    drawn = [Sheet(f, u, given, bold, leaning) for bold, (f, u) in enumerate(zip(sheets, upright))]
    for sheet in drawn:
        for part in PARTS:
            getattr(part, part.__name__.rpartition('.')[2])(sheet)
        assert {c for c in sheet.f if len(c) == 1} == {c for c in given[0] if len(c) == 1} | {*CHARS}
    return drawn


def features(drawn, grade, leaning):
    """The features that marks and small figures need, for both weights. The letters have their
    final widths by now."""
    points = [anchors.seats(sheet) for sheet in drawn]
    return [small.features(sheet.after('⁄'))+anchors.features(at, sheet.forms)
            for sheet, at in zip(drawn, anchors.placed(*points, grade, leaning))]
