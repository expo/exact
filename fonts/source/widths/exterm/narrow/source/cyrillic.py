"""Cyrillic. Lowercase crossbars follow e, capitals follow H."""
from pen import Line, box, cut, flip, join, oval, poly, shift
from parts import bowl, post, ring, rule, size, slant

SHARED = dict(zip("АВЕКМНОРСТХІЈЅГПФҮӘӨаеікорсухјѕһәћ", "ABEKMHOPCTXIJSΓΠΦYƏΘaeiĸopcyxjshəħ"))


def draw(f):
    f.put("ү", join(f.paths["v"], post(250, -192, 61, f.p(64, 102))))
    for cap in (True, False):
        stems(f, cap)
        bowls(f, cap)
        slopes(f, cap)
    singles(f)


def stems(f, cap):
    p, v, h, x, r = f.p, f.v, f.h, f.x, f.X
    top = 714 if cap else 500
    mid = p(385, 383) if cap else p(251, 246)
    b = h if cap else p(60, 81)
    s = x+v

    def put(c, path):
        f.put(c if cap else c.lower(), path)

    def tail(a, end=p(478, 488)):
        return join(box(a, 0, end, h), box(end-p(58, 77), -149, end, h))

    if cap:
        put("И", flip(f.paths["N"]))
    else:
        a, z = p(89, 73), p(445, 460)
        put("Г", join(box(a, 0, a+v, top), box(a, top-h, z, top)))
        put("Т", join(post(250, 0, top, v), box(x, top-h, r, top)))
        put("П", poly(x, 0, x, top, r, top, r, 0, r-v, 0, r-v, top-h, s, top-h, s, 0))
        put("Н", join(box(x, 0, s, top), box(r-v, 0, r, top), rule(mid, x, r, b)))
        d = p(100, 143)
        put("И", poly(x, 0, x, top, s, top, s, d, r-v, top, r, top, r, 0,
                      r-v, 0, r-v, top-d, s, 0))
        a, t, w, low = p(36, 22), p(56, 79), p(22, 29), p(137, 116)
        put("М", poly(a, 0, a, top, a+t+6, top, 250, p(234, 239), 494-a-t, top, 500-a, top,
                      500-a, 0, 500-a-t, 0, 500-a-t, p(384, 339), 250+w, low, 250-w, low,
                      a+t, p(384, 339), a+t, 0))
    ghe = f.paths["Γ" if cap else "г"]
    end = ghe.bounds[2]
    put("Ґ", join(ghe, box(end-v, top-h, end, top+124)))
    put("Ғ", join(ghe, rule(357 if cap else mid, 2 if cap else 21, 318, p(55, 74))))

    # The three stems are just lighter than m, with more air at the centre.
    def sha(a, z, t, b):
        return join(box(a, 0, a+t, top), box(z-t, 0, z, top),
                    post((a+z)/2, 0, top, t-2), box(a, 0, z, b))

    a, t, b = p(38, 34), p(53, 70), p(57, 76)
    put("Ш", sha(a, 500-a, t, b))
    z, end = p(433, 439), p(481, 490)
    put("Щ", join(sha(p(25, 24), z, t-2, b), box(z-14, 0, end, b),
                  box(end-t, -149, end, b)))
    put("Џ", join(box(x, 0, s, top), box(r-v, 0, r, top),
                  box(x, 0, r, h), post(250, -149, h, p(59, 82))))
    a, z = p(48, 32), p(397, 409)
    put("Ц", join(box(a, 0, a+v, top), box(z-v, 0, z, top), box(a, 0, z, h), tail(z-v)))
    put("Ң", join(box(a, 0, a+v, top), box(z-v, 0, z, top), rule(mid, a, z, h), tail(z-v)))

    def cheek(a, z):
        # The right side of the cup runs up to the stem as in u.
        y = (253 if cap else 153)-p(0, 9)
        m, u = (a+z)/2-15, z-v
        high = y+(179 if cap else 144)
        return (Line(a, top).v(high).vh(m, y, .73)
                .c(m+60, y, u-22, y+20, u, y+53).v(0).h(z).v(top)
                .h(u).v(y+p(128, 147))
                .c(u-25, y+h+28, m+49, y+h, m, y+h)
                .hv(a+v, high, .77).v(top).end())

    put("Ч", cheek(x, r))
    put("Ҷ", join(cheek(a, z), tail(z-v)))
    put("Ұ", join(f.paths["Y" if cap else "ү"],
                  rule(192 if cap else -45, 89, 411, p(53, 71))))


def bowls(f, cap):
    p, v, h, x, r, z = f.p, f.v, f.h, f.x, f.X, f.r
    top = 714 if cap else 500
    mid = p(385, 383) if cap else p(251, 246)
    b = p(57, 77)

    def put(c, path):
        f.put(c if cap else c.lower(), path)

    def low(a, m, e, t=v, d=h):
        return join(box(a, 0, a+t, top), bowl(a+10, m, e, 0, mid+d/2, t, d))

    put("Ь", low(x+4, 264, z))
    put("Ъ", join(low(p(118, 112), 282, z+8), box(p(14, 6), top-h, 165, top)))
    w, d = p(56, 77), p(55, 73)
    a, e = p(34, 22), p(466, 478)
    if cap:
        put("Ы", join(low(a, 178, p(326, 332), w, d), box(e-w, 0, e, top)))
    else:
        # Leave more white after the post than between it and the bowl.
        y, stroke = p(445, 452), p(61, 88)
        put("Ы", join(low(p(47, 39), 176, p(315, 313), stroke, p(60, 81)),
                      box(y-stroke, 0, y, top)))
    put("Ю", join(box(a, 0, a+w, top), rule(mid, a, 226, d),
                  ring(180, -6, e, top+6, w, d, .75, .82 if cap else .75)))
    cee = f.paths["C" if cap else "c"]
    put("Э", join(flip(cee), rule(mid, 171, 422, b)))
    put("Є", join(cee, rule(mid, 78, 329, b)))
    if cap:
        put("Б", join(low(x, 258, z), box(x, top-h, r-5, top)))
    else:
        put("Ө", join(f.paths["o"], rule(mid, 80, 420, b)))
        put("В", join(low(x, 259, z, v, b),
                      bowl(x+10, 252, z-22, mid-b/2, top, v, b, .71)))
        y = p(185, 161)
        put("Я", flip(join(box(x, 0, x+v, top), bowl(x+10, 261, z-7, y, top, v, h),
                           slant(p(402, 402), 0, 234, y+23, p(86, 118)))))
    # The right half of both Serbian ligatures is the same small soft sign.
    t, b = p(54, 72), p(53, 70)
    m = p(216, 206)
    soft = low(m, 342, 500-a, t, b)
    put("Њ", join(soft, box(a, 0, a+t, top), rule(mid, a, m+t, b)))
    put("Љ", join(soft, knee(p(65, 57), 4, top, t, b), box(86, top-b, m+t, top)))


def knee(x, end, top, v, h):
    bend = top*.56
    return (Line(x, top).v(bend).c(x, 121, x-15, h, end, h).v(0)
            .c(x+v-19, 0, x+v, 93, x+v, bend).v(top).end())


def slopes(f, cap):
    p, v, h, r = f.p, f.v, f.h, f.X
    top, mid = (714, 372) if cap else (500, 255)

    def put(c, path):
        f.put(c if cap else c.lower(), path)

    a = p(133, 119)
    put("Л", join(knee(a, p(20, 6), top, v, h), box(a, top-h, r, top), box(r-v, 0, r, top)))
    a, z, d, w = p(139, 132), p(396, 410), p(16, 7), p(58, 77)
    inset = d if cap else p(43, 38)
    put("Д", join(Line(a, top).v(top*.61)
        .c(a, 184, 111, 94, 71, 15).h(71+v).c(110+v, 95, a+v, 178, a+v, top*.61)
        .v(top-h).h(z-v).v(0).h(z).v(top).end(),
        box(inset, 0, 500-inset, h), box(inset, -148, inset+w, h),
        box(500-inset-w, -148, 500-inset, h)))

    def zhe(a, z):
        # Both forks join the centre on the stem. Keep the two wedges of white deep.
        m = (a+z)/2
        w, t = p(54, 70), p(54, 73)
        crotch = m+p(48, 62)
        end = z-w-(5 if cap else 9)
        arm = poly(m, mid+18, end, top, z, top, crotch, mid, z, 0, end, 0, m, mid-18)
        return join(post(m, 0, top, t), arm, shift(flip(arm), 2*m-500))

    put("Ж", zhe(p(19, 7), p(481, 493)))

    def tailed(body, start, edge=500-d):
        return join(body, box(start, 0, edge, h), box(edge-w, -148, edge, h))

    end = p(425, 433)
    put("Җ", tailed(zhe(p(17, 5), end), end-p(52, 70)))
    for ch, base in (("Қ", "K" if cap else "ĸ"), ("Ҳ", "X" if cap else "x")):
        body = size(f.paths[base], p(41, 28), 0, end, top)
        start = end-(p(69, 94) if base == "ĸ" else p(49, 70))
        put(ch, tailed(body, start, 462 if ch == "Қ" else 500-d))


def singles(f):
    p, put, g, v, h, x, z = f.p, f.put, f.paths, f.v, f.h, f.x, f.X
    put("Я", flip(g["R"]))
    put("З", flip(g["Ɛ"]))
    put("з", flip(g["ɛ"]))
    put("У", Line(x-7, 714).h(x-7+v)
        .c(x+v, 608, 175, 516, 266, p(340, 378))
        .c(316, 490, z-v-2, 608, z+6-v, 714).h(z+6)
        .c(z, 580, 375, 450, 299, 272)
        .c(213, 75, 174, -6, 68, -6).h(38).v(h-6).h(65)
        .c(133, h-6, 170, 150, p(231, 215), p(270, 274))
        .c(131, 470, x-1, 584, x-7, 714).end())
    a, r = f.l, f.r
    m, top = 222, p(453, 463)
    put("б", cut(Line(a, m).v(334)
        .c(a, 533, 95, 600, 242, 636)
        .c(318, 654, 374, 668, 412, 724).to(r-8, 724-h)
        .c(403, 607, 332, 596, 253, 636-h)
        .c(157, 548, a+v+12, 505, a+v, top-53)
        .c(151, top-19, 191, top, 268, top)
        .hv(r, m, .74).vh(250, -6, .74).hv(a, m, .74).end(),
        oval(a+v, h-6, r-v, top-h, .79)))
    a = p(24, 12)
    put("ф", join(ring(a, -6, 500-a, 506, p(57, 78), p(56, 75)),
                  post(250, -192, 714, p(59, 82))))
    put("ђ", join(g["ħ"], Line(z, 72).v(-31).vh(298, -200, .75)
        .h(226).v(-200+h).h(298).hv(z-v, -31, .76).v(72).end()))
    put("Һ", join(size(g["n"], x, 0, z, 448), box(x, 0, x+v, 714)))
    a, e = p(103, 86), p(465, 479)
    for ch in "ЋЂ":
        body = size(g["n"], a, 0, e, 449)
        desc = box(a, 0, a+v, 714)
        if ch == "Ђ":
            # Continue the same inside edge as the fitted arch of Ћ.
            inside = e-v*(e-a)/(z-x)
            body = cut(body, box(250, -1, 500, 166))
            body = join(body, Line(e, 208).v(158).vh(316, -6, .73)
                        .h(241).v(h-6).h(316).hv(inside, 158, .77).v(208).end())
        put(ch, join(body, desc, box(9, 714-h, 376, 714)))
