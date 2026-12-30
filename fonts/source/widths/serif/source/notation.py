"""Small lettering, currencies and notation on the 270-unit mathematical axis."""
from math import cos, sin, pi
from outline import parts, line as P, rect, oval, flip, shift, cut, turn
from penhand import still
from repertoire import trim
from indices import SUP, SUB


def signs(d):
    small(d)
    fractions(d)
    currencies(d)
    arrows(d)
    operators(d)
    ornaments(d)


def small(d):
    v, add = d.v, d.add
    p, w = d.paths, d.raw
    a, t = v(321, 350), v(37, 53)
    x, y = a // 2, 532
    bar = rect(27, y - t/2, a - 27, y + t/2)
    add('⁻', a, bar, like='⁰')
    add('⁺', a, bar, rect(x - t/2, y - x + 27, x + t/2, y + x - 27), like='⁰')
    a = v(181, 198)
    bracket = P((a - 32, 798), (a - 16, 784),
                (v(94, 113), 712, v(90, 109), 617, v(90, 109), 537),
                (v(90, 109), 445, v(98, 119), 351, a - 16, 274),
                (a - 32, 260), (57, 336, v(32, 29), 435, v(32, 29), 531),
                (v(32, 29), 626, 56, 727, a - 32, 798))
    add('⁽', a, bracket, like='⁰')
    add('⁾', a, flip(bracket, -1, 1, a), like='⁰')

    # A small n beside the superior figures: its shoulder stands below their
    # tops, and its stems are as strong as that of ¹.
    k, h, s = v(.62, .63), .56, v(57, 78)
    by = s - k*(d.model.stem)
    n = flip(p['n'], k, h, 8, 346)
    add('ⁿ', w['n']*k + by + 16, n, shift(n, by/2), shift(n, by), like='⁰')

    # Reuse the ring of copyright and the M of trademark.
    ring = list(d.paths['©'].contours)[:2]
    w = d.raw['©']
    x, s = v(222, 240), v(65, 87)
    bearing = x - v(34, 30)
    t = v(36, 44)
    end = w - v(163, 175)
    letter = parts(
        P((bearing, 128), (bearing, 154), (x - 6, 159, x, 166, x, 205),
          (x, 490), (x, 531, x - 5, 538, bearing, 542), (bearing, 568),
          (x + 121, 568), (end - 56, 568, end, 527, end, 439),
          (end, 345, end - 58, 292, x + 111, 292), (x + s, 292), (x + s, 205),
          (x + s, 166, x + s + 7, 159, x + s + 57, 154), (x + s + 57, 128)),
        cut(P((x + s, 568 - t), (x + s, 292 + t), (x + 110, 292 + t),
              (end - s - 31, 292 + t, end - s, 365, end - s, 426),
              (end - s, 499, end - s - 31, 568 - t, x + 108, 568 - t))))
    if d.italic:
        letter = still(letter, 348, .63)
    add('℗', w, *ring, letter)
    sw = v(219, 244)
    low, high = v(421, 427), v(671, 663)
    s = P((24, 470), (45, 473), (58, 439, 77, low, 115, low),
          (145, low, sw - 44, 436, sw - 44, 464),
          (sw - 44, 493, 149, 503, 103, 526),
          (57, 548, 28, 571, 28, 616), (28, 667, 64, 702, 126, 702),
          (159, 702, 182, 695, sw - 11, 686), (sw - 4, 622), (sw - 26, 619),
          (sw - 39, 653, 154, high, 120, high),
          (91, high, v(69, 82), 654, v(69, 82), 632),
          (v(69, 82), 606, 100, 597, 146, 574),
          (sw - 24, 550, sw + 6, 530, sw + 6, 482),
          (sw + 6, 424, sw - 36, 390, 110, 390),
          (73, 390, 49, 398, 31, 408))
    add('℠', d.raw['™'] - 8, s, shift(list(d.paths['™'].contours)[-1], -8))


def fractions(d):
    """Match the baseline, top and short serif of the built-in fractions.
    Reserve a separate slash for typed fractions. U+2044 retains its
    original spacing even when a shaper enables frac automatically.
    """
    for i, (upper, lower) in enumerate(zip(SUP, SUB)):
        numerator = shift(d.paths[upper], 0, -68)
        if i == 1:
            numerator = next(iter(d.paths['½'].contours))
        d.add(f'{i}.numr', d.raw[upper], numerator)
        d.add(f'{i}.dnom', d.raw[lower], shift(d.paths[lower], 0, 148))
    d.add('⁄.frac', d.raw['⁄'], d.paths['⁄'])


def currencies(d):
    p, w, v = d.paths, d.raw, d.v
    t = v(36, 49)
    for c, b in [('₡', 'C'), ('₵', 'C'), ('₲', 'G')]:
        width = round(w[b] * .94)
        base = flip(p[b], .94, .94)
        if c == '₡':
            lean = 24 if d.italic else 54     # with the slant of the italic, the angle of ¢

            def slash(x):
                x -= t/2
                return P((x - lean, -79), (x + lean, 742),
                         (x + lean + t, 742), (x - lean + t, -79))
            d.add(c, width, base, slash(width*v(.44, .46)), slash(width*v(.64, .646)), like=b)
        else:
            x = width*(v(.55, .552) if b == 'C' else .5) - 17*(b == 'G')
            d.add(c, width, base, rect(x - t/2, -82, x + t/2, 748), like=b)
    x = v(76, 86)
    body = flip(p['P'], .95, .94, x)
    r = body.bounds[2] + v(28, 26)
    d.add('₱', r + v(40, 38), body, rect(18, 500, r, 500 + t), rect(18, 394, r, 394 + t), like='P')

    # A T under one more bar, which is as thick as that of the T.
    width = v(480, 514)
    bar, stem = v(44, 58), v(75, 112)
    x = (width - stem)/2
    e = v(23, 31)
    d.add('₸', width, rect(27, 654 - bar, width - 27, 654),
          P((32, 528), (width - 32, 528), (width - 22, 418), (width - 22 - e, 413),
            (width - 62, 470, width - 84, 528 - bar, width - 136, 528 - bar),
            (136, 528 - bar), (84, 528 - bar, 62, 470, 22 + e, 413), (22, 418)),
          rect(x, 74, x + stem, 500), d.model.foot(x, l=v(48, 42), r=v(48, 42), stem=stem), like='T')
    lari(d, t)


def lari(d, t):
    """An arch on a flat base, open at the lower right, with two bars that
    cross the arch and end inside it."""
    v = d.v
    width = v(506, 546)
    l, r, top = 32, width - 36, 596
    left, right = v(80, 114), v(66, 95)
    m = (l + r)/2 + v(3, 2)
    foot = v(44, 58)
    arch = P((r, 236), (r, 330), (r, 492, r - 78, top, m, top),
             (l + 92, top, l, 480, l, 312), (l, 122, l + 78, 0, l + 196, 0),
             (r + 3, 0), (r + 3, foot), (l + 218, foot),
             (l + left + 42, foot, l + left, 150, l + left, 322),
             (l + left, 474, m - 66, top - t, m - 3, top - t),
             (r - right - 46, top - t, r - right, 452, r - right, 322), (r - right, 236))
    gap = v(42, 48)
    d.add('₾', width, arch, *[rect(x - t/2, 372, x + t/2, 706) for x in (m - gap, m + gap)], like='C')


def arrows(d):
    v = d.v
    w, t = d.raw['→'], v(24, 35)
    arrow = d.paths['→']
    head = trim(d.paths['←'], rect(335, -30, w, 600))
    width = w + 116
    both = parts(head, rect(200, 270 - t, width - 200, 270 + t), flip(head, -1, 1, width))
    d.add('↔', width, both, upright=True)
    col = d.raw['↑']
    d.add('↕', col, both.transform(0, 1, -1, 0, col//2 + 270, 270 - width//2), upright=True)
    for i, c in enumerate('↗↖↙↘'):
        width = v(552, 592)
        p = turn(arrow, 45 + i*90, w/2, 270)
        d.add(c, width, shift(p, (width - w)/2), upright=True)
    # Preserve the head of the text arrow. Let the shaft flow into
    # the return curve in a single stroke of constant thickness.
    z, r = v(526, 550), v(674, 713)
    hook = P((216, 196 - t), (z, 196 - t),
             (z + 92, 196 - t, r + t, 261, r + t, 356),
             (r + t, 451, z + 92, 516 + t, z, 516 + t),
             (390, 516 + t), (390, 516 - t), (z, 516 - t),
             (z + 65, 516 - t, r - t, 423, r - t, 356),
             (r - t, 289, z + 65, 196 + t, z, 196 + t), (216, 196 + t))
    left = shift(head, 0, -74)
    width = r + t + 34
    hooked = parts(left, hook)
    d.add('↩', width, hooked, upright=True)
    d.add('↪', width, flip(hooked, -1, 1, width), upright=True)
    r = w - 70
    d.add('↵', r + 35, left, rect(224, 196 - t, r, 196 + t),
          rect(r - 2*t, 196, r, 604), upright=True)


def operators(d):
    v, add = d.v, d.add
    d.compose('Ω', 'Ω')
    for c, b in zip('∆∏∑', 'ΔПΣ'):
        add(c, d.raw[b] + 44, shift(d.paths[b], 22, -46), like=b)
    w = v(438, 471)
    l, r = v(112, 144), w - v(120, 150)
    low, high = v(-1, 11), v(412, 401)
    add('∂', w,
        P((80, 642), (90, 679), (w - 101, 676, w - 32, 509, w - 32, 283),
          (w - 32, 86, w - 115, -43, w * .45, -43),
          (93, -43, 31, 50, 31, 189), (31, 353, 116, 460, w * .49, 460),
          (w * .60, 460, r - 25, 447, r, 422), (r - 25, 546, w - 192, 622, 80, 642)),
        cut(P((l, 183), (l, 70, l + 31, low, 208, low),
              (287, low, r + 6, 105, r + 6, 281),
              (r + 6, 327, r + 5, 349, r + 3, 367),
              (r - 15, 390, 273, high, 232, high), (158, high, l, 317, l, 183))))
    t = v(46, 67)
    add('√', v(568, 600), P((15, 269), (137, 340), (161, 340),
        (v(258, 282), 45), (v(478, 499), 740), (v(478, 499) + t, 740),
        (v(268, 291), -127), (v(226, 234), -127), (v(101, 94), 251), (28, 233)))
    x, s = v(167, 171), v(71, 103)
    half = P((x, 257), (x, 542), (x, 722, x + 68, 801, x + 164, 801),
             (x + 225, 801, x + 257, 772, x + 257, 729),
             (x + 257, 700, x + 240, 681, x + 218, 681),
             (x + 169, 681, x + 191, 760, x + 151, 760),
             (x + s + 15, 760, x + s, 705, x + s, 560), (x + s, 257))
    add('∫', 2*x + s, half, flip(half, -1, -1, 2*x + s, 558))


def ornaments(d):
    v = d.v
    t = v(46, 64)

    def sign(c, r, p):
        half = r + 48
        d.add(c, 2*half, shift(p, half, 270), upright=True)

    for c, r in zip('■□', [v(151, 163), 178]):
        p = rect(-r, -r, r, r)
        if c == '□':
            p = parts(p, cut(rect(t - r, t - r, r - t, r - t)))
        sign(c, r, p)
    for c, r in zip('●○', [v(171, 184), 185]):
        p = oval(-r, -r, r, r)
        if c == '○':
            p = parts(p, cut(oval(t - r, t - r, r - t, r - t)))
        sign(c, r, p)
    r = v(199, 214)
    p = P((-r, -153), (0, 195), (r, -153))
    sign('▲', r, p)
    sign('▼', r, flip(p, 1, -1))
    sign('◆', r, P((-r, 0), (0, r), (r, 0), (0, -r)))

    def star(r, q):
        return P(*[(a*sin(i*pi/5), a*cos(i*pi/5) - 18)
                   for i, a in enumerate([r, q]*5)])

    sign('★', 211, star(v(216, 230), v(94, 111)))
    sign('☆', 231, parts(star(241, 114), cut(star(v(148, 124), v(70, 56)))))
    heart = P((0, -198), (-87, -97, -209, -32, -209, 81),
              (-209, 198, -74, 243, 0, 119),
              (74, 243, 209, 198, 209, 81), (209, -32, 87, -97, 0, -198))
    sign('♥', 209, heart)
    # Both answers have the same strokes and stand at the same height.
    thick, thin = v(66, 98), v(47, 66)
    sign('✓', 204, P((-198, 6), (-198 + thick*.72, 6 + thick*.66), (-62, -74), (168, 192),
                     (168 + thin*.8, 192 - thin*.66), (-54, -192), (-76, -192)))

    def slash(a):
        return P((-178, 172), (-178 + a*1.1, 192), (178, -172), (178 - a*1.1, -192))
    sign('✗', 182, parts(slash(thick), flip(slash(thin), -1, 1)))
