"""Finish both weights together, using the original drawings before inclination."""
from collections import defaultdict
from copy import deepcopy
from unicodedata import category

import numpy as np
import pathops
from incline import draw
from outline import parts, shift
from penhand import Hand, LEAN
from italicspace import profiles, nearby
from kerning import extend


def trim(p, *boxes):
    for box in boxes:
        p = pathops.op(p, box, pathops.PathOp.DIFFERENCE, clockwise=True)
    return p


def append(glyph, other, dx, dy):
    """Translate the finished points, so a reused contour is exactly the same."""
    coords = other.coordinates.copy()
    coords.translate((round(dx), round(dy)))
    start = len(glyph.coordinates)
    glyph.coordinates.extend(coords)
    glyph.flags.extend(other.flags)
    glyph.endPtsOfContours.extend(i + start for i in other.endPtsOfContours)
    glyph.numberOfContours += other.numberOfContours


class Face:
    def __init__(self, model, glyphs, metrics, name, approved):
        self.model = model
        self.glyphs, self.metrics, self.name = glyphs, metrics, name
        self.italic = isinstance(model, Hand)
        self.lean = LEAN if self.italic else 0
        self.v, self.bold = model.v, model.bold
        self.s, self.cap = model.stem, model.cap
        self.paths = model.paths.copy()
        self.widths = model.widths
        self.old = set(self.widths)
        self.before = sorted(c for c in self.old if len(c) == 1 or c.endswith('.beforej'))
        if self.italic:
            self.raw, self.offset = model.raw.copy(), defaultdict(int, model.offset)
            self.kern, self.pads = model.kern, model.pads
        else:
            self.raw, self.offset = model.widths.copy(), defaultdict(int)
            self.kern = extend(set(self.before), approved, model.bold)
            self.pads = [defaultdict(list), defaultdict(list)]
        self.leading = {c: n for n, chars in self.pads[0].items() for c in chars}
        self.drafts = {}
        self.recipes = {}
        self.straight = set()
        self.parents = {}
        self.mark_names = set()
        self.horns = {}

    def add(self, c, width, *shapes, like=None, dx=None, upright=False):
        assert c not in self.raw, c
        self.raw[c] = round(width)
        self.paths[c] = self.drafts[c] = parts(*shapes)
        if like:
            self.parents[c] = (like, like)
        self.offset[c] = self.offset[like] if dx is None else dx
        if upright:
            self.straight.add(c)

    def mark(self, c, path):
        # The origin of a combining glyph is its join, not the balance
        # line at y=256 used for spacing letters.
        self.mark_names.add(c)
        self.add(c, 0, shift(path, self.lean * 256))

    def compose(self, c, base, accent=None, center=0, y=0):
        assert c not in self.raw, c
        self.parents[c] = (base, base)
        self.raw[c], self.offset[c] = self.raw[base], self.offset[base]
        self.recipes[c] = base, accent, center, y
        if accent is None:
            self.paths[c] = self.paths[base]

    def glyph(self, c):
        return self.glyphs[self.name(c)]

    def store(self, c, gl):
        n = self.name(c)
        assert n not in self.glyphs, n
        gl.recalcBounds(None)
        self.glyphs[n] = gl
        self.widths[c] = self.raw[c]

    def assemble(self):
        for c, (base, accent, x, y) in self.recipes.items():
            gl = deepcopy(self.glyph(base))
            gl.coordinates.translate((-self.leading.get(base, 0), 0))
            if accent is not None:
                dx = self.offset[c] + x + self.lean * (y - 256)
                append(gl, self.glyph(accent), dx, y)
            self.store(c, gl)

    def margins(self, roman):
        """Allow for upright punctuation outside an italic run. These margins
        are given back between letters of the same face in the pair feature.
        """
        added = sorted(self.raw.keys() - self.old - self.mark_names)
        lead = trail = np.zeros(len(added), dtype=int)
        if self.italic:
            first, last = '([“‘{«‹\'"', ')]”’}»›!?,.:;\'"'
            left, right = profiles(added, self.glyphs, self.widths, self.name)
            before = np.vstack([profiles(first, g, d.widths, self.name)[1]
                                for d, g, _ in roman])
            after = np.vstack([profiles(last, g, d.widths, self.name)[0]
                               for d, g, _ in roman])
            lead = nearby(before, left).max(axis=0)
            trail = nearby(right, after).max(axis=1)
        for i, c in enumerate(added):
            gl = self.glyph(c)
            a = max(0, -86 - gl.xMin)
            b = max(0, gl.xMax - self.raw[c] - 86)
            if self.italic and (c[0].isalpha() or category(c[0]) == 'Sc'):
                gap = 14 if c[0] in 'jјƴƒ' else 7
                a, b = max(a, int(lead[i]) + gap), max(b, int(trail[i]) + gap)
            if c.endswith('.plain'):
                base = c[0]
                a = self.leading.get(base, 0)
                b = self.widths[base] - self.raw[base] - a
            for side, value in enumerate([a, b]):
                if value:
                    pad = (value + 3) // 4 * 4
                    self.pads[side][pad].append(c)
                    self.widths[c] += pad
                    if side == 0:
                        self.leading[c] = pad
                        gl.coordinates.translate((pad, 0))
                        gl.recalcBounds(None)
        for c in self.raw.keys() - self.old:
            self.metrics[self.name(c)] = self.widths[c], self.glyph(c).xMin

    def design(self):
        from consonants import latin
        from steppe import cyrillic
        from notation import signs
        from tones import accents

        latin(self)
        cyrillic(self)
        signs(self)
        accents(self)


def supplement(faces, roman, name, approved):
    from fitting import fit
    light, heavy = pair = [Face(*face, name, approved) for face in faces]
    for d in pair:
        d.design()
    assert list(light.drafts) == list(heavy.drafts)
    assert list(light.recipes) == list(heavy.recipes)
    for c in light.drafts:
        lean = 0 if c in light.straight else light.lean
        try:
            outlines = draw(light.drafts[c], heavy.drafts[c], lean)
        except Exception as exc:
            raise ValueError('Drawing error in ' + name(c)) from exc
        for d, gl in zip(pair, outlines):
            gl.coordinates.translate((d.offset[c], 0))
            d.store(c, gl)
    for d in pair:
        d.assemble()
        d.margins(roman)
        fit(d)
        yield d
