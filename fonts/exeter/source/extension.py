"""Draw with the masters' tools before the final slant, then assemble composites."""
from types import SimpleNamespace

from drawing import adv, compose, encoding
import alphabet
import cyrillic
import greek
import notation
import diacritics
import fitting


SAME = dict(zip('АВЕКМНОРСТХІЈЅаеорсухіјѕ', 'ABEKMHOPCTXIJSaeopcyxijs'))
SAME.update(zip('ΑΒΕΖΗΙΚΜΝΟΡΤΥΧΓΠΦομ', 'ABEZHIKMNOPTYXГПФoµ'))
SAME.update(zip('ӘәһƉ·;ΩҮ', 'ƏəhÐ·;ΩY'))
SAME.update(zip('ЁёЇїЀѐΪΫ', 'ËëÏïÈèÏŸ'))


class Design:
    def __init__(self, tools):
        self.f = SimpleNamespace(**tools)
        self.italic = 'LEAN' in tools
        self.lean = tools.get('LEAN', 0)
        self.bold = self.f.ST > 120
        self.s = self.f.ST
        self.cap = self.f.CS
        self.same = SAME.copy()
        self.original = {chr(c) for c in encoding}
        if self.italic:
            self.same.update(zip('ипт', 'unm'))

    def v(self, regular, bold):
        return bold if self.bold else regular

    def roll(self, p, middle, amount=.052):
        if self.italic:
            return self.f.roll(p, middle, amount)
        return p

    def still(self, p, y=256, fraction=1):
        if self.italic:
            return self.f.still(p, y, fraction)
        return p

    def finish(self):
        for c, b in self.same.items():
            compose(c, adv(b), (b, 0, 0))
        diacritics.assemble(self)
        fitting.adjustments(self)

    def classes(self):
        return diacritics.classes()

    def dotless(self):
        return diacritics.dotless()

    def positions(self):
        return diacritics.positions(self)

    def kerning(self, pairs):
        return fitting.classes(self, pairs)


def draw(tools):
    d = Design(tools)
    cyrillic.draw(d)
    greek.draw(d)
    alphabet.draw(d)
    notation.draw(d)
    diacritics.draw(d)
    return d
