"""Upright Cyrillic at cap and x height, including the South Slavic letters."""
from pen import Shape
from letters import G, glyph, K, J
from accents import acute, grave, dieresis
from extended import breve
from greek import phi_bowl


for ch, model in zip('АВЕКМНОРСТХІЈЅГПФаеікорсухјѕ', 'ABEKMHOPCTXIJSΓΠΦaeiĸopcyxjs', strict=True):
    G[ch] = G[model]


def both(chars):
    def register(draw):
        G[chars[0]] = lambda p: draw(p, True)
        G[chars[1]] = lambda p: draw(p, False)
        return draw
    return register


def measures(p, cap):
    if cap:
        return p.C, p.CS, p.w(77, 106)
    return p.X, p.S, p.H


def bowl(s, p, x, y, right, height, side, bar):
    """Return from a soft sign's top join to the baseline, then draw the eye."""
    mid = height*.53
    s.L(x, height, y, height).hv(right, mid, .59, .57).vh(y-5, 0, .58, .6)
    s.M(x, bar).L(y-5, bar).hv(right-side, mid-2, .59, .57)
    return s.vh(y-1, height-bar, .57, .59).L(x, height-bar)


@glyph('Б')
def be(p):
    w = p.w
    a, end, bar = w(67, 48), w(425, 443), w(77, 106)
    x = a+p.CS
    s = Shape().M(a, 0).L(a, p.C, end, p.C, end, p.C-bar, x, p.C-bar)
    return bowl(s, p, x, 248, w(463, 478), w(425, 433), w(90, 124), bar)


@glyph('б')
def small_be(p):
    # A rising flag, cut across at the tip. The round below it follows o.
    w = p.w
    a, b, r = w(40, 28), w(122, 136), p.o1
    s = Shape().M(w(409, 405), w(806, 821)).L(w(436, 444), w(731, 723))
    s.C(w(258, 260), w(663, 650), (-1, -.6), 'h', .46, .53)
    s.C(b, w(430, 426), (-1, -.1), (-.14, -1), .69, .53)
    s.toh(w(283, 292), w(540, 544), .39, .5, .67)
    s.hv(r, 292, *J).vh(240, -p.O, *K).hv(a, 301, .6, .62)
    s.C(w(242, 237), w(741, 748), 'v', (1, .11), .64, .67)
    s.C(w(409, 405), w(806, 821), None, (1, .61), .5, .52)
    x, y = w(127, 150), w(314, 310)
    s.M(x, y).C(237, p.T-p.O, (.025, -1), 'h', .58, .58)
    s.hv(r-p.R, 283, *K).vh(w(261, 258), w(464, 443), *J)
    return s.frh(x, y, .36, .65, .5)


@glyph('в')
def small_ve(p):
    w = p.w
    a, H = w(72, 53), w(71, 94)
    b, x = a+p.S, p.X
    s = Shape().M(a, 0).L(a, x, 248, x).hv(w(427, 441), w(416, 414), .6, .58)
    s.C(w(335, 356), 291, 'v', (-3, -1), .7, .5)
    s.C(w(455, 468), 157, (4, -1), 'v', .5, .68).vh(253, 0, .58, .6)
    s.M(b, H).L(246, H).hv(w(367, 351), 158, .58, .57)
    s.vh(242, w(251, 237), .57, .58).L(b, w(251, 237))
    s.M(b, w(319, 325)).L(235, w(319, 325)).hv(w(342, 327), 398, .58, .57)
    return s.vh(241, x-H, .57, .58).L(b, x-H)


@glyph('г')
def small_ghe(p):
    a, d = p.w(96, 78), p.w(445, 461)
    return Shape().poly(a, 0, a, p.X, d, p.X, d, p.X-p.H, a+p.S, p.X-p.H, a+p.S, 0)


@both('Ґґ')
def ghe_upturn(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a, b = (w(92, 72), w(464, 474)) if cap else (w(96, 78), w(445, 461))
    return Shape().poly(a, 0, a, h, b-stem, h, b-stem, h+136, b, h+136,
                        b, h-bar, a+stem, h-bar, a+stem, 0)


@both('Дд')
def de(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a, b = w(18, 15), w(90, 106)
    d, u = w(437, 444), w(150, 128)
    c, v = d-w(80, 107), u+w(78, 101)
    depth = -159 if cap else -145
    s = Shape().M(a, depth).L(a, bar, w(48, 39), bar)
    s.C(u, h, (.52, 1), (.05, 1), .49, .57)
    s.L(d, h, d, bar, 500-a, bar, 500-a, depth,
        500-b, depth, 500-b, 0, b, 0, b, depth)
    s.M(w(136, 146), bar).L(c, bar, c, h-bar, v, h-bar)
    return s.C(w(136, 146), bar, (-.065, -1), (-.47, -1), .57, .49)


@both('Лл')
def el(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a, b, d = w(137, 107), w(218, 217), w(441, 457)
    s = Shape().M(w(20, 15), -7).L(w(24, 20), w(72, 98))
    s.C(w(111, 89), h*.55, (1, .08), (.095, 1), .68, .51)
    s.L(a, h, d, h, d, 0, d-stem, 0, d-stem, h-bar, b, h-bar, b-20, h*.52)
    return s.C(w(20, 15), -7, None, (-1, -.03), .58, .69)


@both('Жж')
def zhe(p, cap):
    # Lighten all five strokes, especially where the two diagonals fork.
    w = p.w
    h = p.C if cap else p.X
    stem = w(72, 96)
    a, b, x = w(24, 18), w(101, 116), 250-stem/2
    m = (w(379, 373) if cap else w(284, 282))
    k, u, v = w(126, 118), w(54, 68), w(35, 46)
    half = [(x, h), (x, m+v), (x-19, m+v), (b, h), (a, h),
            (k, m+4), (a-4, 0), (b-3, 0), (x-17, m-u+14), (x, m-u+14), (x, 0)]
    return Shape().poly(*(q for pt in half+[(500-x, y) for x, y in reversed(half)] for q in pt))


@both('Зз')
def ze(p, cap):
    w = p.w
    h, _, bar = measures(p, cap)
    t = bar if cap else w(72, 94)
    a, b, r, l = w(50, 34), w(451, 466), p.R, w(158, 147)
    mid, low = round(h*.526), round(h*.275)
    y, z = mid-t//2, mid+t//2
    s = Shape().M(w(76, 86), t+round(h*.079)).toh(230, t-p.O, .45, .5, .72)
    s.hv(b-r, low, .58, .57).vh(222, y, .57, .58).L(l, y, l, z, 226, z)
    s.hv(b-r-18, h-low+17, .58, .57).vh(236, h+p.O-t, .57, .58)
    s.frh(w(92, 103), h-t-round(h*.071), .45, .72, .5)
    s.L(a, h-round(h*.096)).toh(244, h+p.O, .45, .5, .72)
    s.hv(b-20, h-low+30, .58, .57).C(w(326, 347), mid+6, 'v', (-3, -1), .7, .5)
    s.C(b, low, (4, -1), 'v', .5, .67).vh(236, -p.O, .58)
    return s.frh(a-16, round(h*.104), .45, .72, .5)


G['И'] = lambda p: G['N'](p).flip(500)


@glyph('и')
def small_i(p):
    w = p.w
    a, b, c, h = w(61, 45), w(137, 146), w(148, 166), w(141, 193)
    x = p.X
    return Shape().poly(a, 0, a, x-5, b, x+5, b, h, 500-c, x,
                        500-a, x, 500-a, 0, 500-b, 0, 500-b, x-h, c, 0)


@glyph('м')
def small_em(p):
    w = p.w
    h, y = p.X, w(147, 128)
    a, b, c, d, k = w(25, 15), w(48, 33), w(130, 146), w(98, 110), w(28, 39)
    z = w(413, 366)
    return Shape().poly(a, 0, b, h, c, h, 250, w(277, 294), 500-c, h,
                        500-b, h, 500-a, 0, 500-d, 0, 500-d-11, z,
                        250+k, y, 250-k, y, d+11, z, d, 0)


@glyph('н')
def small_en(p):
    w = p.w
    a, d, h = p.x0, p.x1, p.X
    b, c, y = a+p.S, d-p.S, w(238, 222)
    return Shape().poly(a, 0, a, h-5, b, h+5, b, y+p.H, c, y+p.H, c, h-5,
                        d, h+5, d, 0, c, 0, c, y, b, y, b, 0)


@glyph('п')
def small_pe(p):
    a, d, h = p.x0, p.x1, p.X
    b, c, y = a+p.S, d-p.S, h-p.H
    return Shape().poly(a, 0, a, h, d, h, d, 0, c, 0, c, y, b, y, b, 0)


@glyph('т')
def small_te(p):
    a, x, y = p.w(40, 25), 250-p.S/2, p.X-p.H
    return Shape().poly(a, y, a, p.X, 500-a, p.X, 500-a, y,
                        500-x, y, 500-x, 0, x, 0, x, y)


@glyph('У')
def u(p):
    w = p.w
    s = Shape().M(w(13, 6), 722).L(w(108, 137), 722, w(264, 268), w(290, 353),
                                  w(396, 366), 722, w(485, 496), 722, w(306, 321), 187)
    s.C(124, -p.O, None, 'h', .54, .66).frh(w(30, 18), w(14, 19), .45, .7, .5)
    s.L(w(57, 55), w(88, 116)).toh(119, w(67, 94), .45, .5, .6)
    return s.C(w(215, 201), w(180, 206), 'h', (.34, 1), .62, .53)


@glyph('ф')
def small_ef(p):
    return phi_bowl(p, p.XO, -p.O, p.A, -210)


def uprights(p, cap, three, tail):
    h, stem, bar = measures(p, cap)
    w = p.w
    a = w(29, 26) if three else w(53, 35)
    d = 500-a
    if three:
        stem, bar = w(75, 94), w(72, 96)
    if tail == 'right':
        a = w(24, 14) if three else w(53, 36)
        d = w(440, 445) if three else 439
    tip = 0 if cap else 5
    s = Shape().M(a, 0).L(a, h-tip, a+stem, h+tip, a+stem, bar)
    if three:
        x = (a+d-stem)/2
        s.L(x, bar, x, h-tip, x+stem, h+tip, x+stem, bar)
    s.L(d-stem, bar, d-stem, h-tip, d, h+tip)
    if tail:
        z = w(479, 486) if tail == 'right' else 250+stem/2
        if tail == 'right':
            s.L(d, bar, z, bar)
        else:
            s.L(d, 0, z, 0)
        depth = -159 if cap else -145
        t = w(71, 91) if tail == 'right' else stem
        s.L(z, depth, z-t, depth, z-t, 0)
    else:
        s.L(d, 0)
    return s


for chars, three, tail in [('Цц', False, 'right'), ('Шш', True, None),
                            ('Щщ', True, 'right'), ('Џџ', False, 'middle')]:
    both(chars)(lambda p, cap, wide=three, end=tail: uprights(p, cap, wide, end))


@both('Чч')
def che(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a, d = w(50, 33), w(438, 455)
    c, t = d-stem, 0 if cap else 5
    y, z = (238, 482) if cap else (161, 359)
    s = Shape().M(a, h-t).L(a+stem, h+t, a+stem, z)
    s.vh(w(219, 226), y+bar, .62, .6).frh(c, y+bar+w(55, 40), .45, .68, .5)
    s.L(c, h-t, d, h+t, d, 0, c, 0, c, y+w(54, 42))
    return s.toh(w(195, 190), y, .45, .5, .68).hv(a, z, .59, .61)


@both('Ьь')
def soft(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a, z = w(72, 52), 0 if cap else 5
    s = Shape().M(a, 0).L(a, h-z, a+stem, h+z)
    return bowl(s, p, a+stem, 247, w(465, 479), 429 if cap else 352, p.R, bar)


@both('Ъъ')
def hard(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a, x = w(126, 110), w(19, 12)
    s = Shape().M(a, 0).L(a, h-bar, x, h-bar, x, h, a+stem, h)
    return bowl(s, p, a+stem, 278, w(471, 485), 429 if cap else 345, p.R, bar)


@both('Ыы')
def yery(p, cap):
    w = p.w
    h = p.C if cap else p.X
    a, d, stem = w(37, 21), w(463, 479), w(74, 98)
    z = 0 if cap else 5
    s = Shape().M(a, 0).L(a, h-z, a+stem, h+z)
    bowl(s, p, a+stem, w(165, 164), w(318, 331), 422 if cap else 352,
         w(77, 101), w(72, 94))
    return s.poly(d-stem, 0, d-stem, h-z, d, h+z, d, 0)


@both('Ээ')
def reverse_e(p, cap):
    w = p.w
    body = G['C' if cap else 'c'](p).flip(500)
    x, y = w(148, 133), 366 if cap else 277
    half = w(37, 50)
    return body.join(Shape().box(x, y-half, 419, y+half))


@both('Єє')
def ukrainian_ie(p, cap):
    return reverse_e(p, cap).flip(500)


@both('Юю')
def yu(p, cap):
    w = p.w
    h = p.C if cap else p.X
    a, b, d = w(32, 20), w(181, 166), w(479, 489)
    stem, r, bar = w(74, 99), w(75, 99), w(72, 94)
    t, y = (0, 366) if cap else (5, 277)
    s = Shape().oval(b, -p.O, d, h+p.O, 7, 18, K, J)
    s.oval(b+r, bar-p.O, d-r, h+p.O-bar, 8, 21, K, J, hole=True)
    left = Shape().poly(a, 0, a, h-t, a+stem, h+t, a+stem, y+bar/2, b+44, y+bar/2,
                        b+44, y-bar/2, a+stem, y-bar/2, a+stem, 0)
    return s.join(left)


G['Я'] = lambda p: G['R'](p).flip(500)


@glyph('я')
def ya(p):
    w = p.w
    d, k, x = w(434, 451), w(115, 149), p.X
    c, y, a = d-p.S, w(198, 184), w(49, 32)
    s = Shape().M(w(22, 10), 0).L(w(102, 91), w(151, 141))
    s.C(w(163, 140), w(221, 211), None, (2.2, 1), .49, .56)
    s.C(a, w(371, 373), (-3, 1), 'v', .58, .65).vh(244, x, .58, .6)
    s.L(d, x, d, 0, c, 0, c, y, w(302, 294), y)
    s.C(w(188, 204), w(132, 110), 'h', (-.55, -1), .61, .53).L(k, 0)
    s.M(c, y+p.H).L(c, x-p.H, 246, x-p.H).hv(a+p.R, 374, .58)
    return s.vh(247, y+p.H, .57, .58)


# Keep a narrow bowl in the single-cell Serbian ligatures.
@both('Љљ')
def lje(p, cap):
    w = p.w
    top, h, stem = (p.C if cap else p.X), w(70, 92), w(68, 89)
    a, b, c = w(98, 84), w(163, 165), w(216, 209)
    s = Shape().M(w(17, 15), -7).L(w(21, 18), h-6)
    s.C(a-14, top*.48, (1, .12), (.065, 1), .7, .55)
    s.L(a, top, c+stem, top)
    bowl(s, p, c+stem, 337, w(481, 486), 397 if cap else 332, w(72, 94), h)
    # Complete the left side of the external contour.
    eye = s.c.pop()
    s.L(c, 0, c, top-h, b, top-h, b-16, top*.46)
    s.C(w(17, 15), -7, (-.08, -1), (-1, -.04), .58, .69)
    s.c.append(eye)
    return s


@both('Њњ')
def nje(p, cap):
    w = p.w
    top, bar, stem = (p.C if cap else p.X), w(70, 92), w(68, 89)
    a, c, y = w(27, 21), w(211, 205), 397 if cap else 332
    z = 0 if cap else 5
    s = Shape().M(a, 0).L(a, top-z, a+stem, top+z, a+stem, y, c, y, c, top-z, c+stem, top+z)
    bowl(s, p, c+stem, 337, w(481, 486), y, w(72, 94), bar)
    s.c[0].extend([(c, 0), (c, y-bar), (a+stem, y-bar), (a+stem, 0)])
    return s


def crossed_arch(p, cap, descender):
    """Serbian tshe and dje share a crossbar. Only dje turns under the line."""
    w = p.w
    a, d, bar = w(92, 72), w(460, 478), w(73, 98)
    b, c = a+p.S, d-p.S
    s = Shape().M(a, 0)
    if cap:
        s.L(a, p.C-bar, w(13, 7), p.C-bar, w(13, 7), p.C, w(397, 412), p.C,
            w(397, 412), p.C-bar, b, p.C-bar)
    else:
        s.L(a, 689-bar, w(15, 5), 689-bar, w(15, 5), 689, a, 689,
            a, p.A-8, b, p.A, b, 689, w(352, 372), 689, w(352, 372), 689-bar, b, 689-bar)
    peak = w(532, 539) if cap else w(551, 547)
    s.L(b, peak-w(96, 86)).toh(w(318, 327), peak, .37, .5, .74).hv(d, 333, .6, .58)
    if descender:
        end = -p.O if cap else -224
        y = w(184, 192) if cap else 9
        s.L(d, y).vh(w(314, 317), end, .6, .58)
        s.frh(w(220, 227), end+30, .45, .72, .5).L(w(244, 252), end+w(99, 122))
        s.toh(w(303, 300), end+p.T, .45, .5, .7).hv(c, y-6, .58, .56)
    else:
        s.L(d, 0, c, 0)
    return s.L(c, 319).vh(295, peak-p.T, .6, .62).frh(b, 311, .36, .74, .5).L(b, 0)


both('Ћћ')(lambda p, cap: crossed_arch(p, cap, False))
both('Ђђ')(lambda p, cap: crossed_arch(p, cap, True))


for accent, bases, forms in (
    (breve, 'ИиУу', 'ЙйЎў'), (dieresis, 'ЕеІі', 'ЁёЇї'),
    (acute, 'ГгКк', 'ЃѓЌќ'), (grave, 'ЕеИи', 'ЀѐЍѝ'),
):
    for base, ch in zip(bases, forms, strict=True):
        cap = base.isupper()
        x = {'Г': 212, 'г': 211, 'Е': 258, 'е': 256, 'і': 252}.get(base, 250)
        body = G['ı' if base == 'і' else base]
        G[ch] = lambda p, draw=body, a=accent, cx=x, upper=cap: (
            draw(p) + a(p, cx, 778 if upper else 630, upper))
