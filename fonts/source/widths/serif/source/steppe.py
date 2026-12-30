"""Cyrillic extensions. Descenders and bars grow out of the letters they join."""
import pathops
from outline import line as P, rect, parts, flip, shift
from repertoire import trim
from slant import arms


def edges(p, y):
    """Both sides of the last stroke at one height."""
    row = pathops.op(p, rect(-900, y - .5, 2500, y + .5), pathops.PathOp.INTERSECTION)
    left, _, right, _ = max((c.bounds for c in row.contours), key=lambda b: b[2])
    return left, right


def grown(d, p, end, caps):
    """End the last stroke of a letter in a descender. The stroke keeps its
    direction down to the line, and the foot leaves it there without a step."""
    y = 116 if caps else 104
    (l, r), (l2, r2) = edges(p, y), edges(p, y + 24)
    a, b = (l - l2)/24, (r - r2)/24
    depth = d.v(145, 151) if caps else d.v(132, 137)
    bar = d.v(48, 61) if caps else d.v(43, 55)
    t = d.v(30, 38)
    z, turn = l + a*y, r + b*(y - bar)
    foot = P((l - 16*a + 9, y + 16), (r - 16*b - 9, y + 16), (r, y),
             (r + b*(y - bar)*.6, bar + (y - bar)*.4, turn + 3, bar, turn + 18, bar),
             (end, bar), (end - 7, -depth), (end - t - 7, -depth),
             (end - t - 18, -30, end - 50, 0, max(z + 8, end - 122), 0), (z, 0), (l, y))
    return parts(trim(p, P((l - 1, y), (end + 300, y), (end + 300, -60), (z - 30, -60))), foot)


def cyrillic(d):
    p, w, v, add = d.paths, d.raw, d.v, d.add
    for c, b in zip('ӘәһҮ', 'ƏəhY'):
        d.compose(c, b)

    for c, b in zip('Ғғ', 'Гг'):
        h = 696 if b == 'Г' else 512
        t = v(48, 61) if b == 'Г' else v(43, 55)
        body, width = p[b], w[b]
        if d.italic and b == 'г':
            # Cursive г has no upright to cross, so the letter stands on that
            # of ґ, and its arm turns down like the one of Г.
            m = d.model
            width = v(356, 393)
            z, r, e = m.first + d.s, width - 15, v(26, 34)
            roof = P((z - 3, h - t), (z - 3, h), (r - 15, h), (r, h - 125), (r - e, h - 130),
                     (r - e - 21, h - t - 23, r - e - 43, h - t, r - 143, h - t))
            body = parts(m.start(m.first, 101, h), m.leave(m.first), roof)
        add(c, width + 18, shift(body, 18),
            rect(14, h // 2, round(width * .70) + 6, h // 2 + t), like=b)
    if d.italic:
        d.parents['ғ'] = ('ґ', 'ґ')
    for c, b in zip('ҖҗҚқҢңҲҳҶҷ', 'ЖжКкНнХхЧч'):
        caps = b.isupper()
        end = w[b] - 3
        if b in 'КкЖж' or d.italic and b in 'нчх':
            add(c, end + 21, grown(d, p[b], end, caps), like=b)
        else:
            depth = v(145, 151) if caps else v(132, 137)
            bar = v(48, 61) if caps else v(43, 55)
            t = v(30, 38)
            add(c, end + 21, p[b],
                P((end - 122, 0), (end - 122, bar), (end, bar),
                  (end - 7, -depth), (end - t - 7, -depth),
                  (end - t - 18, -30, end - 50, 0, end - 122, 0)), like=b)
        d.parents[c] = (b, b)

    for c, b, y, t in [('Ө', 'O', 348, v(48, 61)), ('ө', 'o', 256, v(43, 55))]:
        add(c, w[b], p[b], rect(68, y - t/2, w[b] - 68, y + t/2), like=b)
    width = w['v'] + v(19, 24)
    stem = d.s
    x = (width - stem) // 2
    fork = arms(512, d.model.tip, (v(39, 35), v(120, 151),
                width - v(88, 96), width - v(39, 36)),
                (v(30, 27), v(52, 46), v(54, 56), v(30, 28)),
                [(x, v(128, 145)), (x, -140), (x + stem, -140),
                 (x + stem, v(117, 130))], [(x + v(53, 74), v(185, 217))])
    add('ү', width, fork, d.model.foot(x, -220, l=54, r=54), like='v')
    d.parents['ү'] = ('v', 'v')
    for c, b, y, t in [('Ұ', 'Y', 221, v(48, 61)), ('ұ', 'ү', 43, v(43, 55))]:
        a = w[b] * .22
        add(c, w[b], p[b], rect(a, y - t/2, w[b] - a, y + t/2), like=b)
    # The lowercase shoulder rises from the full-height post of H.
    x = v(76, 70)
    r = w['H'] - x - d.s
    z = x + d.cap
    stem = d.model.foot(x, cap=True)
    bar = v(47, 61)
    shoulder = P((z - 8, 402), (z + 33, 482, r - 63, 524, r - 30, 524),
                 (r + 45, 524, r + d.s, 461, r + d.s, 348),
                 (r + d.s, 70), (r, 70), (r, 323),
                 (r, 430, r - 28, 524 - bar - 13, r - 70, 524 - bar - 13),
                 (z + 66, 524 - bar - 13, z + 28, 418, z - 8, 337))
    add('Һ', w['H'], stem, rect(x, 72, z, 624), flip(stem, 1, -1, 0, 696),
        shoulder, d.model.foot(r, cap=True, stem=d.s), like='H')
