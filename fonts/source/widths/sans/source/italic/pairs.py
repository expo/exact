"""Kerning of the italics: the pairs of the uprights, and what the italic forms change in them.

The slope moves two neighbours alike, so a pair keeps its value as long as its letters keep their
sides. Here come those that do not."""
from kinship import head, tail
from .room import after, before

# Letters whose side is now that of another: the first of a pair by its end, the second by its beginning.
ENDS = {**dict.fromkeys('гғ', 's'), **dict.fromkeys('д', 'o'), **dict.fromkeys('пт', 'n')}
BEGINNINGS = {**dict.fromkeys('д', 'o'), **dict.fromkeys('гғ', 's'), **dict.fromkeys('ийӣцшщ', 'u'),
              **dict.fromkeys('пт', 'n')}
# These end in the short turned foot.
FOOT = 'adiluαιµμийӣцшщ'


def change(values, chars, bold):
    def takes(letters, like, second):
        for c in letters:
            for x in chars:
                values[(x,c) if second else (c,x)] = values.get((x,like) if second else (like,x), 0)

    feet = [c for c in chars if tail(c) in tuple(FOOT) or c in FOOT]
    round_a = [c for c in chars if head(c) == 'a' and c not in 'əәæ']
    takes(round_a, 'd', True)
    for c, like in BEGINNINGS.items():
        takes(c, like, True)
    for c, like in ENDS.items():
        takes(c, like, False)

    def k(first, second, reg, dark=None):
        value = dark if bold and dark is not None else reg
        for a in first:
            for b in chars:
                if head(b) in tuple(second) or b in second:
                    values[a,b] = value

    # The foot goes under a neighbour's arm, but not into another foot or a corner on the line.
    takes(feet, 'n', False)
    k(feet, 'vwyч', -6)
    k(feet, 'tτπъ', -2)
    k(feet, 'mnrpβ', 3)
    k(feet, 'bhkl', 6, 5)
    k(feet, 's', 3, 2)
    k(feet, 'j', -2)
    k(feet, 'zxлλя', 4)
    k(feet, '.,…:;', 9, 12)
    k(feet, '!', 6, 8)
    k(feet, '1', 12)
    k(feet, 'I', 8)
    k(feet, 'AXZЛД', 6)
    k(feet, 'J', 6)
    # l and iota stand a little freer than the others.
    for c in chars:
        if tail(c) == 'l':
            k(c, 'cdegoqøœaδσςφθбдеэ', -4, -5)

    # The hook of f wants some room before brackets, marks and spaces of its own.
    for c in chars:
        if tail(c) == 'f':
            for letters, more in (')]}', 36), ('?! \u00a0', 14), ('’”\'"', 5):
                for b in letters:
                    values[c,b] = values.get((c,b), 0)+more

    # What room.py gave is for upright neighbours. j stands further in than other letters.
    starts = [(b, before(b, bold)+(24 if bold else 12)*(head(b) == 'j')) for b in chars]
    for a in chars:
        end = after(a, bold)
        for b, start in starts:
            # A tail reaches into the word space, so the room before it stays there.
            if a in ' \u00a0':
                start = 0
            if end+start:
                values[a,b] = values.get((a,b), 0)-end-start
