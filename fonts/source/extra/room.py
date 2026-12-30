"""Room between letters, where a mark, a horn or a hook comes nearer to a neighbour than the kerning allows for."""
from math import ceil, inf
from unicodedata import category, name, normalize

import pathops

from european import sides

CLEAR = 26          # the least distance between two letters
REACH = 4           # in bands of height: how far above and below its own height a part keeps its distance
STEP = 8            # the room given to new letters is a multiple of this, so that few classes serve them all
MARKS = '.,:;!?\'"“”’()[]-/'
# The accented letters that words of the new languages use besides the new ones.
COMPANIONS = 'àáâãèéêìíòóôõùúýăĩũđÀÁÂÃÈÉÊÌÍÒÓÔÕÙÚÝĂĨŨĐāēīōūŋńĀĒĪŌŪŊŃ'


class Edges:
    """The sides of glyphs. `gap` tells how near two of them come."""
    def __init__(self, font, names):
        glyphs = font.getGlyphSet()
        self.width, self.left, self.right = {}, {}, {}
        for glyph in names:
            path = pathops.Path()
            glyphs[glyph].draw(path.getPen(glyphSet=glyphs))
            left, self.right[glyph] = sides(path)
            near = self.left[glyph] = {}
            for band, x in left.items():
                for y in range(band - REACH, band + REACH + 1):
                    near[y] = min(near.get(y, inf), x)
            self.width[glyph] = glyphs[glyph].width

    def gap(self, a, b):
        width, left = self.width[a], self.left[b]
        return min((width - x + left[y] for y, x in self.right[a].items() if y in left), default=inf)


def released(edges, kerning, new):
    """The pairs with one of the letters `new` that need more room than their groups give."""
    wide = {}
    for a in edges.width:
        for b in edges.width:
            if a in new or b in new:
                need = CLEAR - edges.gap(a, b)
                if need > kerning.get((a, b), 0):
                    wide[a, b] = ceil(need)
    return wide


def script(c):
    return name(c, '').split()[0] if category(c)[0] == 'L' else ''


def meet(a, b):
    """Whether two characters stand side by side in words."""
    if not script(a) or not script(b):
        return True
    return script(a) == script(b) and not (a.islower() and b.isupper()) and a != 'Q'


def added(edges, kerning, letters, cmap):
    """Feature code that moves the new letters apart from their neighbours, as far as their bases stand."""
    def distance(a, b):
        return edges.gap(a, b) + kerning.get((a, b), 0)

    def base(c):
        plain = normalize('NFD', c)[0]
        return cmap[ord(plain)] if plain != c else None

    others = [c for c in map(chr, cmap) if c.isascii() and c.isalpha() or c in MARKS or c in COMPANIONS or c in letters or script(c) == 'CYRILLIC']
    fresh = {cmap[ord(c)] for c in letters}
    need = {}
    for a in others:
        for b in others:
            if (a in letters or b in letters) and meet(a, b):
                x, y = cmap[ord(a)], cmap[ord(b)]
                plain = base(a) or x, base(b) or y
                goal = CLEAR if fresh.intersection(plain) else min(CLEAR, distance(*plain))
                # A downward return needs daylight beside a stem or tittle.
                if a in "ƴɗƙƘƳ" and b.isalpha():
                    goal = 74
                lack = goal - distance(x, y)
                if lack > STEP / 2:
                    need[x, y] = STEP * ceil(lack / STEP)

    def alike(names, row):
        """The names whose rows are the same."""
        found = {}
        for each in names:
            found.setdefault(row(each), []).append(each)
        return [group for key, group in found.items() if any(key)]

    firsts, seconds = (list(dict.fromkeys(pair[i] for pair in need)) for i in (0, 1))
    rows = alike(firsts, lambda a: tuple(need.get((a, b), 0) for b in seconds))
    columns = alike(seconds, lambda b: tuple(need.get((a, b), 0) for a in firsts))
    code = [f"    pos [{' '.join(row)}] [{' '.join(column)}] {need[row[0], column[0]]};" for row in rows for column in columns if (row[0], column[0]) in need]
    return '\n'.join(['feature kern {', '  lookup room {', '    lookupflag IgnoreMarks;', *code, '  } room;', '} kern;'])
