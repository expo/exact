"""Open vowels and hooked letters. All measurements are on the skinny pen."""
import pathops
from outline import line as P, rect, parts, cut, flip, shift
from slant import flag
from repertoire import trim


def latin(d):
    v, add, p, w = d.v, d.add, d.paths, d.raw
    for c, b in zip('Ɖɛʋ', 'Ðευ'):
        d.compose(c, b)
    for c, b, h in [('Ɔ', 'C', 696), ('ɔ', 'c', 512)]:
        add(c, w[b], flip(p[b], -1, -1, w[b], h), like=b)
        d.parents[c] = ('Э', 'O') if c == 'Ɔ' else ('э', 'o')
    add('Ɛ', w['З'], flip(p['З'], -1, 1, w['З']), like='З')
    d.parents['Ɛ'] = ('O', 'S')
    z = v(108, 134)
    add('ŉ', w['n'] + z, shift(p['’'], -v(37, 41)), shift(p['n'], z), like='n')
    d.parents['ŉ'] = ('’', 'n')
    # Keep U's entry. The right stroke returns from a pear-shaped terminal.
    x = v(69, 65)
    r = w['U'] - v(29, 27)
    inner = r - v(78, 109)
    y = v(36, 51)
    head = flip(d.model.foot(x, cap=True), 1, -1, 0, 696)
    add('Ʋ', w['U'], head,
        P((x, 611), (x, 262), (x, 82, 141, -14, v(267, 286), -14),
          (w['U'] - 102, -14, r, 174, r, 462),
          (r, 627, r - 31, 710, r - v(96, 115), 710),
          (r - v(126, 155), 710, inner - 42, 685, inner - 42, v(660, 642)),
          (inner - 42, 599, inner, 569, inner, 392),
          (inner, 162, inner - 51, y, v(295, 313), y),
          (200, y, x + d.cap, 118, x + d.cap, 274), (x + d.cap, 611)), like='U')
    d.parents['Ʋ'] = ('U', 'O')
    hooks(d)
    fork(d)
    loops(d)
    horns(d)


def crook(d, x, e):
    """The ascender of ɓ ɗ ƙ. Its ball hangs well clear of the stem, where the
    flag of f itself would leave only a speck of white."""
    v, s = d.v, d.s
    ball = v(80, 97)
    z = x + e
    return P((x, 500), (x, 560), (x, 690, x + e*.24, 764, x + e*.62, 764),
             (z - 38, 764, z, 738, z, 700),
             (z, 668, z - 17, 700 - ball/2, z - ball/2, 700 - ball/2),
             (z - ball*.78, 700 - ball/2, z - ball, 672, z - ball - 10, 694),
             (z - ball - 18, 716, x + e*.55 + 10, v(727, 721), x + e*.55, v(727, 721)),
             (x + s + 26, v(727, 721), x + s, 672, x + s, 575), (x + s, 500))


def hooks(d):
    v, add, p, w, s = d.v, d.add, d.paths, d.raw, d.s
    x = v(64, 59)
    r = v(282, 306) if d.italic else v(300, 322)
    for c, b, z, e in [('ɓ', 'b', x, v(248, 288)), ('ƙ', 'k', x, v(242, 282)),
                       ('ɗ', 'd', r, v(226, 264))]:
        body = trim(p[b], rect(-20, 530, 540, 806))
        end = v(48, 66) if c == 'ɗ' else 0
        add(c, w[b] + end, body, crook(d, z, e), like=b)
    d.parents['ɗ'] = ('d', 'f')

    # The retroflex tail turns right and ends in the same ball.
    upright = list(p['d'].contours)
    shaft = parts(*upright[:-1]) if d.italic else parts(*upright[:2], *upright[3:])
    z, e = r + s, r + s + v(126, 140)
    add('ɖ', w['d'] + v(40, 48), shaft,
        P((r, 200), (r, -20), (r, -160, z - 18, -238, e - v(70, 78), -238),
          (e - 24, -238, e, -212, e, -174), (e, -146, e - 15, -126, e - v(39, 48), -126),
          (e - v(67, 80), -126, e - v(60, 73), v(-198, -188), e - v(77, 85), v(-198, -188)),
          (z + 14, v(-198, -188), z, -130, z, -20), (z, 200)), like='d')
    d.parents['ɖ'] = ('d', 'q')

    # The top line runs on to the left and curls down, with no step at the stem.
    factor = v(.993, .986) if d.italic else 1
    a = v(76, 70)*factor
    dx = v(98, 118)
    x = a + dx
    t = v(86, 102)
    top, under = 696, 696 - v(51, 64)
    curl = P((x + 58, top), (x - 42, top), (x - 112, top, 10, top - 42, 10, top - 126),
             (10, top - 164, 29, top - 188, 12 + t/2, top - 188),
             (t - 5, top - 188, 10 + t, top - 168, 10 + t, top - 140),
             (10 + t, top - 112, t - 9, top - 104, t - 9, top - 84),
             (t - 9, under - 6, x - 66, under, x - 44, under),
             (x - 13, under, x, under - 26, x, under - 80), (x + 58, under - 80))
    for c, b in zip('ƁƊ', 'BD'):
        body = trim(p[b], rect(-40, 500, a, 742))
        add(c, w[b] + dx, shift(body, dx), curl, like=b)
        d.parents[c] = ('T', b)

    def tail(z, stem):
        return P((z, 160), (z, -14), (z, -129, z - 20, -191, z - 66, -191),
                 (z - 95, -191, z - 85, v(-136, -116), z - 127, v(-136, -116)),
                 (z - 151, v(-136, -116), z - 166, -153, z - 166, -179),
                 (z - 166, -215, z - 133, -236, z - 88, -236),
                 (z + 6, -236, z + stem, -151, z + stem, -12), (z + stem, 160))

    cap = trim(p['F'], rect(-60, -61, 491, 144))
    add('Ƒ', w['F'] + 44, shift(parts(cap, tail(a, d.cap * factor)), 44), like='F')
    d.parents['Ƒ'] = ('J', 'F')
    left = v(91, 83) if d.italic else v(71, 67)
    stem = v(75, 110) if d.italic else s
    body = trim(p['f'], rect(-80, -266, 408, 114))
    add('ƒ', w['f'] + 58, shift(parts(body, tail(left, stem)), 58), dx=0)
    d.parents['ƒ'] = ('j', 'f')


def fork(d):
    """Replace the head of a right-hand arm with a hook that grows out of it."""
    v = d.v
    ball = v(80, 95)
    for c, b, top, split, y, out in [('Ƴ', 'Y', 696, .54, 523, v(84, 94)),
                                     ('ƴ', 'y', 512, .54, 290 if d.italic else 352, v(72, 80)),
                                     ('Ƙ', 'K', 696, .40, 566, v(90, 98))]:
        w = d.raw[b]
        body = d.paths[b]
        split *= w

        def section(height):
            band = rect(split, height, w + 24, height + .01)
            l, _, r, _ = pathops.op(body, band, pathops.PathOp.INTERSECTION).bounds
            return l, r

        l, r = section(y)
        a, z = section(y - 12)
        rise = (top - y)*.55
        u, t = l + (l - a)/12*rise, r + (r - z)/12*rise
        e = t + out
        low = top - 6 - ball/2
        crest, eye = top + 58, top + v(18, 11)
        hook = P((l, y), (u, y + rise, e - v(76, 80), crest, e, crest),
                 (e + 36, crest, e + ball*.72, crest - 24, e + ball*.72, crest - 64),
                 (e + ball*.72, crest - 98, e + ball*.5, low, e + ball*.2, low),
                 (e - ball*.22, low, e - ball*.2, eye, e - ball*.46, eye),
                 (e - ball*.46 - 22, eye, r + (t - r)*.8, y + rise*.8, r, y))
        d.add(c, e + ball*.72 + 18, trim(body, rect(split, y, w + 30, 799)), hook, like=b)


def loops(d):
    v = d.v
    for c, b, h, depth in [('Ɣ', 'V', 696, -14), ('ɣ', 'v', 512, -236)]:
        cap = c == 'Ɣ'
        w = d.raw[b]
        mid = w / 2
        fine = v(48, 62) if cap else v(44, 56)
        x = v(106, 124) if cap else v(93, 111)
        y = depth + v(87, 100)
        cross = depth + v(212, 242)
        a, z = mid - x, mid + x
        l = v(46, 40) if cap else v(39, 35)
        r = w - l
        stem = (d.cap if cap else d.s) + v(6, 8)
        tip = d.model.tip + 2 * cap
        flag_in = v(62, 55) if cap else v(53, 53)
        # The narrow counter is rounded at the bottom but has a sharp
        # apex. The flared diagonal heads come from the skinny V.
        meet = (mid + v(16, 23), cross + v(98, 120))
        left, right = mid - v(32, 40), mid + v(39, 49)
        join = cross + 31

        def side(x0, x1, y1):
            return (x1 - x0) / (h - y1)

        u, t = side(l, left, join), side(l + stem, *meet)
        m, n = side(r - fine, *meet), side(r, right, join)
        j = tip + 64
        lhs = flag(l, h, stem, (u, t), l - 8, flag_in, tip)
        rhs = flag(r - fine, h, fine, (m, n), flag_in, w - 8 - r, tip)
        outline = P((l + u*j, h - j), (l + stem + t*j, h - j), meet,
                    (r - fine + m*j, h - j), (r + n*j, h - j), (right, join),
                    (right + 42, cross - 21, z, y + 36, z, y),
                    (z, depth + 31, mid + 55, depth, mid, depth),
                    (mid - 58, depth, a, depth + 32, a, y),
                    (a, y + 45, left - 47, cross - 19, left, join))
        inner = P((mid, cross - 28),
                  (mid - 35, cross - 70, a + fine, y + 28, a + fine, y),
                  (a + fine, depth + 57, mid - 28, depth + fine - 8, mid, depth + fine - 8),
                  (mid + 28, depth + fine - 8, z - fine, depth + 57, z - fine, y),
                  (z - fine, y + 28, mid + 35, cross - 70, mid, cross - 28))
        d.add(c, w, lhs, rhs, outline, cut(inner), like=b)


def horns(d):
    v = d.v
    end = v(143, 163)
    horn = P((-16, 8), (40, 8, 77, 40, 77, 77),
             (77, 99, 58, 110, 58, 134),
             (58, 156, 75, 172, v(99, 105), 172),
             (v(126, 142), 172, end, 149, end, 111),
             (end, 36, 80, v(-32, -44), -16, v(-32, -44)))
    d.mark('\u031b', horn)
    for c, b in zip('ƠơƯư', 'OoUu'):
        w = d.raw[b]
        base = d.paths[b]
        if b == 'O':
            x, y = w - v(139, 157), 609
        elif b == 'o':
            x, y = w - v(106, 120), 435
            if d.italic:
                x -= 17
        elif b == 'U':
            scale = v(.993, .986) if d.italic else 1
            x, y = v(471, 513) * scale, 667
            base = trim(base, rect(x, 479, w + 15, 725))
        else:
            x, y = w - v(76, 87), 452
        factor = .86 if b == 'u' else 1
        room = v(23, 31) if b == 'u' else v(26, 40)
        d.add(c, w + room, base, flip(horn, factor, factor, x, y), like=b)
        d.horns[b] = (x, y)
