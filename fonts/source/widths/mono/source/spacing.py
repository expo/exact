"""Pair positioning inside fixed cells. Only new sides move in the main family."""
from collections import defaultdict
from unicodedata import normalize


# A pair describes the right side of the first glyph and the left of the
# second. Components with two different sides can take separate classes.
EQUIVALENTS = {
    'A': 'ΑАΛΔ', 'B': 'ΒВ', 'C': 'С', 'E': 'ΕЕ', 'H': 'ΗН', 'I': 'ΙІ',
    'J': 'Ј', 'K': 'ΚК', 'L': 'ŁĿ', 'M': 'ΜМ', 'N': 'Ν', 'O': 'ΟОΘØ',
    'P': 'ΡР', 'S': 'Ѕ', 'T': 'ΤТŦ', 'X': 'ΧХ', 'Y': 'Υ', 'Z': 'Ζ',
    'a': 'а', 'c': 'с', 'e': 'е', 'i': 'іı', 'j': 'ј', 'k': 'κĸк',
    'o': 'οо', 'p': 'р', 's': 'ѕ', 'x': 'х', 'y': 'у', 'Γ': 'ГҐ',
    'Π': 'П', 'Φ': 'Ф', 'n': 'ŋ', 'h': 'ħ', 't': 'ŧ', 'u': 'μµ',
}
CLASSES = {c: base for base, letters in EQUIVALENTS.items() for c in letters}
# Exceptional sides. Preserve e.g. d's left side in ď, but space its
# shortened right side independently from d.
BEFORE = {'Ł': 'Ł', 'Ľ': 'Ľ', 'Æ': 'A', 'Œ': 'O', 'œ': 'o', 'ð': 'o',
          'þ': 'p', 'ď': 'd', 'ľ': 'l', 'Э': 'Э', 'є': 'c', 'Є': 'C'}
AFTER = {'Ð': 'D', 'Đ': 'D', 'Æ': 'E', 'Œ': 'E', 'œ': 'e', 'ð': 'o',
         'þ': 'p', 'ď': 'ď', 'ť': 'ť', 'ľ': 'ľ', 'Ľ': 'Ľ', 'Э': 'O', 'э': 'o'}


# Side-bearing models for the additions. A turned C inherits O on its
# closed side, for instance. Horns have their own right side.
BEFORE.update({'Ɖ': 'Đ', 'Ƒ': 'F', 'Ƴ': 'Y', 'ƴ': 'y', 'ɓ': 'b', 'ƙ': 'k',
               'ɖ': 'd', 'ɗ': 'd', 'Қ': 'K', 'қ': 'k', 'Ң': 'H', 'ң': 'н',
               'Ҳ': 'X', 'ҳ': 'x', 'Җ': 'Ж', 'җ': 'ж', 'Ҷ': 'Ч', 'ҷ': 'ч'})
AFTER.update({'Ɓ': 'B', 'Ɔ': 'O', 'ɔ': 'o', 'Ɖ': 'D', 'Ɗ': 'D', 'ɓ': 'b',
              'ƙ': 'k', 'Ʋ': 'O', 'ʋ': 'o', 'Ə': 'O', 'ə': 'o', 'Ә': 'O',
              'ә': 'o', 'ƒ': 'f'})
CLASSES.update({'Ө': 'O', 'ө': 'o', 'Ү': 'Y', 'һ': 'h', 'Һ': 'H',
                'ә': 'ə', 'Ә': 'Ə'})


# The tonos of these capitals stands at the left edge of the cell. They keep
# the pairs of their right side, and set no limit for the plain letters.
TONOS = 'ΆΈΉΊΌΎΏ'


def side_key(ch, exceptions):
    parts = normalize('NFD', ch)
    base = parts[0]
    if exceptions is AFTER and '\u031b' in parts:
        return normalize('NFC', base+'\u031b')
    return exceptions.get(ch, CLASSES.get(base, base))


def classes(cmap, exceptions):
    result = defaultdict(list)
    for cp, name in sorted(cmap.items()):
        key = side_key(chr(cp), exceptions)
        # A hook or a second accent can narrow a class's minimum bearing.
        if chr(cp) in TONOS:
            key += '΄'
        result[key].append(name)
    return result


def positions(before, after, pairs, outlines, bold):
    # Share the move between the letters, limited by the tightest sidebearing
    # in each class. Two lookups let a middle glyph take both shifts in AVA.
    used = defaultdict(int)

    def room(names, direction):
        def bearing(n):
            g = outlines[n][bold]
            return 500-g.xMax if direction > 0 else g.xMin
        return max(0, min(bearing(n)-used[n, direction] for n in names)-3)

    # A tightening on one side and an opening on the other add up in a
    # three-letter run. Reserve enough room for both inside the same cell.
    shifts = {}
    for side in (1, -1):
        for (a, b), values in pairs.items():
            delta = values[bold]
            if side*delta <= 0:
                continue
            available = room(after[a], side), room(before[b], -side)
            amount = min(abs(delta), sum(available))
            start = min(available[0], max(amount//2, amount-available[1]))
            shifts[a, b] = start*side, (amount-start)*side
        if side == 1:
            for (a, b), (start, end) in shifts.items():
                for n in after[a]:
                    used[n, 1] = max(used[n, 1], start)
                for n in before[b]:
                    used[n, -1] = max(used[n, -1], end)

    return shifts


# Pairs of open, hooked and descending sides. No pair may match two of the
# first characters, even after class expansion.
# Each has the desired reduction of the white interval, in units, Regular then Bold.
# Negative values separate crowded shapes. The last entry for a pair wins.
PAIRS = [
    ('ƔƳ', 'A', 29, 20), ('ƔƳ', 'aceoqsɛɔə', 26, 19),
    ('ƔƳ', 'mnpru', 15, 11), ('Ƒ', 'A', 22, 16),
    ('Ƒ', 'aceoqsɛɔə', 19, 14), ('ƑƔƳ', '.,', 48, 34),
    ('Ƙ', 'aceoquɛɔə', 14, 10), ('Ƙ', 'CGOƐ', 12, 9),
    ('TVWY', 'ɛɔəʋɣ', 23, 16), ('FP', 'ɛɔə', 16, 11),
    ('TVWYA', 'ƏƐƆ', 12, 8), ('A', 'ƔƲ', 21, 15),
    ('A', 'ʋɣ', 13, 9), ('L', 'ƔƲ', 20, 15),
    ('ƴɣ', 'aceoɔɛə', 11, 8), ('ƴɣ', '.,', 29, 22),
    ('roce', 'ɣʋ', 11, 8), ('rvyw', 'əɛɔ', 12, 9),
    ('ƠơƯư', 'bhkl', -9, -12),
    ('ƠơƯư', 'TVWY', -8, -10), ('ƠơƯư', '.,', 17, 13),
    ('Ғ', 'АДЛдл', 26, 18), ('Ғ', 'авежзосэюяә', 24, 16),
    ('ғ', 'аделосэяә', 17, 12), ('Ғғ', '.,', 32, 23),
    ('Ұ', 'АДЛаедлосә', 17, 12), ('А', 'Ұүұ', 17, 11),
    ('үұ', 'аелосәя', 12, 8), ('оеә', 'үұ', 10, 7),
    ('ҚҲҖ', 'ОЭаосеә', 11, 8), ('қҳҗ', 'еосэә', 9, 7),
    ('ҚҢҶҲҖ', 'ДЛЖ', -8, -11), ('қңҷҳҗ', 'джл', -7, -10),
]


def feature(cmap, outlines, bold):
    before = classes(cmap, BEFORE)
    after = classes(cmap, AFTER)

    def sides(chars, exceptions, groups):
        for char in chars:
            key = side_key(char, exceptions)
            for side in (key, key+'΄'):
                if side in groups and (side[-1] != '΄' or exceptions is AFTER):
                    yield side

    pairs = {}
    for left, right, regular, heavy in PAIRS:
        for a in sides(left, AFTER, after):
            for b in sides(right, BEFORE, before):
                pairs[a, b] = regular, heavy

    fea = []
    firsts, seconds = {}, {}
    for col, (classes_, prefix, groups) in enumerate(((after, 'R', firsts), (before, 'L', seconds))):
        for i, key in enumerate(sorted({pair[col] for pair in pairs})):
            names = classes_[key]
            assert names, key
            groups[key] = label = f'@{prefix}{i}'
            fea.append(f'{label} = [{" ".join(names)}];')

    shifts = [positions(before, after, pairs, outlines, weight) for weight in (0, 1)]

    # Group moves by BOTH values. A lookup shared by several pairs in one
    # master must still be the same lookup in the other for interpolation.
    moves = defaultdict(set)
    rightward, leftward = [], []
    for a, b in sorted(pairs):
        start = tuple(s[a, b][0] for s in shifts)
        end = tuple(s[a, b][1] for s in shifts)
        if any(start):
            rightward.append(f'pos {firsts[a]} {seconds[b]} <{start[bold]} 0 0 0>;')
        if any(end):
            moves[end].add(seconds[b])
            leftward.append((firsts[a], seconds[b], end))

    lookups = {}
    for i, (end, groups) in enumerate(sorted(moves.items())):
        lookups[end] = label = f'Move{i}'
        group = ' '.join(sorted(groups))
        fea.append(f'lookup {label} {{ pos [{group}] <{-end[bold]} 0 0 0>; }} {label};')
    fea.extend(['feature kern {', 'lookup First { lookupflag IgnoreMarks;',
                *rightward, '} First;', 'lookup Second { lookupflag IgnoreMarks;'])
    for first, second, end in leftward:
        fea.append(f"pos {first} {second}' lookup {lookups[end]};")
    fea.extend(['} Second;', '} kern;'])
    return '\n'.join(fea)
