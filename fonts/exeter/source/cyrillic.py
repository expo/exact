"""Cyrillic. Shared brackets, spurs and bowls at cap and text height."""
from drawing import adv, box, cut, ink, join, move, path, put


def small(d, c, width, bottom=0):
    """A capital at text height. Scaling thins it, so its uprights get back the
    full stem, by the horizontal sum of two copies."""
    k = (width - d.s) / (adv(c) - d.cap)
    p = move(ink(c), 0, bottom, k, (512 - bottom) / 696)
    return join(p, move(p, d.s - d.cap * k))


def wider(p, x, by):
    """Stretch the outline at one upright, so that only this stem grows."""
    a, b = box(-300, -300, x, 900), box(x, -300, 1400, 900)
    seam = cut(p, box(-300, -300, x - 1, 900), box(x + 1, -300, 1400, 900))
    return join(cut(p, b), move(cut(p, a), by), move(seam, (1 - x) * by / 2, 0, 1 + by / 2))


def band(p, low, high, by):
    """Thicken the bar between two heights upwards, or downwards."""
    return join(p, move(cut(p, box(-300, high, 1400, 900), box(-300, -300, 1400, low)), 0, by))


def draw(d):
    case(d, True)
    case(d, False)
    rounds(d)
    barred(d)
    if d.italic:
        cursive(d)
    extensions(d)


def case(d, caps):
    f, v = d.f, d.v
    script = d.italic and not caps

    def size(a, b, c, e):
        return v(a, b) if caps else v(c, e)

    def letter(c, width, *parts):
        put(c if caps else c.lower(), width, join(*parts))

    h = 696 if caps else 512
    s = d.cap if caps else d.s
    x = size(103, 94, 88, 79)
    r = adv('H' if caps else 'n') - x - s
    width = x + s + r
    serif = size(77, 68, 64, 57)
    bar = size(49, 61, 44, 56)
    tip = size(28, 37, 26, 35)
    face = f.capfoot if caps else f.foot

    def foot(z, left=serif, right=serif, stem=s):
        return face(z, stem, L=left, R=right)

    def top(z, left=serif, right=serif, stem=s):
        return move(foot(z, left, right, stem), 0, h, 1, -1)

    def post(z, stem=s):
        return join(foot(z, stem=stem), top(z, stem=stem), box(z, 66, z + stem, h - 66))

    def roof(end):
        reach = size(149, 161, 128, 138)
        return path((x, h), (end - 18, h), (end, h - reach), (end - tip, h - reach - 5),
                    (end - tip - 28, h - bar - 23, end - 93, h - bar, end - 185, h - bar),
                    (x, h - bar))

    if not script:
        letter('П', width, top(x, right=0), top(r, left=0), foot(x), foot(r),
               box(x, 67, x + s, h), box(r, 67, r + s, h), box(x, h - bar, r + s, h))
        fall = size(78, 85, 68, 69)
        stroke = size(94, 132, 83, 117)
        letter('И', width, post(x), post(r),
               path((x + s - 9, fall), (r + 9, h - fall - stroke),
                    (r + 9, h - fall), (x + s - 9, fall + stroke)))
    if not caps:
        letter('Н', width, post(x), post(r), box(x + 12, 260 - bar / 2, r + 12, 260 + bar / 2))
        put('м', v(757, 854), small(d, 'M', v(757, 854)))
        if not script:
            put('т', v(511, 560), band(small(d, 'T', v(511, 560)), 380, 560, v(-8, -11)))
            put('к', adv('ĸ'), join(cut(ink('ĸ'), box(-10, 355, x + s + 17, 555)),
                                   top(x), box(x, 125, x + s, 455)))
        else:
            d.same['к'] = 'ĸ'

    gw = size(582, 619, 457, 498)
    base = join(top(x, right=0), foot(x, right=serif + 20), box(x, 68, x + s, h))
    if not script:
        letter('Г', gw, base, roof(gw - 21))
    e = gw - 33
    letter('Ґ', gw, base, path((x, h - bar), (x, h), (e - 146, h),
                               (e - 62, h, e - 53, h + 15, e - tip, h + 102),
                               (e + 3, h + 98), (e, h - bar)))
    letter('Ғ', gw + 20, move(join(base, roof(gw - 21),
                                   box(size(-2, -6, 4, 2), h / 2, gw * .67, h / 2 + bar)), 20))

    # Leave only the two branches of K, with a little overlap at the fork.
    k = 'K' if caps else 'ĸ'
    a = edges(ink(k), 160 if caps else 135, 0)[1]
    wing = cut(ink(k), box(-90, -40, a - 6, h + 45),
               box(-40, h - 145, a + serif + 5, h + 32),
               box(-40, -28, a + serif + 4, 135))
    stem = s - v(3, 9)
    factor = size(.91, .93, .94, .96)
    z = (adv(k) - a) * factor
    w = z * 2 + stem
    wing = move(wing, z + stem - a * factor, 0, factor)
    letter('Ж', w, post(z, stem), wing, move(wing, w, 0, -1, 1))

    # The outer uprights share a thin floor. The central upright of Ш has no foot.
    step = size(358, 388, 274, 307)
    if not script:
        for count in (2, 3):
            edge = r if count == 2 else x + step * 2
            shaft = s if count == 2 else s - v(3, 7)
            posts = [join(top(i, stem=shaft), box(i, 0, i + shaft, h - 66))
                     for i in ([x, r] if count == 2 else [x, x + step, edge])]
            floor = join(*posts, foot(x, right=0, stem=shaft), foot(edge, left=0, stem=shaft),
                         box(x, 0, edge + shaft, bar))
            w = edge + shaft + x
            if count == 3:
                letter('Ш', w, floor)
            else:
                letter('Џ', w, floor, center_tail(d, w / 2, caps))
            letter('Ц' if count == 2 else 'Щ', w + 15, floor, spur(d, w - 15, caps))

    # The weight of Л is carried by the right post. The left hairline
    # descends in a long arc until it can turn over a rounded terminal.
    end = r + size(11, 18, 10, 13)
    z = size(215, 224, 174, 181)
    thin = size(55, 73, 49, 63)
    link = join(box(z - 4, h - bar, end + s, h), top(end, left=0), box(end, 0, end + s, h))
    depth = size(253, 278, 205, 216)
    start = [(z, h - 123), (z, h - 57, z - 11, h - 41, z - 68, h - tip),
             (z - 68, h), (z + thin, h), (z + thin, h - 100)]
    b = v(94, 116)
    roll = path(*start, (z + thin - 8, depth, z + thin - 41, -12, b, -12),
                (42, -12, 15, 10, 15, v(48, 67)),
                (15, v(76, 110), 37, v(100, 135), v(66, 82), v(100, 135)),
                (v(97, 120), v(100, 135), v(109, 127), v(68, 93), v(125, 146), v(68, 93)),
                (z - 12, v(68, 93), z - 7, depth, z, h - 123))
    letter('Л', end + s + x, link, foot(end), roll)
    if not script:
        w = end + s + x + 15
        flap = spur(d, w - 15, caps)
        letter('Д', w, link, box(52, 0, w - 52, bar), flap, move(flap, w, 0, -1, 1),
               path(*start, (z + thin - 12, depth, z, 130, 144, 18),
                    (67, 18), (z - 50, 145, z - 13, depth, z, h - 123)))

    high = size(377, 391, 284, 296)
    sw = size(114, 166, 101, 145)
    reach = size(465, 521, 374, 437)

    def bowl(z):
        l, e = z + s, z + reach
        y = high / 2
        a = l + size(79, 79, 58, 58)
        return cut(path((l - 18, high), (a, high), round_to(a, high, e, y + 9),
                        (e, y + 9 - (y + 9) * .57, a + (e - a) * .57, 0, a, 0), (l - 18, 0)),
                   path((l, high - bar), (l, bar + 4),
                        (l + 14, bar, l + 34, bar - 2, l + 50, bar - 2),
                        round_to(l + 50, bar - 2, e - sw, y - 5),
                        (e - sw, y - 5 + (high - bar - y + 5) * .57,
                         l + 48 + (e - sw - l - 48) * .57, high - bar, l + 48, high - bar)))

    bw = x + reach + size(46, 39, 38, 31)
    left = join(top(x), box(x, 0, x + s, h - 75), foot(x, right=0))
    if script:
        left = join(f.entry(x), box(x, 0, x + s, h - 75))
    letter('Ь', bw, left, bowl(x))
    if caps:
        letter('Б', bw + 14, top(x, right=0), box(x, 0, x + s, h),
               foot(x, right=0), roof(bw - 45), bowl(x))
    add = size(142, 153, 116, 132)
    z = x + add
    letter('Ъ', bw + add, bowl(z), box(z, 0, z + s, h), top(z, left=0), foot(z, right=0),
           path((18, h - 145), (37, h), (z + 12, h), (z + 12, h - bar), (z - 62, h - bar),
                (92, h - bar, 76, h - 84, 18 + tip, h - 150)))
    y = bw + x - 14
    last = ink('ı') if script else post(y)
    if script:
        last = move(last, y - (f.A + 11))
    letter('Ы', y + s + x, left, bowl(x), last)
    letter('Љ', end + bw - x, link, roll, foot(end, right=0), bowl(end))
    letter('Њ', r + bw - x, post(x), top(r), box(r, 0, r + s, h - 74),
           foot(r, right=0), box(x + 32, high - bar, r + 16, high), bowl(r))

    if not caps:
        mid = high - bar
        e = x + reach - 35
        letter('В', bw, top(x, right=0), box(x, 0, x + s, h), foot(x, right=0), bowl(x),
               cut(path((x + s - 12, h), (x + s + 63, h),
                        (e - 79, h, e, 473, e, 404), (e, 312, e - 95, mid, x + s + 52, mid),
                        (x + s - 12, mid)),
                   path((x + s, h - bar), (x + s, high), (x + s + 42, high),
                        (e - sw - 49, high, e - sw, 321, e - sw, 392),
                        (e - sw, 445, e - sw - 49, h - bar, x + s + 42, h - bar))))

    mid = size(289, 286, 211, 207)
    center = (r + x + s) / 2
    letter('Ч', width, top(x), post(r),
           path((x, h - 74), (x + s, h - 74), (x + s, mid + 149),
                (x + s, mid + 75, x + s + 47, mid + bar + 5, center, mid + bar + 5),
                (r - 63, mid + bar + 5, r - 22, mid + bar + 25, r + 12, mid + bar + 53),
                (r + 12, mid + bar - 5), (r - 41, mid + 13, r - 96, mid, center - 40, mid),
                (x + 65, mid, x, mid + 59, x, mid + 158)))

    o = 'O' if caps else 'o'
    dx = x + s + size(67, 70, 51, 55)
    letter('Ю', adv(o) * .962 + dx, post(x), move(ink(o), dx, 0, .962),
           box(x + 48, (h - bar) / 2, dx + 92, (h + bar) / 2))
    if caps:
        put('Я', adv('R'), move(ink('R'), adv('R'), 0, -1, 1))
    else:
        k = (width - v(9, 11)) / adv('R')
        p = band(move(ink('R'), 0, 0, k, h / 696), 380, 560, v(-8, -11))
        p = band(p, v(250, 247), 330, v(8, 10))
        middle = sum(edges(p, 130, 0)) / 2
        put('я', width, move(wider(p, middle, s - d.cap * k), width, 0, -1, 1))

    z = size(344, 363, 287, 308)
    w = 2 * z + s
    t, b = (612, 84) if caps else (524, -12)
    a = size(44, 38, 37, 30)
    i = a + size(113, 158, 99, 141)
    y = (t + b) / 2
    leaf = cut(path((z + 16, t), (z, t), (a + 116, t, a, y + 146, a, y - 12),
                    (a, b + 103, a + 100, b, z, b), (z + 16, b)),
               path((z, t - bar), (i + 59, t - bar, i, y + 109, i, y + 21),
                    (i, y - 99, i + 54, b + bar, z, b + bar)))
    if caps:
        center = post(z)
    elif script:
        center = f.tall(z, -220)
    else:
        center = join(f.head(z, s, 746), box(z, -163, z + s, 646), f.foot(z, y=-220))
    letter('Ф', w, center, leaf, move(leaf, w, t + b, -1, -1))


def round_to(x, y, r, middle, k=.57):
    """A quarter of a bowl, from its flat start to its upright side."""
    return (x + (r - x) * k, y, r, middle + (y - middle) * k, r, middle)


def center_tail(d, x, caps):
    a, b = d.v(43, 62), d.v(23, 34)
    depth = -157 if caps else -136
    return path((x - a, 22), (x + a, 22), (x + b, depth), (x - b, depth))


def spur(d, end, caps):
    depth = -154 if caps else -137
    bar = d.v(49, 61) if caps else d.v(44, 56)
    e = d.v(36, 47)
    return path((end - 166, 0), (end - 166, bar), (end, bar),
                (end - 10, depth), (end - e - 10, depth),
                (end - e - 27, -26, end - 60, 0, end - 166, 0))


def edges(p, y, n=-1):
    """Both sides of the last stroke at one height, or of another one."""
    row = cut(p, box(-900, y + .5, 2500, 1400), box(-900, -900, 2500, y - .5))
    left, _, right, _ = sorted(c.bounds for c in row.contours)[n]
    return left, right


def grown(d, p, end, caps):
    """End the leg of K or x in a descender. The leg keeps its direction down
    to the line, and the foot leaves it there without a step."""
    y = 116 if caps else 104
    (l, r), (l2, r2) = edges(p, y), edges(p, y + 24)
    a, b = (l - l2) / 24, (r - r2) / 24
    depth = -154 if caps else -137
    bar = d.v(49, 61) if caps else d.v(44, 56)
    e = d.v(36, 47)
    z = l + a * y
    foot = path((l - 16 * a + 9, y + 16), (r - 16 * b - 9, y + 16), (r, y),
                (r + b * (y - bar) * .6, bar + (y - bar) * .4,
                 r + b * (y - bar) + 4, bar, r + b * (y - bar) + 24, bar),
                (end, bar), (end - 10, depth), (end - e - 10, depth),
                (end - e - 27, -26, end - 60, 0, max(z + 12, end - 150), 0), (z, 0), (l, y))
    return join(cut(p, path((l - 1, y), (z - 40, -60), (end + 300, -60), (end + 300, y))), foot)


def rounds(d):
    f, v = d.f, d.v
    w = adv('o')
    left = v(39, 34)
    y = v(615, 601)
    # The inner edge of the ascending stroke merges into the top of o.
    cap = path((left, 235), (left, 532, w * .27, 650, w * .55, 687),
               (w - 135, 716, w - 112, 706, w - 68, 770), (w - 37, 760),
               (w - 69, 643, w - 88, y + 28, w * .56, y),
               (w * .34, y - 24, left + v(53, 65), 528, left + v(53, 65), 290))
    put('б', w, join(move(ink('o'), 0, 0, 1, .985), cap))

    for c, b, o, h, bar in [('Є', 'Э', 'C', 356, v(48, 61)), ('є', 'э', 'c', 255, v(43, 55))]:
        w = adv(o)
        r = w * .712
        t, e = h + bar / 2, h - bar / 2
        tip = v(25, 33)
        cross = path((74, t), (r - 108, t), (r - 50, t, r - 36, t + 8, r - tip, t + 45),
                     (r, t + 45), (r, e - 45), (r - tip, e - 45),
                     (r - 36, e - 8, r - 50, e, r - 108, e), (74, e))
        put(c, w, join(ink(o), cross))
        put(b, w, move(ink(c), w, 0, -1, 1))

    w = v(677, 734)
    knee = (v(368, 404), v(298, 353))
    fork = (v(313, 337), v(191, 208))
    low = (v(383, 429), v(191, 208))
    put('У', w, path(
        *f.wing(v(300, 353), (v(221, 287), 572), knee, f.CTOP, **f.CAPW),
        knee, *f.gniw(w - v(243, 251), (w - 119, 578), knee, f.CTOP, **f.CAPW),
        *f.wing(w - 9, (w - v(66, 51), 573), low, f.CTOP, **f.CAPW), low,
        (v(303, 336), 48, v(228, 259), -14, v(133, 142), -14),
        (72, -14, 38, 14, 38, v(55, 69)),
        (38, v(86, 118), 63, v(108, 142), v(95, 108), v(108, 142)),
        (v(129, 155), v(108, 142), v(142, 167), v(58, 84), v(185, 205), v(58, 84)),
        (231, v(58, 84), 265, 105, *fork),
        *f.gniw(9, (v(106, 100), 572), fork, f.CTOP, **f.CAPW)))

    # Flat cuts on the left of both bowls distinguish ze from the figure three.
    w = v(586, 636)
    t = v(27, 36)
    z = path((47, 526), (66, 668), (126, 695, 193, 710, w * .47, 710),
             (w - 162, 710, w - 74, 649, w - 74, 551),
             (w - 74, 451, w - 142, 397, w - 246, 368),
             (w - 110, 354, w - 41, 292, w - 41, 201),
             (w - 41, 73, w - 174, -14, w * .43, -14),
             (145, -14, 74, 6, 34, 52), (42, 182), (42 + t, 186),
             (99, 90, 168, v(34, 46), 267, v(34, 46)),
             (364, v(34, 46), v(428, 425), 90, v(428, 425), 181),
             (v(428, 425), 283, 347, v(337, 331), 218, v(337, 331)),
             (159, v(337, 331)), (159, v(386, 392)), (202, v(386, 392)),
             (318, v(386, 392), 399, 445, 399, 540),
             (399, 621, 344, v(663, 650), 261, v(663, 650)),
             (184, v(663, 650), 112, 622, 47 + t, 520))
    put('З', w, z)
    put('з', w * .827, move(z, 0, 0, .827, .739))


def tail(d, x, s):
    v = d.v
    return path((x, 121), (x, -14), (x, -122, x - 28, -185, x - 94, -185),
                (x - 133, -185, x - 124, v(-125, -110), x - 178, v(-125, -110)),
                (x - 209, v(-125, -110), x - 230, -146, x - 230, -172),
                (x - 230, -211, x - 184, -238, x - 124, -238),
                (x + 11, -238, x + s, -152, x + s, -12), (x + s, 121))


def barred(d):
    f, v = d.f, d.v
    x = v(188, 179)
    r = x + d.cap + v(271, 268)
    w = r + d.cap + v(98, 90)
    e = w - 166
    y = v(648, 636)
    top = path((17, 547), (35, 696), (e - 17, 696), (e, 547), (e - 31, 541),
               (e - 58, 625, e - 95, y, e - 180, y), (191, y),
               (109, y, 78, 626, 48, 541))
    arm = move(f.arch(x + d.cap, r + d.s), 0, -22)
    base = join(top, box(x, 65, x + d.cap, 659), f.capfoot(x), arm)
    put('Ћ', w, join(base, f.capfoot(r, d.s)))
    put('Ђ', w, join(base, tail(d, r, d.s)))
    d.same['ћ'] = 'ħ'
    x = (f.R - d.s + v(12, 17)) if d.italic else v(400, 424)
    put('ђ', adv('ħ'), join(cut(ink('ħ'), box(x - 68, -40, x + d.s + 116, 131)),
                           box(x, 45, x + d.s, 171), tail(d, x, d.s)))


def cursive(d):
    f, v, s = d.f, d.v, d.s
    put('д', adv('q'), join(cut(ink('q'), box(0, -275, 700, -15)), tail(d, f.sa + 4, s)))
    w = v(463, 526)
    put('г', w, path((55, 386), (87, 479, 174, 524, w - 178, 524),
                     (w - 97, 524, w - 57, 481, w - 57, 419),
                     (w - 57, 285, v(130, 169), 229, v(130, 169), v(106, 116)),
                     (v(130, 169), 69, v(154, 189), v(39, 49), v(212, 240), v(39, 49)),
                     (w - 175, v(39, 49), w - 101, 81, w - 61, 146),
                     (w - 38, 133), (w - 78, 32, w - 172, -12, 183, -12),
                     (88, -12, 36, 30, 36, 105),
                     (36, 256, w - v(150, 191), 313, w - v(150, 191), v(415, 396)),
                     (w - v(150, 191), 456, w - 198, v(477, 467), w - 238, v(477, 467)),
                     (167, v(477, 467), 112, 426, 77, 371)))

    x, r = f.A + 8, f.R + 8
    step = f.middle - f.Z
    end = r + step
    arch = move(f.arch(f.Z, f.middle), x + f.middle, 512, -1, -1)
    middle = x + step
    third = move(f.arch(f.Z, f.R), x + f.R + step, 512, -1, -1)
    put('ш', adv('u') + step, join(f.entry(x), arch, box(middle, 134, middle + s, 512), third,
                                  box(end - s, 143, end, 512), f.leave(end - s)))
    for c, base in [('ц', 'u'), ('щ', 'ш')]:
        w = adv(base)
        a = w - v(84, 78)
        put(c, w + 23, join(ink(base),
                            path((a - 19, 4), (a + v(101, 93), v(70, 74)),
                                 (a + v(101, 95), -38, a + 50, -119, a - 47, -166),
                                 (a - 66, -146), (a - 7, -92, a + 3, -42, a - 19, 4))))
    # The first turn runs on level to the middle, where the descender leaves it.
    b, z, low = v(23, 34), (x + r) / 2, x + s + v(40, 26)
    y = v(44, 75)     # the underside of the rising stroke there
    put('џ', adv('u'), join(ink('u'), path((low, 12), (z + b + 4, y + v(16, 20)), (z + b + 4, y),
                                           (z + b + 2, y - 40, z + b, -50, z + b, -137), (z - b, -137),
                                           (z - b, -46, z - b - 12, -12, z - b - 32, -12), (low, -12))))


def extensions(d):
    f, v = d.f, d.v
    for c, b in zip('ҖҗҚқҢңҲҳҶҷ', 'ЖжKĸHнXxЧч'):
        if c == 'қ' and not d.italic:
            b = 'к'
        w = adv(b)
        if b in 'ЖжKкĸ' or d.italic and b == 'x':
            put(c, w + 21, grown(d, ink(b), w - 3, c.isupper()))
        else:
            put(c, w + 21, join(ink(b), spur(d, w - 3, c.isupper())))

    for c, b, y, bar in [('Ө', 'O', 350, v(49, 61)), ('ө', 'o', 256, v(44, 56))]:
        w = adv(b)
        put(c, w, join(ink(b), box(91, y - bar / 2, w - 91, y + bar / 2)))
    for c, b, y, bar in [('Ү', 'Ұ', 221, v(49, 62)), ('ү', 'ұ', 43, v(43, 56))]:
        w = adv('Y')
        base = ink('Y')
        if c == 'ү':
            w = adv('v') + v(34, 37)
            base = put(c, w, small(d, 'Y', w, -220))
        put(b, w, join(base, box(w * .22, y - bar / 2, w * .78, y + bar / 2)))

    x = v(103, 94)
    r = adv('H') - x - d.cap
    put('Һ', adv('H'), join(f.post(x), f.arch(x + d.cap, r + d.s), f.capfoot(r, d.s)))
