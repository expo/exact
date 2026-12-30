"""West African and Turkic forms. All stems and bowls start on the Skinny grid."""
from cyrillic import measures
from letters import G, J, K, Q, Z
from pen import Shape


def horns(g, p):
    # The horn leaves the shoulder level and ends just over the letter, so
    # the space above is free for a tone. The bowl gives up some width for it.
    w = p.w
    for key, base in zip('ƠơƯư', 'OoUu'):
        h = p.C if base.isupper() else p.X
        if base in 'Uu':
            left, right = (w(-36, -24), w(-40, -44)) if base == 'U' else (w(-42, -38), w(-42, -46))
            x = (w(446, 464) if base == 'U' else p.x1) + right
            z, y = 0 if base == 'U' else 5, w(-66, -88)
            body = G[base](p).ease((w(150, 166), left), (340, right))
            horn = (Shape().M(x-20, z+y).L(x-20, z-2).L(x, z)
                    .B(x+w(25, 21), z+3, x+w(30, 26), z+30, x+w(18, 14), 70)
                    .L(x+w(76, 76), w(94, 95))
                    .B(x+w(106, 98), w(4, -10), x+w(66, 54), z+y, x-20, z+y))
        else:
            left, right = (w(-10, -8), w(-34, -28)) if base == 'O' else (w(-20, -16), w(-34, -28))
            body = G[base](p).ease((w(130, 154), left), (w(366, 346), right))
            horn = (Shape().M(332, w(-68, -72))
                    .B(w(406, 402), w(-70, -72), w(432, 424), w(-28, -34), w(412, 403), 44)
                    .L(w(474, 476), 70)
                    .B(w(512, 514), w(-40, -46), w(468, 466), w(-142, -172),
                       346, w(-138, -168)))
        g[key] = body.join(horn.move(0, h))


def cap_hook(p, base):
    w = p.w
    # Move the upright to make room for the flag. Ease off the inside
    # wall by the same few units as on the descender forms of Cyrillic.
    a = 124
    relief = w(5, 6)
    b = a+p.CS-relief
    if base == 'K':
        s = Shape().poly(a, 0, a, 722, b, 722, b, w(366, 380),
                         w(384, 365), 722, w(476, 489), 722,
                         w(295, 318), w(395, 391), w(485, 493), 0,
                         w(393, 372), 0, w(241, 249), w(322, 301),
                         b, w(253, 276), b, 0)
    else:
        a0 = w(70, 50) if base == 'B' else w(60, 42)
        side = w(19, 17) if base == 'B' else w(10, 9)

        def inset(x, y):
            if x == a0:
                return a, y
            amount = min(1, max(0, (x-a0-p.CS)/(325-a0-p.CS)))
            return x+(a-a0-relief)*(1-amount)+side*amount, y

        s = G[base](p).map(inset)
    flag = (Shape().M(w(8, 4), w(543, 523)).vh(a, 722, .62, .58)
            .L(b-9, 722, b-9, 722-p.H)
            .B(a-9, 722-p.H, w(81, 94), w(610, 586), w(76, 89), w(534, 512)))
    return s.join(flag)


def lower_hook(p, base):
    w = p.w
    a = p.x0 if base == 'b' else w(68, 50)
    b = a+p.S
    h = w(814, 822)
    head = (Shape().M(a, 580).vh(219, h, .6, .58)
            .frh(w(334, 348), w(786, 790), .45, .71, .5)
            .L(w(311, 317), w(714, 689))
            .toh(225, h-p.T, .45, .5, .72).hv(b, 585, .58, .6))
    return G[base](p).cut(Shape().box(0, 603, b+2, 790)).join(head)


def hooked_d(p):
    w = p.w
    # A wider relative of ď, with a continuous turn into the flag.
    a, d = w(26, 14), w(388, 396)
    b, c = a+w(84, 113), d-w(82, 112)
    s = (Shape().M(d, 580).L(d, 0, c+w(11, 15), 0, c+w(6, 8), w(100, 92))
         .toh(w(190, 185), -p.O, *Q).hv(a, 255, *J)
         .vh(w(211, 201), p.XO, *K).frh(c, w(484, 492), *Z).L(c, 590)
         .vh(464, w(814, 822), .61, .58)
         .frh(w(494, 498), w(810, 817), .48, .7, .45)
         .L(w(486, 488), w(733, 710)).toh(466, w(736, 714)).hv(d, 580, .59, .58))
    s.M(c, w(386, 384)).toh(212, p.XO-p.T, *Q).hv(b, 262, *K)
    return s.vh(w(201, 198), p.T-p.O, *J).frh(c, w(206, 208), *Z)


def descended_d(p):
    w = p.w
    d = p.x1-w(10, 13)
    a = d-p.S+w(9, 11)
    foot = (Shape().M(a, 78).L(d, 78, d, -56)
            .vh(490, w(-145, -120), .66, .64).L(492, -224)
            .hv(a, -66, .6, .58))
    return G['d'](p).move(d-p.x1).join(foot)


def ef(p):
    w = p.w
    a = w(118, 89)
    b = a+p.CS
    m = w(330, 310)
    s = Shape().M(a, -12).L(a, 722, w(482, 490), 722, w(482, 490),
                             w(645, 616), b, w(645, 616), b, m+p.H, w(417, 430),
                             m+p.H, w(417, 430), m, b, m, b, -12)
    s.vh(53, -224, .62, .56).frh(w(7, 4), -218).L(w(16, 17), w(-139, -110))
    return s.toh(50, w(-144, -116)).hv(a, -12, .6, .6)


def florin(p):
    # The upright f of the text, with the foot of its capital.
    w = p.w
    a, b = w(164, 146), w(248, 262)
    foot = Shape().M(a, 40).L(b, 40, b, -12).vh(w(104, 110), -224, .62, .56)
    foot.frh(w(56, 54), -218).L(w(65, 67), w(-139, -110))
    return G['f'](p).join(foot.toh(w(100, 108), w(-144, -116)).hv(a, -12, .6, .6))


def hooked_y(p, cap):
    # Lift the right arm over its neighbours and turn it well to the right:
    # at text sizes this hook is all that tells the letter from y.
    w = p.w
    if cap:
        a, b = w(184, 171), w(264, 291)
        s = Shape().M(w(7, 0), 722).L(w(99, 128), 722, 229, w(362, 400), w(320, 286), w(640, 616))
        s.B(w(358, 334), w(760, 752), w(392, 374), 812, w(460, 452), 812)
        s.B(w(475, 470), 812, w(488, 486), 809, w(500, 500), w(803, 802))
        s.L(w(485, 479), w(727, 698)).B(w(477, 471), w(731, 702), w(468, 463), w(733, 704),
                                        w(458, 454), w(733, 704))
        s.B(w(432, 430), w(733, 704), w(416, 415), w(706, 680), w(400, 397), w(650, 622))
        s.L(w(274, 304), w(303, 316)).B(w(268, 295), w(286, 295), b, w(269, 278), b, w(250, 256))
        s.L(b, 0, a, 0, a, w(250, 256))
        return s.B(a, w(270, 278), w(180, 167), w(286, 295), w(172, 159), w(304, 316))
    s = Shape().M(w(8, 2), p.X).L(w(94, 124), p.X, w(232, 235), w(66, 122), w(314, 290), w(404, 396))
    s.B(w(354, 326), w(592, 586), w(384, 368), 704, w(459, 452), 704)
    s.B(w(475, 471), 704, w(488, 487), w(701, 700), w(500, 501), w(695, 692))
    s.L(w(485, 480), w(620, 588)).B(w(477, 472), w(624, 592), w(468, 464), w(626, 594),
                                   w(459, 456), w(626, 594))
    s.B(w(429, 429), w(626, 594), w(414, 417), w(570, 548), w(396, 403), w(478, 474))
    s.L(w(278, 304), w(-37, -24)).B(w(243, 269), w(-162, -163), w(185, 207), -224, w(114, 124), -224)
    s.B(w(72, 78), -224, w(38, 40), w(-207, -206), w(9, 3), w(-176, -172)).L(w(37, 44), w(-106, -72))
    s.B(w(62, 68), w(-132, -96), w(84, 92), w(-145, -109), w(113, 119), w(-145, -109))
    return s.B(w(154, 156), w(-145, -109), w(182, 178), w(-108, -80), w(198, 190), w(-30, -22)).L(
        w(202, 194), 0)


def schwa(p):
    w = p.w
    a, d = w(32, 21), w(466, 478)
    b, c = a+w(90, 124), d-w(92, 128)
    s = Shape().M(w(57, 41), 650).toh(243, 722+p.O, .45, .5, .72)
    s.hv(d, 383, .59, .58).vh(239, -p.O, .58, .58).hv(a, 332, .59, .58)
    s.L(a, w(375, 394), c, w(397, 413)).C(236, w(656, 628), (-.04, 1), 'h', .6, .6)
    s.frh(w(98, 101), w(585, 562), .45, .72, .5)
    s.M(c-2, w(321, 310)).L(b, w(304, 297))
    s.C(240, w(65, 91), (.04, -1), 'h', .56, .6)
    return s.C(c-2, w(321, 310), 'h', (.06, 1), .6, .58)


def open_e(p):
    w = p.w
    a, h = w(39, 27), w(78, 104)
    s = Shape().M(w(465, 478), 77).toh(260, -p.O, .44, .5, .72)
    s.hv(a, 194, .6, .58).C(w(164, 148), 376, 'v', (3.2, 1), .68, .5)
    s.C(a+22, 546, (-2.6, 1), 'v', .5, .67).vh(267, 722+p.O, .57, .6)
    s.frh(w(453, 466), 652, .45, .68, .5).L(w(413, 406), w(586, 560))
    s.toh(267, 722+p.O-h, .44, .5, .7).hv(a+22+p.R, 538, .6, .58)
    s.vh(281, w(414, 426), .58, .6).L(350, w(414, 426), 350, w(338, 324), 275, w(338, 324))
    s.hv(a+p.R+2, 200, .6, .57).vh(264, h-p.O, .57, .59)
    return s.frh(w(425, 419), w(144, 169), .45, .72, .5)


def gamma(p, cap):
    w = p.w
    if cap:
        a, b, h = w(19, 8), w(112, 144), 722
        apex, neck = w(361, 395), w(286, 297)
        waist, outer, inner = w(47, 62), w(151, 169), w(71, 57)
        low, high = -p.O, w(232, 218)
    else:
        a, b, h = w(24, 11), w(114, 139), p.X
        apex, neck = w(112, 143), w(28, 44)
        waist, outer, inner = w(41, 55), w(136, 154), w(62, 48)
        low, high = -224, w(-18, -20)
    y = (high+low)/2
    s = Shape().M(a, h).L(b, h, 250, apex, 500-b, h, 500-a, h, 250+waist, neck)
    s.C(250+outer, y, (1.2, -1), 'v', .52, .7).vh(248, low, .6, .61)
    s.hv(250-outer, y, .6, .58).C(250-waist, neck, 'v', (1.2, 1), .68, .5)
    s.M(250, high).C(250-inner, y+6, (-1, -1), 'v', .52, .67)
    s.vh(250, low+w(63, 85), .58, .6).hv(250+inner, y+6, .6, .58)
    return s.C(250, high, 'v', (-1, 1), .67, .52)


def hooked_v(p, cap):
    w = p.w
    h, stem, bar = measures(p, cap)
    a = w(29, 17) if cap else w(37, 23)
    d = 500-a
    mid = 410 if cap else 302
    x = 265 if cap else 249
    z = 240 if cap else 208
    v = w(65, 57) if cap else w(43, 39)
    s = Shape().M(a, h-(0 if cap else 5)).L(a+stem, h+(0 if cap else 5), a+stem+v, z)
    s.C(x, bar-p.O+4, None, 'h', .59, .56).hv(d-p.R-2, mid, .575, .59)
    s.C(w(294, 277), h-bar, 'v', (-1, .23), .63, .57).L(313, h+p.O)
    s.C(d, mid, (1, -.16), 'v', .6, .6).vh(x-6, -p.O, .58, .58)
    return s.C(a+v, z-17, 'h', (-v, h-z+17), .58, .56)


def cyrillic(g, p):
    w = p.w
    g['Ү'], g['Ө'], g['һ'] = ('Y',), ('Θ',), ('h',)
    g['Ә'], g['ә'] = ('Ə',), ('ə',)
    g['ө'] = G['о'](p).join(Shape().box(93, (p.X-p.H)/2, 407, (p.X+p.H)/2))
    g['ү'] = Shape().poly(w(25, 11), p.X, w(115, 142), p.X, 250, w(181, 222),
                          w(387, 360), p.X, w(475, 489), p.X, 250+p.S/2, w(124, 161),
                          250+p.S/2, -210, 250-p.S/2, -210, 250-p.S/2, w(124, 161))
    # Shha is Che turned about, which keeps its arch lower than that of һ.
    g['Һ'] = G['Ч'](p).turn(500, p.C)
    for cap in (True, False):
        h, stem, bar = measures(p, cap)
        y = w(183, 165) if cap else 14
        body = G['Y'](p) if cap else g['ү']
        g['Ұ' if cap else 'ұ'] = body.join(Shape().box(84, y-bar/2, 416, y+bar/2))
        y = round(h*.49)
        g['Ғ' if cap else 'ғ'] = G['Г' if cap else 'г'](p).join(
            Shape().box(w(18, 7), y-bar/2, w(371, 385), y+bar/2))
        deep = -159 if cap else -145
        # The last diagonal itself runs on under the line, as deep as in Ц.
        for key, base in zip('ҚҲҖ', 'КХЖ'):
            g[key if cap else key.lower()] = G[base if cap else base.lower()](p).descend(deep)
        # An upright gets the foot of Ц, which steps out to the right.
        x, tail = w(482, 488), w(70, 88)
        for key, base in zip('ҢҶ', 'НЧ'):
            body = G[base if cap else base.lower()](p).move(-w(8, 10))
            foot = Shape().box(x-w(86, 112), 0, x, bar).join(Shape().box(x-tail, deep, x, bar))
            g[key if cap else key.lower()] = body.join(foot)


def draw(p):
    g = {}
    horns(g, p)
    for c, base in zip('ƁƊƘ', 'BDK'):
        g[c] = cap_hook(p, base)
    g['Ɖ'] = ('Đ',)
    g['ɓ'], g['ƙ'] = lower_hook(p, 'b'), lower_hook(p, 'k')
    g['ɗ'], g['ɖ'] = hooked_d(p), descended_d(p)
    g['Ƒ'], g['ƒ'] = ef(p), florin(p)
    g['Ƴ'], g['ƴ'] = hooked_y(p, True), hooked_y(p, False)
    g['Ɔ'], g['ɔ'] = G['C'](p).turn(500, 722), G['c'](p).turn(500, p.X)
    g['Ə'], g['ə'] = schwa(p), G['e'](p).turn(500, p.X)
    g['Ɛ'], g['ɛ'] = open_e(p), ('ε',)
    g['Ɣ'], g['ɣ'] = gamma(p, True), gamma(p, False)
    g['Ʋ'], g['ʋ'] = hooked_v(p, True), hooked_v(p, False)
    cyrillic(g, p)
    return g
