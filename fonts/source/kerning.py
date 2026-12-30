"""Kerning of the added characters, and the classes in which all kerning is stored.

A new letter is kerned like the letters whose sides it shares. Where one then comes too close to
its neighbour, it gets room of its own."""
from collections import defaultdict
from math import ceil, inf
from unicodedata import normalize

from accents import LETTERS as ACCENTED
from compose import released
from drawing import art, name
from european import sides
from scripts import script

# The released letters whose left and right side each new one shares.
SIDES = {
    'ĸ': 'nk', 'ŉ': '’n', 'ſ': 'hf', 'Ɓ': 'IB', 'Ɔ': 'SO', 'Ɖ': 'ĐĐ', 'Ɗ': 'ID', 'Ɛ': 'SS', 'Ƒ': 'FF', 'ƒ': 'ff',
    'Ɣ': 'XX', 'Ƙ': 'KK', 'ƙ': 'kk', 'Ʋ': 'UO', 'Ƴ': 'YY', 'ƴ': 'yy', 'ɓ': 'bb', 'ɔ': 'so', 'ɖ': 'dd', 'ɗ': 'dd',
    'ɛ': 'ss', 'ɣ': 'yy', 'ʋ': 'uo', 'ơ': 'oo', 'ư': 'uu', 'Ơ': 'OO', 'Ư': 'UU',
    'Ғ': 'ГГ', 'ғ': 'гг', 'Җ': 'ЖЖ', 'җ': 'жж', 'Қ': 'КК', 'қ': 'кк', 'Ң': 'НН', 'ң': 'нн', 'Ү': 'УУ', 'ү': 'уу',
    'Ұ': 'УУ', 'ұ': 'уу', 'Ҳ': 'ХХ', 'ҳ': 'хх', 'Ҷ': 'ЧЧ', 'ҷ': 'чч', 'Һ': 'НП', 'һ': 'ћћ', 'Ә': 'ОО', 'ә': 'оо',
    'Ӣ': 'ИИ', 'ӣ': 'йй', 'Ө': 'ОО', 'ө': 'оо', 'Ӯ': 'УУ', 'ӯ': 'ўў',
    '\u00ad': '--', '‐': '--', '‑': '--', '―': '——'}
# The accent that reaches as far as each.
REACH = {'\u0302': '\u0302', '\u0306': '\u0302', '\u0303': '\u0303', '\u0309': '\u0302', '\u0308': '\u0308',
         '\u030c': '\u0302', '\u0301': '\u0301', '\u0300': '\u0300'}
# Signs that meet the overhang or the tail of a letter.
SIGNS = '⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾ⁿ₀₁₂₃₄₅₆₇₈₉′″†‡℠℗§¶'
CLEAR = 26
STEP = 10       # room comes in steps, so that letters share it


def shared():
    """Each new letter with the released ones that its left and right side are like."""
    found = dict(SIDES)
    for c in ACCENTED:
        if c in found:
            continue
        base, *marks = normalize('NFD', c)
        above = [REACH[m] for m in marks if m in REACH]
        near = normalize('NFC', base + above[0]) if above else base
        near = near if near in art and near not in ACCENTED else base
        found[c] = near + (base if '\u031b' in marks else near)
    return found


def outline(c):
    """The width of c, and how far it reaches at each height. The left side is taken as it is
    within four steps of a height."""
    width, g = art[c]
    left, right = sides(g)
    wide = {y: min(left.get(y + d, inf) for d in range(-4, 5)) for y in range(min(left) - 4, max(left) + 5)}
    return width, wide, right, min(left.values()), max(right.values())


# The outside edges of accent pairs, horns and hooks need a little more
# room at text sizes. In particular, Ғ cannot share all the pairs of Г.
HATS = 'ẤẦẨẪẮẰẲẴẾỀỂỄỐỒỔỖ'
PROJECTIONS = 'ơớờởỡợưứừửữựƠỚỜỞỠỢƯỨỪỬỮỰƘƳƴɗ'
SIDE = {**dict.fromkeys(PROJECTIONS, 76), 'Ғ': 88, 'ғ': 70}


def room(k, letters, new, clear):
    """Widen the pairs of `new` that come closer than `clear`."""
    edges = {c: outline(c) for c in letters}
    for a, (w, _, right, _, far) in edges.items():
        for b, (_, left, _, near, _) in edges.items():
            if a not in new and b not in new:
                continue
            now = k.get((a, b), 0)
            space = SIDE.get(a, clear) if b.isalpha() else clear
            if a in HATS and b in HATS or a in HATS.lower() and b in HATS.lower() + 'ij':
                space = 72
            if w - far + near + now >= space:
                continue
            gap = min((left[y] - x for y, x in right.items() if y in left), default=inf)
            need = space - w - gap
            if need > now + 3:
                k[a, b] = STEP * ceil(need / STEP)


def kern(pairs):
    """The released pairs, which `pairs` finds among the released characters, and the new ones."""
    added = {c: art.pop(c) for c in list(art) if c not in released}
    k = pairs()
    art.update(added)
    like = shared()
    old = [c for c in released if len(c) == 1]
    for new, (head, tail) in like.items():
        for c in old:
            for pair, model in ((c, new), (c, head)), ((new, c), (tail, c)):
                if model in k:
                    k[pair] = k[model]
        for other, (_, end) in like.items():
            if (end, head) in k:
                k[other, new] = k[end, head]
    for each, clear in ('Latin', CLEAR), ('Cyrillic', 34):
        near = [c for c in art if len(c) == 1 and not c.isspace() and script(c) in (each, None)
                and (c in like or c in SIGNS or c in released)]
        room(k, near, {c for c in near if c in like and script(c) == each or c in SIGNS}, clear)
    return {pair: v for pair, v in k.items() if v}


def grouped(light, strong):
    """Kerning as (first glyphs, second glyphs, light value, strong value). Glyphs with the same
    pairs in both masters are together, so every weight has the same groups."""
    rows = defaultdict(dict)
    for a, b in sorted({*light, *strong}):
        rows[a][b] = light.get((a, b), 0), strong.get((a, b), 0)
    firsts = defaultdict(list)
    for a, row in rows.items():
        firsts[tuple(sorted(row.items()))].append(a)
    columns = defaultdict(dict)
    for i, row in enumerate(firsts):
        for b, values in row:
            columns[b][i] = values
    seconds = defaultdict(list)
    for b, column in columns.items():
        seconds[tuple(sorted(column.items()))].append(b)
    firsts = list(firsts.values())
    return [(firsts[i], group, *values) for column, group in seconds.items() for i, values in column]


def rules(groups):
    return '\n'.join(f'pos [{" ".join(map(name, a))}] [{" ".join(map(name, b))}] {v};' for a, b, v in groups)
