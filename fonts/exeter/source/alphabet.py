"""Hooked consonants, open vowels and the two horned vowels."""
from drawing import po, adv, box, cut, ink, join, move, path, put
from cyrillic import tail


def draw(d):
    f, v = d.f, d.v
    for c, b in [('Ɔ', 'C'), ('ɔ', 'c')]:
        put(c, adv(b), move(ink(b), adv(b), 696 if b == 'C' else 512, -1, -1))
    put('Ɛ', adv('З'), move(ink('З'), adv('З'), 0, -1, 1))
    d.same['ɛ'] = 'ε'
    d.same['ʋ'] = 'υ'
    put('Ʋ', adv('U'), join(
        f.captop(v(97, 88)),
        path((v(97, 88), 624), (v(97, 88), 253),
             (v(97, 88), 74, 193, -14, 354, -14),
             (539, -14, v(680, 730), 177, v(680, 730), 469),
             (v(680, 730), 615, v(645, 686), 710, v(563, 595), 710),
             (v(524, 545), 710, v(501, 511), 682, v(501, 511), v(650, 633)),
             (v(501, 511), 583, v(577, 574), 571, v(577, 574), 392),
             (v(577, 574), 169, 505, v(42, 54), 388, v(42, 54)),
             (274, v(42, 54), v(97, 88) + d.cap, 123, v(97, 88) + d.cap, 284),
             (v(97, 88) + d.cap, 624))))

    # The ball hangs well clear of the stem. The flag of f itself would leave
    # only a speck of white over the bowl of b.
    def crook(x, e):
        ball = v(95, 116)
        s = d.s
        return path((x, 500), (x, 560), (x, 690, x + 78, 764, x + e * .63, 764),
                    (x + e - 46, 764, x + e, 738, x + e, 700),
                    (x + e, 668, x + e - 20, 700 - ball / 2, x + e - ball / 2, 700 - ball / 2),
                    (x + e - ball * .78, 700 - ball / 2, x + e - ball, 672, x + e - ball - 12, 694),
                    (x + e - ball - 22, 716, x + e * .55 + 12, v(724, 718), x + e * .55, v(724, 718)),
                    (x + s + 36, v(724, 718), x + s, 672, x + s, 575), (x + s, 500))

    z = f.A + 5 if d.italic else v(87, 78)
    for c, b, x, e in [('ɓ', 'b', z, v(318, 372)), ('ƙ', 'k', z + (0 if d.italic else 1), v(312, 366)),
                       ('ɗ', 'd', f.sd + 4 if d.italic else v(401, 399), v(292, 338))]:
        end = v(68, 92) if c == 'ɗ' else 0
        put(c, adv(b) + end, join(cut(ink(b), box(-10, 534, 800, 810)), crook(x, e)))

    # The retroflex tail turns right and ends in the same ball.
    x = f.sd + 4 if d.italic else v(401, 399)
    z, r = x + d.s, v(158, 172)
    put('ɖ', adv('d') + v(44, 52), join(
        cut(ink('d'), box(x, -30, 730, 160)),
        path((x, 221), (x, -20), (x, -160, z - 24, -238, z + r * .45, -238),
             (z + r * .8, -238, z + r, -212, z + r, -174),
             (z + r, -146, z + r - 18, -126, z + r - v(46, 56), -126),
             (z + r - v(78, 92), -126, z + r - v(70, 84), v(-196, -186), z + r * .4, v(-196, -186)),
             (z + 18, v(-196, -186), z, -130, z, -20), (z, 221))))

    # The top line runs on to the left and curls down, with no step at the stem.
    bar = v(54, 70)
    for c, b in [('Ɓ', 'B'), ('Ɗ', 'D')]:
        a, dx = v(103, 94), v(112, 136)
        x = a + dx
        t = v(100, 118)
        top = 696
        curl = path((x + 70, top), (x - 50, top), (x - 136, top, 12, top - 42, 12, top - 126),
                    (12, top - 164, 34, top - 188, 14 + t / 2, top - 188),
                    (t - 6, top - 188, 12 + t, top - 168, 12 + t, top - 140),
                    (12 + t, top - 112, t - 10, top - 104, t - 10, top - 84),
                    (t - 10, top - bar - 6, x - 82, top - bar, x - 54, top - bar),
                    (x - 16, top - bar, x, top - bar - 26, x, top - bar - 80),
                    (x + 70, top - bar - 80))
        put(c, adv(b) + dx, join(move(cut(ink(b), box(-6, 500, a, 743)), dx), curl))

    x = v(103, 94)
    put('Ƒ', adv('F') + 30, move(join(
        cut(ink('F'), box(-10, -40, 390, 149)), box(x, 67, x + d.cap, 207),
        tail(d, x, d.cap)), 30))
    left = v(110, 101) if d.italic else v(99, 88)
    stem = v(88, 139) if d.italic else d.s
    body = join(cut(ink('f'), box(-200, -300, 500, 163)), box(left, 58, left + stem, 236),
                tail(d, left, stem))
    put('ƒ', adv('f') + 60, move(body, 60))
    for c, b, top, left, height, out in [('Ƴ', 'Y', 696, .535, 523, v(108, 122)),
                                         ('ƴ', 'y', 512, .535, 290 if d.italic else 357,
                                          v(92, 104)),
                                         ('Ƙ', 'K', 696, .38, 566, v(118, 128))]:
        raised(d, c, b, top, left, height, out)

    gamma(d)
    horns(d)


def raised(d, c, b, top, left, height, out):
    """Replace the head of a right-hand arm with a hook that grows out of it."""
    v = d.v
    w = adv(b)

    def section(y):
        band = box(w * left, y, w + 60, y + .02)
        l, _, r, _ = po.op(ink(b), band, po.PathOp.INTERSECTION).bounds
        return l, r

    l, r = section(height)
    l0, r0 = section(height - 12)
    rise = (top - height) * .55
    e = r + (r - r0) / 12 * rise + out
    ball = v(98, 116)
    crest, eye = top + 58, top + v(16, 10)
    hook = path((l, height),
                (l + (l - l0) / 12 * rise, height + rise, e - 96, crest, e, crest),
                (e + 44, crest, e + ball * .72, crest - 24, e + ball * .72, crest - 64),
                (e + ball * .72, crest - 98, e + ball * .5, crest - 64 - ball / 2,
                 e + ball * .2, crest - 64 - ball / 2),
                (e - ball * .22, crest - 64 - ball / 2, e - ball * .2, eye, e - ball * .46, eye),
                (e - ball * .46 - 28, eye, r + (r - r0) / 12 * rise * .8, height + rise * .8, r, height))
    put(c, e + ball * .72 + 22, join(cut(ink(b), box(w * left, height, w + 80, 827)), hook))


def gamma(d):
    f, v = d.f, d.v
    for c, height, depth in [('Ɣ', 696, -14), ('ɣ', 512, -236)]:
        caps = c == 'Ɣ'
        w = adv('V' if caps else 'v')
        mid = w / 2
        x = v(135, 162) if caps else v(115, 139)
        cross = depth + v(231, 256)
        stem = d.cap if caps else d.s
        fine = v(55, 71)
        a, b = mid - x, mid + x
        y = depth + v(97, 108)
        top = height, -1
        options = f.CAPW if caps else {}
        left, right = mid - 35, mid + 28
        p = path(*f.wing(stem + (146 if caps else 109), (stem + 88, height - 110), (right, cross + 125), top, **options),
                 (right, cross + 125),
                 *f.gniw(w - (216 if caps else 177), (w - 147, height - 110), (right, cross + 125), top, **options),
                 *f.wing(w - 12, (w - 147 + fine, height - 110), (mid + 47, cross + 43), top, **options),
                 (mid + 47, cross + 43), (mid + 94, cross - 15, b, y + 47, b, y),
                 (b, depth + 34, mid + 73, depth, mid + 4, depth),
                 (mid - 77, depth, a, depth + 36, a, y),
                 (a, y + 51, mid - 100, cross - 12, left, cross + 43),
                 *f.gniw(7, (84, height - 110), (left, cross + 43), top, **options))
        p = cut(p, path((mid, cross - 18), (mid - 49, cross - 61, a + fine, y + 33, a + fine, y),
                        (a + fine, depth + 65, mid - 37, depth + 42, mid, depth + 42),
                        (mid + 35, depth + 42, b - fine, depth + 62, b - fine, y),
                        (b - fine, y + 34, mid + 52, cross - 63, mid, cross - 18)))
        put(c, w, p)


def horns(d):
    v = d.v
    horn = path((-20, 10), (48, 10, 94, 43, 94, 83),
                (94, 110, 71, 117, 71, 149),
                (71, 173, 91, 192, v(118, 126), 192),
                (v(149, 164), 192, v(173, 190), 165, v(173, 190), 123),
                (v(173, 190), 42, 95, -32, -20, v(-32, -44)))
    d.horn = horn
    for c, b in zip('ƠơƯư', 'OoUu'):
        w = adv(b)
        if b == 'O':
            x, y = w - v(167, 186), 608
        if b == 'o':
            x, y = w - v(126, 148), 427
        if b == 'U':
            x, y = w - v(114, 109), 635
        if b == 'u':
            x, y = w - v(105, 117), 455
        if d.italic and b == 'o':
            x -= 17
        scale = .85 if b == 'u' else 1
        body = ink(b)
        if b == 'U':
            body = cut(body, box(v(620, 674 if d.italic else 672), 480, w + 10, 740))
            x, y = v(612, 663), 664
        put(c, w + (v(24, 33) if b == 'u' else v(29, 47)),
            join(body, move(horn, x, y, scale, scale)))
