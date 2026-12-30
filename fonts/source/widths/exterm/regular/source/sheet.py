"""One weight's new drawings, in the units and with the tools of the approved ones."""
import glyphs


class Sheet:
    """k.glyph("ж") keeps a drawing, k.g("ж") gives it back, old or new.

    A character is named by itself, a glyph without a code by a word. The tools of
    glyphs.py (pick, stroke, stem, bar, ...) and its measures (V, H, L, R, ...) are
    attributes here.
    """

    def __init__(self, bold):
        approved, _, tools = glyphs.design(bold)
        vars(self).update(vars(tools))
        self.approved = approved
        self.new = {}
        self.drawn = {}

    def glyph(self, *names):
        def add(f):
            for name in names:
                assert name not in self.approved and name not in self.new, name
                self.new[name] = f
            return f
        return add

    def g(self, name):
        if name not in self.drawn:
            draw = self.new.get(name) or self.approved[name]
            self.drawn[name] = draw()
        return list(self.drawn[name])
