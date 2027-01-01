"""Room beside letters that lean far beyond their width.

An italic word often stands inside upright brackets or quotation marks, and no kerning reaches from
one font into the other. The skinny letters lean as far as the wide ones but have less space beside
them, so `d)`, `T)` or `(y` would touch. Such letters get a wider advance, which pairs.py takes back
wherever the neighbour is of the same font."""
from unicodedata import normalize
from draw import shift
from kinship import tail

# By the end of the letter: Regular, Bold.
ENDS = {'f': (60,60), 'd': (24,30), 'l': (16,22), 'i': (10,12), 'j': (18,22), 'r': (8,8),
        **dict.fromkeys('TVWYFKXУГ7', (42,44)), **dict.fromkeys('IZ', (28,32)), **dict.fromkeys('CEΣ', (18,20))}
MARKED = {**dict.fromkeys('íìîïīĩĭίϊї', (60,72)), 'ΐ': (66,78), **dict.fromkeys('ćčĉ', (44,60)),
          **dict.fromkeys('śšŝźž', (38,50)), **dict.fromkeys('ŕřďľ', (64,72)), 'ť': (24,28), 'ĺ': (42,46),
          'Ĵ': (64,68), **dict.fromkeys('éě', (8,30)), **dict.fromkeys('ýήόύώóőń', (10,28)),
          'έ': (32,48), 'đ': (24,30), 'ζ': (40,40), 'ξ': (36,40), 'Ґ': (56,60), 'Ѓ': (48,52),
          # The letters of source/more: hats with a second accent, horns and hooks.
          'ế': (66,86), 'ể': (56,72), 'ố': (56,76), 'ổ': (46,62), 'ấ': (44,50), 'ẩ': (34,38), 'ǐ': (86,90),
          'ỉ': (40,44), 'Ẫ': (36,42), 'Ễ': (76,86), 'Ế': (88,104), 'Ể': (56,68),
          'Ấ': (44,52), 'Ẩ': (28,32), 'Ố': (18,30), 'Ǐ': (80,80), **dict.fromkeys('ẮẲẴ', (38,46)),
          **dict.fromkeys('ơớờởỡợưứừửữự', (14,18)), **dict.fromkeys('ƠỚỜỞỠỢ', (10,28)),
          **dict.fromkeys('ƯỨỪỬỮỰ', (24,28)), 'ſ': (120,120), 'ƒ': (100,100), 'ɗ': (94,100), 'Ƙ': (74,80),
          'Ƴ': (78,82), 'ƴ': (18,20), '₫': (24,30), '₸': (24,24), '´': (0,40), '⁽': (30,30), '⁷': (24,24),
          '⁄': (36,34)}


# Before letters with a tail that reaches back below the line. More would tear the word space open.
STARTS = {'f': (30,30), **dict.fromkeys('jј', (30,30)), **dict.fromkeys('yу', (28,32)), 'χ': (28,36),
          **dict.fromkeys('pрρþβµμ', (12,22)), 'g': (6,14),
          'ƒ': (148,150), 'ſ': (32,30), 'ƴ': (24,28), 'Ƒ': (20,24), '⁄': (12,10)}


def after(c, bold):
    return MARKED.get(c, ENDS.get(tail(c), (0,0)))[bold]


def before(c, bold):
    return STARTS.get(normalize('NFD', c)[0], (0,0))[bold]


def give(f, bold):
    for c, (w, body) in f.items():
        if len(c) == 1 and body:
            left = before(c, bold)
            f[c] = left+w+after(c, bold), shift(body, left)
    return f
