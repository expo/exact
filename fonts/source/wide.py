"""The characters added to the first release, in all four masters."""
from accents import accents
from anchors import anchor
from compose import released
from currency import currency
from drawing import art, oval
from frame import Frame
from hooked import hooked
from pointers import pointers
from signs import signs
from small import small
from steppe import steppe


class Wide(Frame):
    def dot(self, x, y, size):
        """A dot that stays round when the letter leans."""
        return oval(x - size, y - size, x + size, y + size, .57).transform(1, 0, -self.lean, 1, self.lean * y, 0)


def wide(weight, lean):
    if not released:
        released.update(art)
    f = Wide(weight, lean)
    accents(f)
    hooked(f)
    steppe(f)
    small(f)
    currency(f)
    signs(f)
    pointers(f)
    anchor(f)
