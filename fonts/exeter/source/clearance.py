"""Keep horns, hooks, tones and tails clear of the letter beside them.

The outlines are measured in strips. Where such a part comes nearer to its
neighbour than it should, the pair gets the kerning that restores the white."""
from math import sqrt
from unicodedata import normalize

import numpy as np

from drawing import adv, components, drawings, encoding, glyphname

STEP, LOW, ROWS = 10, -260, 130       # strips of 10 units, from the descender to the highest tone
FAR = 9999

HORNED = 'ơớờởỡợưứừửữựƠỚỜỞỠỢƯỨỪỬỮỰ'
LATIN = 'abcdefghijklmnopqrstuvwxyzđABCDEFGHIJKLMNOPQRSTUVWXYZĐ'
AFRICAN = 'ɓɖɗɛƒɣƙŋɔʋƴƁƊƐƑƔƘŊƆƲƳ'
CYRILLIC = 'абвгдежзийклмнопрстуфхцчшщъыьэюяәіңғүұқөһҳҷҗАБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯӘІҢҒҮҰҚӨҺҲҶҖ'


def points(p):
    """Points along an outline, no more than a few units apart."""
    out = []
    for verb, pts in p:
        if verb.name == 'MOVE':
            last = start = pts[0]
            continue
        if verb.name == 'CLOSE':
            pts = (start,)
        q = np.array([last, *pts], float)
        t = np.linspace(0, 1, 2 + int(np.abs(np.diff(q, axis=0)).sum() / 5))[:, None]
        while len(q) > 1:
            q = [a * (1 - t) + b * t for a, b in zip(q, q[1:])]
        out.append(q[0])
        last = pts[-1]
    return np.concatenate(out) if out else np.empty((0, 2))


def shape(name, cache={}):
    if name not in cache:
        if name in components:
            cache[name] = np.concatenate([shape(b) + (x, y) for b, x, y in components[name]])
        else:
            cache[name] = points(drawings[name][1])
    return cache[name]


def edges(c):
    """The leftmost and rightmost ink in every strip."""
    p = shape(glyphname(c))
    rows = np.clip(((p[:, 1] - LOW) / STEP).astype(int), 0, ROWS - 1)
    left, right = np.full(ROWS, FAR, float), np.full(ROWS, -FAR, float)
    np.minimum.at(left, rows, p[:, 0])
    np.maximum.at(right, rows, p[:, 0])
    return left, right


def zones(c):
    """The heights at which c carries something beyond its plain letter, for
    its left side and for its right one."""
    root, *marks = normalize('NFD', c)
    upper = c.isupper()
    if c in 'ғҒ':
        return [(330, 420) if upper else (220, 330)], []
    if c in 'ƑƒɖқңҳҷҗҚҢҲҶҖ':
        tail = [(LOW, -20)]
        return (tail, []) if c in 'Ƒƒ' else ([], tail)
    if c in 'ƁƊƘ':
        return ([], [(570, 1040)]) if c == 'Ƙ' else ([(570, 1040)], [])
    if c in 'ɓɗƙƴƳ':
        return [], [({'ƴ': 390, 'Ƴ': 570}.get(c, 540), 1040)]
    below = [(LOW, -40)] if '\u0323' in marks else []
    tones = [(716 if upper else 530, 1040)] if set(marks) - {'\u0323', '\u031b'} else []
    horn = [(590 if upper else 410, 1040)] if '\u031b' in marks else []
    return below + tones, below + (horn or tones)


def within(profile, spans, empty):
    keep = np.zeros(ROWS, bool)
    for a, b in spans:
        keep[max(0, (a - LOW) // STEP):(b - LOW) // STEP] = True
    return np.where(keep, profile, empty)


def reach(rights, lefts, gap):
    """How far apart the origins of every pair must be for gap units of white."""
    need = np.full((len(rights), len(lefts)), -FAR, float)
    for k in range(-(gap // STEP), gap // STEP + 1):
        a = rights[:, None, max(0, k):ROWS + min(0, k)]
        b = lefts[None, :, max(0, -k):ROWS - max(0, k)]
        np.maximum(need, (a - b).max(axis=2) + sqrt(gap * gap - (k * STEP) ** 2), out=need)
    return need


def guard(kern, released, viet, gap):
    """Pairs in need of more room than kern gives them, with their new values.
    They go up in steps of 6, so that letters of one kind can share a class."""
    out = {}
    for own, others in [(viet + 'ơƠưƯ', LATIN), (AFRICAN, LATIN), (CYRILLIC, '')]:
        chars = [c for c in dict.fromkeys(own + others) if ord(c) in encoding]
        left, right = map(np.stack, zip(*map(edges, chars)))
        spans = [zones(c) for c in chars]
        own_left = np.stack([within(p, z, FAR) for p, (z, _) in zip(left, spans)])
        own_right = np.stack([within(p, z, -FAR) for p, (_, z) in zip(right, spans)])
        need = np.maximum(reach(own_right, left, gap), reach(right, own_left, gap))
        for i, a in enumerate(chars):
            for j, b in enumerate(chars):
                value = need[i, j] - adv(a)
                if a in HORNED and b in 'iịjìíỉĩ':
                    value += 14
                if value > kern.get((a, b), 0) + 3 and not (a in released and b in released):
                    out[a, b] = -int(-value // 6) * 6
    return out
