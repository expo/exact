"""Carry the pair on the matching side, then fit projecting tips and tails."""
from collections import defaultdict

import numpy as np
from italicspace import nearby, profiles
from spacing import TABULAR

SMALL_HORNS = 'ơớờởỡợưứừửữự'
LARGE_HORNS = 'ƠỚỜỞỠỢƯỨỪỬỮỰ'
STACKED = ('ấầẩẫắằẳẵếềểễốồổỗẤẦẨẪẮẰẲẴẾỀỂỄỐỒỔỖ'
           'ǎǐǒǔǖǘǚǜǍǏǑǓǕǗǙǛảẻỉỏủỷ')
# Parts that stand out from the plain letter: who carries them, on which side,
# between which heights, and the white they keep from the neighbour.
CLEAR = [
    (SMALL_HORNS, 'right', 380, 730, (46, 42)),
    (LARGE_HORNS, 'right', 590, 900, (46, 42)),
    (STACKED, 'right', 560, 1020, (44, 40)),
    (STACKED, 'left', 560, 1020, (44, 40)),
    ('ɓƙɗƳƘ', 'right', 540, 800, (44, 40)),
    ('ƴ', 'right', 360, 640, (44, 40)),
    ('ƁƊƑƒ', 'left', -260, 760, (40, 38)),
    ('ɖқңҳҷҗҚҢҲҶҖ', 'right', -260, -8, (38, 36)),
    ('ғҒ', 'left', 236, 420, (44, 42)),
]
DIGITS = '0123456789'
FLAT = 'īĩĭ'       # marks wider than the i, which meet the serif of a capital
SIGNS = '₡₵₲₱₸₾₩₴₦₹₺₽₿₪₫'


def fit(d):
    old = d.kern
    added = sorted(d.raw.keys() - d.old - d.mark_names)
    d.text = d.before + added
    tab = [d.name(c) + '.tnum' for c in TABULAR]
    chars = d.text + tab
    kern = old.copy()
    parents = d.parents

    def edge(c, side):
        while c in parents:
            c = parents[c][side]
        return c

    left = {c: edge(c, 0) for c in chars}
    right = {c: edge(c, 1) for c in chars}
    # Accent variants follow local adjustments to their own base. A
    # hooked letter may share one side but still need its own exceptions.
    variants = defaultdict(list)
    for c in d.text:
        b = c
        variants[b].append(c)
        while b in d.recipes and d.recipes[b][1]:
            b = d.recipes[b][0]
            variants[b].append(c)
    for a in added:
        for b in chars:
            for first, last in [(a, b), (b, a)]:
                pair = right[first], left[last]
                if pair in old:
                    kern[first, last] = old[pair]

    def k(lhs, rhs, value):
        for a in lhs:
            for b in rhs:
                for l in variants[a]:
                    for r in variants[b]:
                        if l not in d.old or r not in d.old:
                            kern[l, r] = value

    # The ball over a Hausa consonant replaces a rectangular head.
    # Allow the vowel to come up under it. Open vowels have one round
    # side and one cut side, like the open end of the reversed C.
    k('ƁƊ', 'ɔɛ', -8)
    k('ƳƔ', 'aɔɛeoə', -39)
    k('ƳƔ', 'A', -56)
    k('ƳƔ', '.,', -57)
    k('ƳƔ', 'muin', -14)
    k('Ƒ', 'ɔɛ', -20)
    k('Ɔ', 'ATV', -19)
    k('Ɔ', 'YƳ', -28)
    k('A', 'ƳƔƲ', -31)
    k('A', 'ƁƊ', -16)
    k('L', 'ƔƳ', -39)
    k('TVY', 'ƆƐƲ', -12)
    k('TVY', 'ɔɛʋ', -26)
    k('vwyƴɣ', 'ɔɛ', -13)
    k('ƴ', 'aeoɛɔ', -36)
    k('ɣ', 'aeo', -14)
    k('ɗ', 'aeoɛɔ', -43 if d.italic else -36)
    k('ɗ', 'nrmus', -25)
    k('ɖ', 'aeonru', -25)
    k('ɛɔ', 'ƴɣ', -14)
    k('ƴɣ', '.,', -31)
    k('ƴɣ', 'vwxyƴɣ', 10)
    k('ɖ', 'ʋvwy', -10)
    k('r', 'ɔɛ', -13)
    k('kƙ', 'ɔɛ', -10)
    k('ƒ', '0123456789', -19)
    k('₡₲₵', '17', -16)
    k('₱₸', '04', -25)
    k('₸', '13', -17)
    k('₡₵', '4', -18)
    k('₲', '1', -12)
    k('₾', '7', -17)
    k('fſ', 'ǐỉ', 28)
    k('fſ', 'ǖǘǚǜ', 8)
    k('TVWY', 'ǐỉ', 18)
    k('ơư', 'vwxyƴɣ', 10)
    k('T', 'ấầẩẫắằẳẵếềểễốồổỗ', -26)
    k('VWY', 'ấầẩẫắằẳẵếềểễốồổỗ', -23)
    k('T', 'ờừ', -23)
    k('TVWY', 'ǔǖǘǚǜ', -16)
    k('⁷', '⁺⁻', -16)
    k('⁺⁻', '⁷', -14)
    k('Ғ', 'А', -55)
    k('Ғ', 'ОӨӘ', -16)
    k('Ғ', 'аоеәө', -44)
    k('Ғ', 'лд', -46)
    k('Ғ', '.,', -60)
    k('ғ', 'аоеәө', -19)
    k('ғ', '.,', -32)
    k('ТГҮҰ', 'әө', -46)
    k('ҮҰ', 'Ә', -33)
    k('ҮҰ', 'аое', -54)
    k('А', 'үұ', -19)
    k('Ә', 'ҮҰ', -30)
    k('КҚЖҖ', 'ӨӘ', -21)
    k('кқжҗ', 'әө', -13)
    k('қҗ', 'уүұ', 10)
    k('ҢҖҚҲҶ', 'уўӯ', 12)
    k('ңҳҷ', 'уўӯ', 11)
    k('ьъњљ', 'үұ', -18)
    k('оөә', 'үұ', -14)
    k('үұ', 'аоеәө', -17)
    k('үұ', '.,', -36)
    k('үұ', 'л', -23)
    if d.italic:
        k('ҮҰ', 'г', -40)
        k('ҮҰ', 'д', -52)

    # Locations of the two ends of the diagonal, from the precomposed
    # fractions. Leave space for a wider numerator such as 2 or 4.
    upper = d.v([93, 64, 132, 94, 132, 94, 99, 30, 99, 85],
                [99, 70, 139, 100, 143, 100, 107, 38, 105, 92])
    lower = d.v([244, 235, 251, 246, 149, 249, 224, 268, 247, 246],
                [275, 260, 284, 281, 171, 284, 248, 304, 287, 282])
    for i, (x, y) in enumerate(zip(upper, lower)):
        top, slash, bottom = f'{i}.numr', '⁄.frac', f'{i}.dnom'
        kern[top, slash] = x - 18 - d.raw[top]
        kern[slash, bottom] = y + 18 - d.raw[slash]

    # A slanted accent can intrude on a neighbouring cap even when the
    # unaccented pair clears. Compare the unpadded shapes in narrow strips.
    lead = d.leading
    trail = {c: n for n, seq in d.pads[1].items() for c in seq}
    l, r = profiles(chars, d.glyphs, d.widths, d.name)
    l -= np.array([[lead.get(c, 0)] for c in chars], dtype='int16')
    r += np.array([[trail.get(c, 0)] for c in chars], dtype='int16')
    index = {c: i for i, c in enumerate(chars)}
    i = [index[c] for c in added]
    for first, last, guard in [(added, chars, nearby(r[i], l)), (chars, added, nearby(r, l[i]))]:
        for x, a in enumerate(first):
            for y, b in enumerate(last):
                if b in tab or a in tab:
                    pad = lead.get(b, 0) + trail.get(a, 0)
                else:
                    pad = 0
                gap = 35 if a in 'ỵịỊ' and b in 'jјĵƑƒ' else 19
                limit = int(guard[x, y]) + gap - pad
                if a not in tab and b not in tab:
                    limit = max(limit, lead.get(b, 0) + trail.get(a, 0) + 8 - d.widths[a])
                if limit > kern.get((a, b), 0):
                    kern[a, b] = limit

    def clear(lhs, rhs, low, high, gap):
        rows = slice((low + 280)//4, (high + 280)//4)
        guard = nearby(r[[index[c] for c in lhs]][:, rows], l[[index[c] for c in rhs]][:, rows])
        for x, a in enumerate(lhs):
            for y, b in enumerate(rhs):
                limit = int(guard[x, y]) + gap
                if limit > kern.get((a, b), 0) and not (a in d.old and b in d.old and b not in DIGITS + FLAT):
                    kern[a, b] = limit

    letters = [c for c in d.text if c[0].isalpha()]
    for who, side, low, high, gap in CLEAR:
        pair = (list(who), letters) if side == 'right' else (letters, list(who))
        clear(*pair, low, high, d.v(*gap))
    capitals = [c for c in letters if c[0].isupper()]
    clear(capitals, list('ǐỉ'), 540, 1020, d.v(60, 54))
    clear(capitals, list(FLAT), 540, 1020, d.v(48, 44))
    # A crossbar or stroke must not run on into the amount.
    clear(list(SIGNS), list(DIGITS), -260, 800, d.v(64, 58))
    d.kern = kern
