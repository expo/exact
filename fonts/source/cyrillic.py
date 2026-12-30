"""Cyrillic for Russian, Ukrainian, Belarusian, Bulgarian, Serbian and Macedonian, in all four
masters. An italic has the forms of handwriting for г д и п т ц ш щ."""
from drawing import art, box, cut, oval, p
from frame import FAR, Frame, mirror, move

LETTERS = ''.join(map(chr, range(0x400, 0x460))) + 'Ґґ№₴₽'

ZE = (
    ((52, 660), (112, 704, 186, 728, 268, 728), (430, 728, 530, 654, 530, 540), (530, 462, 488, 404, 404, 378),
     (512, 360, 566, 296, 566, 204), (566, 70, 452, -12, 284, -12), (186, -12, 104, 14, 40, 60), (70, 130),
     (128, 88, 196, 60, 276, 60), (396, 60, 462, 114, 462, 202), (462, 292, 396, 338, 270, 338), (196, 338),
     (196, 408), (266, 408), (372, 408, 428, 454, 428, 532), (428, 612, 366, 657, 264, 657),
     (196, 657, 134, 636, 84, 594)),
    ((36, 652), (106, 702, 186, 728, 282, 728), (470, 728, 578, 654, 578, 536), (578, 462, 536, 410, 456, 384),
     (558, 366, 610, 302, 610, 208), (610, 70, 484, -12, 296, -12), (190, -12, 98, 14, 26, 64), (70, 166),
     (134, 120, 204, 92, 282, 92), (386, 92, 446, 136, 446, 210), (446, 286, 386, 322, 276, 322), (192, 322),
     (192, 418), (272, 418), (366, 418, 416, 454, 416, 522), (416, 586, 362, 625, 268, 625),
     (196, 625, 132, 602, 76, 558)))
SMALL_ZE = (
    ((44, 488), (96, 524, 156, 542, 222, 542), (350, 542, 426, 488, 426, 402), (426, 342, 392, 298, 330, 280),
     (412, 266, 454, 218, 454, 150), (454, 52, 366, -12, 232, -12), (154, -12, 88, 8, 34, 46), (62, 108),
     (108, 74, 162, 53, 224, 53), (310, 53, 356, 90, 356, 150), (356, 212, 308, 246, 216, 246), (150, 246),
     (150, 306), (214, 306), (290, 306, 330, 338, 330, 392), (330, 446, 286, 478, 214, 478),
     (164, 478, 116, 462, 74, 432)),
    ((32, 490), (90, 532, 158, 552, 236, 552), (382, 552, 466, 494, 466, 404), (466, 346, 434, 304, 376, 286),
     (454, 272, 494, 224, 494, 156), (494, 52, 394, -12, 242, -12), (156, -12, 82, 10, 22, 52), (62, 134),
     (114, 98, 170, 78, 232, 78), (308, 78, 348, 106, 348, 154), (348, 204, 304, 230, 222, 230), (148, 230),
     (148, 314), (220, 314), (288, 314, 322, 338, 322, 384), (322, 430, 280, 458, 214, 458),
     (164, 458, 116, 442, 70, 410)))
U = (
    ((8, 716), (116, 716), (332, 280), (532, 716), (630, 716), (366, 150), (318, 46, 254, -12, 156, -12),
     (122, -12, 92, -6, 64, 4), (82, 76), (104, 68, 128, 64, 152, 64), (212, 64, 246, 92, 278, 158), (288, 180)),
    ((4, 716), (166, 716), (360, 330), (534, 716), (684, 716), (426, 160), (366, 34, 286, -12, 176, -12),
     (136, -12, 98, -6, 64, 6), (92, 116), (118, 106, 146, 100, 174, 100), (224, 100, 252, 122, 278, 172),
     (284, 184)))
CHE = (
    ((64, 716), (161, 716), (161, 472), (161, 376, 214, 330, 306, 330), (378, 330, 440, 344, 502, 370), (502, 716),
     (599, 716), (599, 0), (502, 0), (502, 296), (436, 268, 368, 256, 294, 256), (144, 256, 64, 330, 64, 460)),
    ((52, 716), (201, 716), (201, 490), (201, 404, 240, 366, 324, 366), (388, 366, 444, 378, 498, 400), (498, 716),
     (647, 716), (647, 0), (498, 0), (498, 298), (436, 274, 372, 264, 300, 264), (134, 264, 52, 342, 52, 478)))
SMALL_CHE = (
    ((60, 530), (156, 530), (156, 366), (156, 288, 196, 252, 270, 252), (320, 252, 366, 260, 412, 278), (412, 530),
     (508, 530), (508, 0), (412, 0), (412, 216), (364, 196, 314, 188, 258, 188), (128, 188, 60, 244, 60, 350)),
    ((48, 540), (189, 540), (189, 384), (189, 314, 218, 284, 284, 284), (328, 284, 368, 290, 408, 304), (408, 540),
     (549, 540), (549, 0), (408, 0), (408, 218), (364, 202, 318, 194, 262, 194), (118, 194, 48, 252, 48, 364)))
BE = (
    ((46, 284), (46, 560, 140, 690, 330, 730), (400, 743, 446, 754, 488, 774), (512, 707),
     (466, 685, 418, 672, 350, 659), (210, 630, 148, 560, 134, 436), (176, 500, 240, 534, 326, 534),
     (480, 534, 573, 428, 573, 266), (573, 100, 464, -12, 308, -12), (140, -12, 46, 98, 46, 284)),
    ((39, 290), (39, 580, 140, 700, 344, 736), (418, 749, 470, 761, 514, 783), (546, 690),
     (496, 667, 446, 654, 378, 640), (252, 620, 184, 576, 164, 480), (212, 524, 276, 546, 350, 546),
     (504, 546, 603, 440, 603, 272), (603, 100, 486, -12, 318, -12), (142, -12, 39, 100, 39, 290)))
BE_HOLE = (
    ((147, 256), (147, 130, 210, 52, 310, 52), (412, 52, 473, 134, 473, 256), (473, 386, 412, 466, 310, 466),
     (208, 466, 147, 386, 147, 256)),
    ((185, 262), (185, 150, 232, 92, 318, 92), (408, 92, 458, 158, 458, 262), (458, 372, 408, 442, 322, 442),
     (232, 442, 185, 372, 185, 262)))
VE = (
    ((75, 0), (75, 530), (290, 530), (420, 530, 482, 482, 482, 400), (482, 340, 452, 300, 396, 284),
     (470, 272, 512, 224, 512, 154), (512, 56, 432, 0, 292, 0)),
    ((62, 0), (62, 540), (310, 540), (456, 540, 522, 488, 522, 402), (522, 344, 492, 302, 438, 286),
     (512, 272, 552, 226, 552, 158), (552, 56, 466, 0, 320, 0)))
VE_HOLES = (
    (((171, 306), (276, 306), (350, 306, 384, 336, 384, 388), (384, 442, 350, 467, 274, 467), (171, 467)),
     ((203, 324), (286, 324), (354, 324, 384, 346, 384, 390), (384, 434, 354, 456, 286, 456), (203, 456))),
    (((171, 62), (284, 62), (374, 62, 412, 92, 412, 154), (412, 216, 372, 247, 284, 247), (171, 247)),
     ((203, 84), (298, 84), (376, 84, 410, 110, 410, 158), (410, 206, 376, 234, 298, 234), (203, 234))))
YA = (
    ((465, 0), (465, 530), (256, 530), (120, 530, 50, 474, 50, 378), (50, 296, 98, 244, 178, 226), (22, 0),
     (134, 0), (276, 214), (369, 214), (369, 0)),
    ((526, 0), (526, 540), (276, 540), (124, 540, 42, 480, 42, 376), (42, 290, 96, 234, 176, 214), (16, 0),
     (176, 0), (302, 198), (385, 198), (385, 0)))
YA_HOLE = (
    ((369, 282), (262, 282), (184, 282, 146, 314, 146, 374), (146, 436, 186, 465, 264, 465), (369, 465)),
    ((385, 284), (292, 284), (218, 284, 186, 314, 186, 370), (186, 428, 220, 456, 292, 456), (385, 456)))

BREVE = (
    ((-158, 756), (-152, 660, -90, 600, 0, 600), (90, 600, 152, 660, 158, 756),
     (82, 756), (76, 692, 46, 656, 0, 656), (-46, 656, -76, 692, -82, 756)),
    ((-186, 768), (-180, 656, -106, 594, 0, 594), (106, 594, 180, 656, 186, 768),
     (80, 768), (72, 704, 44, 674, 0, 674), (-44, 674, -72, 704, -80, 768)))

# One side of Ж, from the middle of its stem.
ZHE = (
    ((0, 330), (42, 330), (330, 716), (428, 716), (172, 400), (438, 0), (336, 0), (116, 322), (42, 250), (0, 250)),
    ((0, 318), (68, 318), (322, 716), (482, 716), (216, 410), (508, 0), (334, 0), (150, 300), (68, 224), (0, 224)))
SMALL_ZHE = (
    ((0, 262), (36, 262), (240, 530), (326, 530), (142, 308), (342, 0), (250, 0), (94, 246), (36, 192), (0, 192)),
    ((0, 262), (60, 262), (244, 540), (386, 540), (194, 316), (408, 0), (262, 0), (128, 232), (60, 172), (0, 172)))

# The arch of Ћ, and of Ђ with its hook.
TSHE = (
    ((290, 330), (290, 396), (346, 434, 416, 452, 480, 452), (612, 452, 684, 384, 684, 262), (684, 0), (587, 0),
     (587, 252), (587, 334, 544, 378, 462, 378), (402, 378, 344, 362, 290, 330)),
    ((330, 300), (330, 404), (386, 440, 452, 458, 520, 458), (666, 458, 742, 388, 742, 262), (742, 0), (593, 0),
     (593, 250), (593, 318, 558, 352, 488, 352), (436, 352, 384, 336, 330, 300)))
DJE = (
    ((290, 330), (290, 396), (346, 434, 416, 452, 480, 452), (612, 452, 684, 368, 684, 224),
     (684, 72, 608, -12, 484, -12), (452, -12, 426, -9, 404, -4), (416, 68), (436, 64, 456, 62, 476, 62),
     (550, 62, 587, 118, 587, 222), (587, 326, 544, 378, 462, 378), (402, 378, 344, 362, 290, 330)),
    ((330, 300), (330, 404), (386, 440, 452, 458, 520, 458), (666, 458, 742, 374, 742, 230),
     (742, 76, 652, -12, 508, -12), (474, -12, 444, -8, 420, -2), (438, 100), (456, 96, 474, 94, 494, 94),
     (562, 94, 593, 138, 593, 226), (593, 310, 558, 352, 488, 352), (436, 352, 384, 336, 330, 300)))


def cyrillic(weight, lean):
    f = Frame(weight, lean)
    take, up, add, draw, k = f.take, f.up, f.add, f.draw, f.narrow
    # Small and capital measures: height, stem, bar and the room left of a stem.
    small = f.x, f.stem, f.bar, take((75, 62)) * (.99 if lean else 1)
    great = 716, f.capital, f.beam, take((84, 73)) * (.98 if lean else 1)

    f.copy('АA ВB ЕE ЅS ІI ЇÏ ЈJ КK МM НH ОO РP СC ТT ХX ЀÈ ЁË')
    f.copy('аa еe оo рp сc уy хx ѕs іi їï јj ѐè ёë ћħ')

    def stems(size, x, *gaps):
        """The left edges of stems, each pair a gap apart, and the width of the letter."""
        s, side = size[1], size[3]
        at = [side + x]
        for gap in gaps:
            at.append(at[-1] + s + gap * k)
        return at, at[-1] + s + side

    def post(size, x):
        return box(x, 0, x + size[1], size[0])

    def tail(size, x):
        """What hangs from the foot at the right of ц and щ, from x on."""
        h, s, b, _ = size
        drop = take((-150, -156)) if h > 600 else take((-128, -134))
        out = take((70, 62)) * k
        return box(x - 20, 0, x + out, b), box(x + out - .92 * s, drop, x + out, b)

    for capital, size in (True, great), (False, small):
        h, s, b, side = size
        gap = take((395, 356) if capital else (268, 236))   # inside п

        def name(c):
            return c if capital else c.lower()

        # Г, Ґ and П hang from a bar.
        at, _ = stems(size, 0)
        reach = side + take((452, 482) if capital else (306, 330)) * k
        width = reach + take((22, 20))
        ghe = box(side, 0, side + s, h), box(side, h - b, reach, h)
        up_turn = box(reach - .86 * s, h - b, reach, h + take((112, 118) if capital else (96, 102)))
        add(name('Ґ'), width, *ghe, up_turn)
        if capital or not lean:
            add(name('Г'), width, *ghe)
            at, w = stems(size, 0, gap)
            add(name('П'), w, *(post(size, x) for x in at), box(at[0], h - b, at[1] + s, h))
        # Ц, Џ, Ш and Щ stand on one.
            at, w = stems(size, 0, gap)
            cup = *(post(size, x) for x in at), box(at[0], 0, at[1] + s, b)
            add(name('Ц'), w + take((40, 36)), *cup, *tail(size, at[1] + s))
            inner = take((272, 236) if capital else (212, 178))
            at, w = stems(size, 0, inner, inner)
            comb = *(post(size, x) for x in at), box(at[0], 0, at[2] + s, b)
            add(name('Ш'), w, *comb)
            add(name('Щ'), w + take((40, 36)), *comb, *tail(size, at[2] + s))
        at, w = stems(size, 0, gap)
        drop = take((-150, -156)) if capital else take((-128, -134))
        middle = (at[0] + at[1] + s) / 2
        add(name('Џ'), w, *(post(size, x) for x in at), box(at[0], 0, at[1] + s, b),
            box(middle - .46 * s, drop, middle + .46 * s, b))

        # The bowl of Ь also serves Б Ъ Ы Љ Њ.
        top = take((432, 446) if capital else (324, 334))
        out = take((520, 578) if capital else (398, 446)) * k
        turn = take((272, 296) if capital else (214, 236)) * k
        side_stroke = take((102, 154) if capital else (98, 143))
        flat = take((71, 100) if capital else (60, 83))

        def bowl(x, right=out):
            """A bowl on a stem at x, and the hole in it."""
            mid = top / 2 + (6 if capital else 4)
            bend = .6
            r, t = x + right, x + right - turn
            outer = p((x, 0), (x, top), (t, top), (t + bend * turn, top, r, top - .42 * (top - mid), r, mid),
                      (r, .42 * mid, t + bend * turn, 0, t, 0))
            i, u = r - side_stroke, x + right - turn - take((8, 14))
            low, high = flat, top - flat
            turn_in = i - u
            hole = p((x + s, low), (u, low), (u + .64 * turn_in, low, i, low + .46 * (mid - low), i, mid),
                     (i, high - .46 * (high - mid), u + .64 * turn_in, high, u, high), (x + s, high))
            return outer, hole

        def soft(c, x, w, *more, right=out):
            outer, hole = bowl(x, right)
            add(name(c), w, cut(outer, hole), box(x, 0, x + s, h), *more)

        end = take((48, 40) if capital else (42, 34))
        soft('Ь', side, side + out + end)
        shoulder = take((150, 158) if capital else (120, 128)) * k
        soft('Ъ', side + shoulder - take((40, 34)), side + shoulder - take((40, 34)) + out + end,
             box(take((20, 16)), h - b, side + shoulder - take((40, 34)) + s, h))
        last = side + out + take((84, 72) if capital else (74, 62))
        soft('Ы', side, last + s + side, post(size, last), right=out - take((10, 14)))
        if capital:
            arm = side + take((456, 494)) * k
            soft('Б', side, side + out + end, box(side, h - b, arm, h))
        else:
            add('б', take((618, 640)) * k, cut(draw(BE), draw(BE_HOLE)))

        # Л and Д. The left leg of Л swings out at the foot.
        def leg(x, top_y=h):
            """The left stroke of Л, with its upper right corner at x."""
            t = .95 * s
            y = take((66, 96) if capital else (58, 82))
            foot = x - t - take((150, 146) if capital else (112, 112)) * k
            return p((x - t, h), (x, h), (x - 6, .56 * h),
                     (x - 14, .16 * h, x - .62 * (x - foot), -8, foot, -8), (foot, -8 + y),
                     (foot + .5 * (x - t - foot), -8 + y, x - t - 10, .2 * h, x - t - 4, .58 * h))

        start = take((18, 14)) * k
        x = start + .95 * s + take((150, 146) if capital else (112, 112)) * k + 0
        right = x + take((262, 232) if capital else (180, 154)) * k
        el = leg(x), box(x - .9 * s, h - b, right + s, h), post(size, right)
        add(name('Л'), right + s + side, *el)
        soft('Љ', right, right + out + end - take((10, 14)), *el, right=out - take((10, 14)))
        at, w = stems(size, 0, gap)
        cross = take((372, 370) if capital else (274, 276))
        bridge = box(at[0], cross - b / 2, at[1] + s, cross + b / 2)
        soft('Њ', at[1], at[1] + out + end - take((10, 14)), post(size, at[0]),
             box(at[0], top - flat, at[1] + s, top), right=out - take((10, 14)))
        if not capital:
            add('н', w, *(post(size, x) for x in at), bridge)
        if capital or not lean:
            foot = take((24, 18)) * k
            a = foot + take((78, 84) if capital else (62, 66)) * k
            t = take((168, 156) if capital else (128, 106)) * k + foot
            stem_at = t + take((392, 420) if capital else (274, 296)) * k
            wide = stem_at + s + take((78, 66) if capital else (66, 54))
            hang = .86 * s
            slope = p((a, 0), (t, h), (t + .9 * s, h), (a + .94 * s, 0))
            add(name('Д'), wide + foot, slope, box(t + 10, h - b, stem_at + s, h), post(size, stem_at),
                box(foot, 0, wide, b), box(foot, drop, foot + hang, b), box(wide - hang, drop, wide, b))

        # The arms of Ж are lighter than those of К, as six strokes meet.
        arms = draw(ZHE if capital else SMALL_ZHE)
        middle = arms.bounds[2] + take((16, 12))
        half = .47 * s
        add(name('Ж'), 2 * middle, box(middle - half, 0, middle + half, h), move(arms, middle), move(arms, middle, 0, -1))
        if not capital:
            add('к', art['k'][0], f.below(up('k'), h))

        # Э mirrors С, with a tongue. Є has the same.
        cee = 'C' if capital else 'c'
        w, g = art[cee][0], up(cee)
        l, r = g.bounds[0], g.bounds[2]
        # The bar covers the outermost points of the curves that it meets, in light and strong.
        mid = take((350 if lean else 362, 364) if capital else (258 if lean else 268, 274))
        tongue = box(l + .6 * s, mid - b / 2, l + (r - l) * take((.74, .76)), mid + b / 2)
        add(name('Є'), w, g, tongue)
        add(name('Э'), w, mirror(g, w), mirror(tongue, w))

        # Ю joins a narrower О to a stem.
        o = 'O' if capital else 'o'
        w, g = art[o][0], up(o)
        squeeze = take((.9, .88) if capital else (.92, .9))
        l, _, r, _ = g.bounds
        at = side + s + take((92, 78) if capital else (74, 70)) * k
        yu = move(g, at - l * squeeze, 0, squeeze)
        add(name('Ю'), at + (r - l) * squeeze + l, post(size, side), box(side, mid - b / 2, at + .5 * s, mid + b / 2), yu)

        # Ф: a stem through a wide ring.
        low, high = (take((62, 58)), take((654, 658))) if capital else (-12, take((542, 552)))
        wide = take((812, 876) if capital else (758, 808)) * k
        edge = take((48, 38) if capital else (44, 36))
        t = take((101, 150) if capital else (98, 140))
        thin = take((70, 96) if capital else (64, 86))
        ring = cut(oval(edge, low, wide - edge, high, .57), oval(edge + t, low + thin, wide - edge - t, high - thin, .57))
        tall = (0, 716) if capital else (-238, take((808, 808)))
        add(name('Ф'), wide, ring, box(wide / 2 - s / 2, tall[0], wide / 2 + s / 2, tall[1]))

        add(name('З'), take((612, 652) if capital else (496, 530)) * k, draw(ZE if capital else SMALL_ZE))
        add(name('Ч'), take((683, 720) if capital else (583, 611)) * k, draw(CHE if capital else SMALL_CHE))

    add('У', take((640, 690)) * k, draw(U))
    w = art['N'][0]
    add('И', w, mirror(up('N'), w))
    w = art['R'][0]
    add('Я', w, mirror(up('R'), w))
    h, s, b, side = small
    add('в', take((554, 588)) * k, cut(cut(draw(VE), draw(VE_HOLES[0])), draw(VE_HOLES[1])))
    add('я', take((540, 588)) * k, cut(draw(YA), draw(YA_HOLE)))
    l, s = side, take((90, 134))
    r = l + take((560, 644)) * k
    m = (l + r) / 2
    top, foot, dip = take((118, 164)) * k, take((40, 60)) * k, take((104, 150))
    add('м', r + l, p((l, 0), (l, h), (l + top, h), (m, dip), (r - top, h), (r, h), (r, 0), (r - s, 0),
                      (r - s, h - take((104, 160))), (m + foot, 0), (m - foot, 0), (l + s, h - take((104, 160))), (l + s, 0)))
    if not lean:
        l, s = side, take((92, 136))
        r = l + take((468, 520))
        rise, flat = take((128, 160)), take((104, 156))
        add('и', r + l, p((l, 0), (l, h), (l + s, h), (l + s, rise), (r - flat, h), (r, h), (r, 0), (r - s, 0),
                          (r - s, h - rise), (l + flat, 0)))
        w = take((484, 520))
        add('т', w, box(take((18, 14)), h - b, w - take((18, 14)), h),
            box(w / 2 - f.stem / 2, 0, w / 2 + f.stem / 2, h))
    else:
        f.copy('иu пn тm')
        def hung(g):
            """g with the tail of ц and щ under its foot."""
            deep = take((-128, -134))
            end = f.right_of(f.below(g, 200), g.bounds[2] - 24)
            top = max((q[-1] for _, q in end.segments if q), key=lambda q: q[1])
            low = max((q[-1] for _, q in end.segments if q), key=lambda q: q[0])
            # The right edge goes on in the line of the foot's end.
            out = top[0] + (low[0] - top[0]) * (top[1] - deep) / (top[1] - low[1])
            return g, p((out - .92 * s, 12), (out - .92 * s, deep), (out, deep), top)

        # Handwriting turns г the other way from s, and lifts the end of д over its bowl.
        w = art['s'][0]
        add('г', w, mirror(up('s'), w))
        w = take((618, 640)) * k
        add('д', w, mirror(cut(draw(BE), draw(BE_HOLE)), w))
        # ш is m turned about, with the foot of u.
        w = art['m'][0]
        g = move(up('m'), w, f.x, -1, -1)
        g = f.footed(g, up('u'))
        add('ш', w, g)
        add('щ', w, *hung(g))
        add('ц', art['u'][0], *hung(up('u')))

    arch = take((762, 812)) * k
    at = take((200, 190)) * k
    top = (box(take((14, 10)), 716 - f.beam, take((520, 560)) * k, 716), box(at, 0, at + f.capital, 716))
    add('Ћ', arch, *top, draw(TSHE))
    add('Ђ', arch, *top, draw(DJE))
    # ђ ends as ŋ does.
    w, g = art['ħ'][0], up('ħ')
    r = g.bounds[2]
    hook = f.below(cut(up('ŋ'), box(-FAR, 0, up('n').bounds[2] - 1.2 * f.stem, FAR)), 200)
    add('ђ', w, cut(g, box(r - 1.2 * f.stem, -FAR, FAR, 198)), hook)

    # Marks sit over the middle of a letter.
    def over(c, base, mark, x=0):
        w = art[base][0]
        g = up(base)
        l, _, r, _ = g.bounds
        add(c, w, g, move(mark, (l + r) / 2 + x))

    high, low = 760, 575
    def draw_mark(c, above):
        """The mark of c, or the breve of Cyrillic, which is lighter in the middle."""
        if c not in 'Ŭŭ':
            return f.mark(c, above)
        return move(draw(BREVE), 0, above - low)

    for c, base, mark in ('Й', 'И', 'Ŭ'), ('Ў', 'У', 'Ŭ'), ('Ѓ', 'Г', 'Ń'), ('Ќ', 'К', 'Ń'), ('Ѝ', 'И', 'Ù'):
        over(c, base, draw_mark(mark, high))
    for c, base, mark in ('й', 'и', 'ŭ'), ('ў', 'у', 'ŭ'), ('ѓ', 'г', 'ń'), ('ќ', 'к', 'ń'), ('ѝ', 'и', 'ù'):
        over(c, base, draw_mark(mark, low))

    # № ₽ ₴
    w, g = art['N'][0], up('N')
    ring = up('º')
    l, b, r, _ = ring.bounds
    x = w + take((34, 22)) - l
    add('№', x + r + take((40, 32)), g, move(ring, x), box(x + l, b - take((130, 150)), x + r, b - take((70, 66))))
    side = take((44, 42))
    pe = move(up('P'), side)
    l, _, r, _ = pe.bounds
    low = take((268, 244))
    add('₽', art['P'][0] + side, pe, box(take((20, 14)), low, l + f.capital, low + f.beam),
        box(take((20, 14)), take((130, 92)), take((400, 430)) * k, take((194, 180))))
    w = art['S'][0] + 40
    body = move(mirror(up('S'), art['S'][0]), 20)
    line = take((56, 72))
    add('₴', w, body, *(box(take((20, 12)), y - line / 2, w - take((20, 12)), y + line / 2) for y in take(((462, 282), (470, 262)))))
