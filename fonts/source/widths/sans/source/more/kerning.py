"""Kerning of the added characters. Those that share a side with an approved letter are kerned like
it, as `kinship` says. Here are the pairs of new shapes, and how the clearance of accents and
overhangs is written for them."""
from math import ceil
from unicodedata import category

from . import currency, signs
from .pointers import LETTERS as POINTERS

STEP = 10       # clearance comes in steps, so that letters share it
IDLE = {c for c in currency.LETTERS+signs.LETTERS if category(c) in ('Sc', 'Sk', 'Sm')}


# The outside edges of paired accents, horns and hooks need more white
# than the default minimum. Only the indicated neighbours get that room.
HATS = 'ẤẦẨẪẮẰẲẴẾỀỂỄỐỒỔỖ'
PROJECTIONS = 'ơớờởỡợưứừửữựƠỚỜỞỠỢƯỨỪỬỮỰƘƳƴɗ'
SIDE = {**dict.fromkeys(PROJECTIONS, 72), 'Ғ': 86, 'ғ': 66,
        **dict.fromkeys(HATS + HATS.lower(), 68)}


def script(c):
    n = ord(c)
    if category(c)[0] == 'L':
        for each, first, last in ('Latin', 0x41, 0x250), ('Latin', 0x250, 0x2b0), ('Latin', 0x1e00, 0x1f00), \
                                 ('Greek', 0x370, 0x400), ('Cyrillic', 0x400, 0x530):
            if first <= n < last:
                return each
    return None


class Later:
    """What `spacing.fit` has to know about the characters that came later."""
    def __init__(self, approved, features):
        """`features` is code that goes with the kerning."""
        self.approved, self.features = set(approved), features

    def kerned(self, c):
        return c in self.approved or category(c) not in ('Mn', 'Zs') and c not in POINTERS

    def pairs(self, k):
        """Pairs for the new sides, in units: Regular, then an optional Bold value."""
        # The foot of A goes under a horn.
        k('ƯỨỪỬỮỰ','A',-34,-30)
        k('ƠỚỜỞỠỢ','A',-32,-30)
        k('ƠỚỜỞỠỢƯỨỪỬỮỰ','TVWY',-6)
        k('ơớờởỡợ','vwy',-4)
        # The open side of ɔ and ɛ lets a neighbour with arms come nearer than s does.
        k('kƙx','ɔɛ',-14,-12)
        k('vwyƴɣ','ɔɛ',-13,-11)

    def clearance(self, a, chars, minimum, ink, left):
        """Increase the minimum clearances where the sides project."""
        if a not in SIDE:
            return
        limits = -(left + ink[a].near(SIDE[a])).min(axis=1)
        for i, b in enumerate(chars):
            if a in HATS:
                apply = b in HATS
            elif a in HATS.lower():
                apply = b in HATS.lower() + 'ij'
            else:
                apply = script(a) == script(b)
            if apply:
                minimum[i] = limits[i]

    def clear(self, a, b, now, least):
        """The kerning of a pair that needs `least` to stay clear, and has `now`."""
        if a in self.approved and b in self.approved:
            return int(2*((least+1)//2))
        if least <= now+3 or '⁄' in a+b or None is not script(a) != script(b) is not None:
            return now
        # Letters do not stand beside signs of arithmetic, currencies or lone accents.
        if script(a) and b in IDLE or a in IDLE and script(b):
            return now
        return STEP*ceil(least/STEP)
