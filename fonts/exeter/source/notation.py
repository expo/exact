"""Currencies, superior signs and symbols. The operator axis is at 302."""
from math import cos, sin, pi
from cyrillic import band
from drawing import adv, box, cut, ink, join, move, oval, path, put, stronger, together


def draw(d):
    v = d.v
    t = v(42, 62)
    w = v(405, 427)
    y = 532
    minus = box(36, y - t / 2, w - 36, y + t / 2)
    put('⁻', w, minus)
    put('⁺', w, join(minus, box((w - t) / 2, y - 164, (w + t) / 2, y + 164)))
    for c, b in zip('⁽⁾', '()'):
        put(c, 241, move(stronger(ink(b), 14), 8, 375, .64, .565))
    put('ⁿ', adv('n') * .60 + 16, move(stronger(ink('n'), v(24, 22)), 8, 348, .60, .56))

    ring = d.still(d.f.ring(407, 347, v(366, 372), v(44, 63)), 347, .5)
    put('℗', 814, together(ring, move(stronger(ink('P'), 14), 250, 138, .583, .60)))
    w = adv('™')
    put('℠', w - 22, together(move(stronger(ink('S'), 16), 13, 396, .44, .43),
                              move(stronger(ink('M'), 13), 303, 396, .422, .43)))
    currencies(d)
    arrows(d)
    operators(d)
    ornaments(d)


def currencies(d):
    v = d.v
    t = v(41, 56)
    for c, b in [('₡', 'C'), ('₵', 'C'), ('₲', 'G')]:
        w = adv(b) * .9
        base = move(ink(b), 0, 0, .90, .94)
        if c == '₡':
            lean = 28 if d.italic else 66      # with the slant of the italic, the same angle as ¢

            def slash(x):
                x -= t / 2
                return path((x - lean, -79), (x + lean, 742), (x + lean + t, 742), (x - lean + t, -79))
            put(c, w, join(base, slash(w * v(.445, .475)), slash(w * v(.63, .67))))
        else:
            x = w * (v(.55, .57) if b == 'C' else .52)
            put(c, w, join(base, box(x - t / 2, -82, x + t / 2, 748)))
    x = v(97, 119)
    p = move(ink('P'), x, 0, .94, .94)
    r = p.bounds[2] + v(34, 32)
    put('₱', r + v(44, 42), join(p, box(22, 502, r, 502 + t), box(22, 398, r, 398 + t)))

    # A T under one more bar, which is as thick as that of the T.
    w = v(632, 672)
    bar = v(48, 66)
    k = w / adv('T')
    tee = band(move(ink('T'), 0, 0, k, 528 / 696), 420, 560, v(48, 61) * 528 / 696 - bar)
    put('₸', w, together(tee, box(34, 654 - bar, w - 34, 654)))
    lari(d, t)


def lari(d, t):
    """An arch on a flat base, open at the lower right, with two bars that
    cross the arch and end inside it."""
    v = d.v
    w = v(660, 712)
    l, r, top = 42, w - 46, 596
    left, right = v(103, 148), v(84, 122)
    m = (l + r) / 2 + v(4, 2)
    foot = v(50, 68)
    arch = path((r, 236), (r, 330), (r, 492, r - 104, top, m, top),
                (l + 122, top, l, 480, l, 312), (l, 122, l + 104, 0, l + 262, 0),
                (r + 4, 0), (r + 4, foot), (l + 292, foot),
                (l + left + 58, foot, l + left, 150, l + left, 322),
                (l + left, 474, m - 88, top - t, m - 4, top - t),
                (r - right - 62, top - t, r - right, 452, r - right, 322), (r - right, 236))
    gap = v(52, 60)
    put('₾', w, join(arch, *[box(x - t / 2, 372, x + t / 2, 706) for x in (m - gap, m + gap)]))


def arrows(d):
    v = d.v
    t = v(27, 46)
    # The source arrow in Italic is counter-slanted until the final pass.
    arrow = move(ink('→'), -256 * d.lean, 0, 1, 1, d.lean)
    left = move(arrow, 868, 0, -1, 1)
    head = cut(left, box(398, -100, 895, 800))
    two = join(head, move(arrow, 148))
    # A full shaft bridges both heads, terminating before their curved shoulders.
    two = join(two, box(249, 302 - t, 754, 302 + t))
    put('↔', 1016, d.still(two))
    put('↕', 648, d.still(move(two, 626, 302 - .912 * 508, 0, 0, -1, .912)))
    for i, c in enumerate('↗↖↙↘'):
        angle = pi / 4 + i * pi / 2
        a, b = cos(angle), sin(angle)
        p = move(arrow, 366 - 434 * a + 302 * b, 302 - 434 * b - 302 * a, a, a, -b, b)
        put(c, 732, d.still(p))

    x = 675
    p = path((322, 220 - t), (x, 220 - t),
             (x + 114, 220 - t, 852 + t, 286, 852 + t, 390),
             (852 + t, 494, x + 114, 560 + t, x, 560 + t), (503, 560 + t),
             (503, 560 - t), (x, 560 - t),
             (x + 80, 560 - t, 852 - t, 455, 852 - t, 390),
             (852 - t, 325, x + 80, 220 + t, x, 220 + t), (322, 220 + t))
    hooked = join(move(head, 0, -82), p)
    put('↩', 942, d.still(hooked))
    put('↪', 942, d.still(move(hooked, 942, 0, -1, 1)))
    put('↵', 824, d.still(join(move(head, 0, -82), box(333, 220 - t, 725, 220 + t),
                              box(725 - 2 * t, 220, 725, 647))))


def operators(d):
    v = d.v
    for c, b in zip('∆∏∑', 'ΔПΣ'):
        put(c, adv(b) + 48, move(ink(b), 24, -46))
    w = v(580, 626)
    l, r = v(141, 184), w - v(152, 202)
    put('∂', w, cut(
        path((112, 642), (121, 679), (w - 120, 675, w - 42, 507, w - 42, 283),
             (w - 42, 88, w - 149, -43, w * .45, -43),
             (116, -43, 41, 50, 41, 189), (41, 353, 153, 460, w * .49, 460),
             (337, 460, r - 26, 448, r, 422), (r - 28, 549, w - 242, 626, 112, 642)),
        path((l, 184), (l, 70, l + 42, v(1, 13), 271, v(1, 13)),
             (372, v(1, 13), r + 8, 107, r + 8, 281),
             (r + 8, 327, r + 7, 350, r + 4, 367),
             (r - 18, 391, 353, v(415, 404), 302, v(415, 404)),
             (205, v(415, 404), l, 317, l, 184))))
    t = v(53, 76)
    put('√', 711, path((21, 269), (181, 340), (206, 340),
                       (v(332, 360), 41), (576, 740), (576 + t, 740),
                       (v(345, 362), -127), (v(297, 302), -127),
                       (v(132, 120), 253), (34, 233)))
    x = v(207, 200)
    s = v(83, 120)
    half = path((x, 300), (x, 562), (x, 741, x + 81, 835, x + 203, 835),
                (x + 275, 835, x + 317, 802, x + 317, 754),
                (x + 317, 723, x + 295, 703, x + 268, 703),
                (x + 205, 703, x + 233, 792, x + 182, 792),
                (x + s + 18, 792, x + s, 730, x + s, 587), (x + s, 300))
    put('∫', 2 * x + s, join(half, move(half, 2 * x + s, 604, -1, -1)))


def ornaments(d):
    v = d.v
    t = v(52, 73)
    mid = 270

    def sign(c, radius, outline):
        w = 2 * (radius + 66)
        put(c, w, d.still(move(outline, w / 2, mid)))

    for c, radius in zip('■□', [v(176, 193), 208]):
        r = radius
        p = box(-r, -r, r, r)
        if c == '□':
            p = cut(p, box(t - r, t - r, r - t, r - t))
        sign(c, r, p)
    for c, radius in zip('●○', [v(202, 217), 214]):
        r = radius
        p = oval(-r, -r, r, r)
        if c == '○':
            p = cut(p, oval(t - r, t - r, r - t, r - t))
        sign(c, r, p)
    r = v(231, 251)
    p = path((-r, -180), (0, 222), (r, -180))
    sign('▲', r, p)
    sign('▼', r, move(p, 0, 0, 1, -1))
    sign('◆', r, path((-r, 0), (0, r), (r, 0), (0, -r)))

    def star(r, q):
        return path(*[(a * sin(i * pi / 5), a * cos(i * pi / 5))
                      for i, a in enumerate([r, q] * 5)])

    sign('★', 247, move(star(v(251, 266), v(109, 128)), 0, -20))
    sign('☆', 268, move(cut(star(280, 132), star(v(171, 150), v(81, 66))), 0, -20))
    heart = path((0, -231), (-101, -113, -246, -39, -246, 93),
                 (-246, 229, -86, 282, 0, 141),
                 (86, 282, 246, 229, 246, 93),
                 (246, -39, 101, -113, 0, -231))
    sign('♥', 246, heart)
    # Both answers have the same strokes and stand at the same height.
    thick, thin = v(76, 116), v(54, 78)
    sign('✓', 236, path((-228, 8), (-228 + thick * .72, 8 + thick * .66), (-70, -84), (196, 222),
                        (196 + thin * .8, 222 - thin * .66), (-60, -222), (-86, -222)))

    def slash(a):
        return path((-206, 200), (-206 + a * 1.1, 222), (206, -200), (206 - a * 1.1, -222))

    sign('✗', 210, join(slash(thick), move(slash(thin), 0, 0, -1, 1)))
