"""One inventory of marks for the composed and decomposed letters."""
from unicodedata import combining, normalize

from pen import Line, bar, box, cut, down, flip, join, poly, shift, turn
from parts import compose, cup, dot, post, ring, rule, size, slant
from latin import horn

ACUTE, GRAVE, CIRC, TILDE, MACRON = "\u0301", "\u0300", "\u0302", "\u0303", "\u0304"
BREVE, DOT, DOTS, HOOK, RING = "\u0306", "\u0307", "\u0308", "\u0309", "\u030a"
DOUBLE, CARON, HORN, BELOW = "\u030b", "\u030c", "\u031b", "\u0323"
COMMA, CEDILLA, OGONEK, TURNED = "\u0326", "\u0327", "\u0328", "\u0312"
ABOVE = [chr(i) for i in range(0x300, 0x329) if combining(chr(i)) >= 230]
UNDER = [chr(i) for i in range(0x300, 0x329) if combining(chr(i)) in (202, 220)]
STEPS = {"side": 270, "third": 166, "quarter": 124}
CLIMB = 214
CROWN = {
    "r": 276, "t": 213, "L": 152, "J": 342, "j": 342, "R": 238, "D": 234,
    "Ơ": 203, "ơ": 203, "Ư": 215, "ư": 193, "г": 269, "Γ": 255, "ι": 201,
    "α": 226, "f": 287, "ɛ": 261, "Ɛ": 261, "ƴ": 201, "Ƴ": 225,
    "Ґ": 177, "ґ": 181, "ď": 193, "б": 221, "Ľ": 159, "ľ": 206,
}
FOOT = {
    "r": 161, "t": 297, "Ơ": 213, "ơ": 213, "Ư": 233, "ư": 210,
    "p": 305, "q": 195, "β": 308, "ρ": 308, "þ": 312, "µ": 320, "η": 192,
    "ɖ": 196, "ƒ": 344, "Ƒ": 327, "ς": 150, "ζ": 150, "ξ": 150,
    "ŋ": 96, "Ŋ": 96, "ђ": 98, "ɣ": 421, "g": 459, "j": 445, "ƴ": 447,
    "y": 446, "ĳ": 72, "χ": 254, "Q": 178,
    **dict.fromkeys("γφψүұџЏф", 110),
    **dict.fromkeys("ҚқҢңҲҳҶҷЦцЩщҖҗ", 216),
}
OGONEKS = {"A": 411, "a": 411, "E": 379, "e": 317, "I": 284, "i": 284, "U": 284, "u": 411}


def form(mark, tag):
    return f"uni{ord(mark):04X}.{tag}"


def draw(f):
    upper(f)
    lower(f)
    special(f)
    letters(f)


def hook(p):
    w, h = p(52, 65), p(49, 60)
    return (Line(165, 761).h(244).hv(340, 692, .72)
            .c(340, 643, 279, 636, 273, 587).h(273-w)
            .c(273-w, 654, 340-w, 659, 340-w, 692)
            .vh(241, 761-h, .66).h(165).end())


def upper(f):
    p, g = f.p, f.paths
    w, h = p(54, 71), p(52, 68)
    breve = cup(123, 377, 587, 736, 713, w, h)
    double = slant(127, 589, 227, 759, p(68, 87))
    comma = size(g[","], 196, 586, 302, 760)
    acute = join(double, shift(double, 151))
    v = p(113, 132)
    shapes = {
        **f.accents[False],
        MACRON: rule(641, 109, 391, h),
        "\u0305": box(0, 608, 500, 608+h),
        BREVE: breve, DOT: dot(250, 654, v, v-2), HOOK: hook(p), DOUBLE: acute,
        CARON: down(f.accents[False][CIRC], 1335),
        "\u030d": post(250, 588, 757, w),
        "\u030e": join(post(179, 588, 757, w), post(321, 588, 757, w)),
        "\u030f": flip(acute),
        "\u0310": join(breve, dot(250, 763, p(87, 100))),
        "\u0311": down(breve, 1323),
        TURNED: turn(comma, 1346), "\u0313": comma, "\u0314": flip(comma),
        "\u0315": shift(comma, 174),
        "\u031a": join(box(245, 738-h, 434, 738), box(434-w, 598, 434, 738)),
    }
    for mark in ABOVE:
        shape = shapes[mark]
        left, y, right, top = shape.bounds
        if y < 581:
            shape = shift(shape, y=581-y)
        f.put(mark, shape, 8)
        # Above capitals allow a clear row even over the squarish corners of O.
        capital = f.accents[True].get(mark, shape)
        if mark == CARON:
            capital = down(f.accents[True][CIRC], 1730)
        a, b, z, t = capital.bounds
        high = max(793, 866-(t-b)/2)
        f.put(form(mark, "cap"), size(capital, a, high, z, min(high+t-b, 955)), 8)
        width = right-left
        mid = 250 if mark not in ("\u0315", "\u031a") else 350
        d = min(width/2, 161, 430-mid)
        f.put(form(mark, "short"), size(shape, mid-d, 592, mid+d, 592+min(137, top-y)), 7)
        for tag, centre, limit in (("side", 115, 93), ("third", 84, 69), ("quarter", 64, 51)):
            d = min(width/2, limit)
            base = max(794, 869-(t-b)/2)
            f.put(form(mark, tag), size(capital, centre-d, base, centre+d, min(base+t-b, 951)), 6)

    for mark in ("\u0305", "\u0315", "\u031a"):
        path = g[form(mark, "cap")]
        a, y, z, t = path.bounds
        f.put(form(mark, "high"), size(path, a, 869, z, min(869+t-y, 956)), 6)
    f.put(HORN, horn(f, 350, 394), 8)
    for c, mark in zip("¨¯´", (DOTS, MACRON, ACUTE)):
        compose(f, c, mark)


def lower(f):
    p, g = f.p, f.paths
    t = p(50, 64)
    tick = slant(192, -229, 298, -77, p(70, 87))
    tack = join(rule(-148, 144, 308, t), post(308, -232, -64, t))
    up = join(rule(-203, 121, 379, t), post(250, -205, -69, t))
    halo = ring(158, -236, 342, -60, p(46, 55), p(44, 54), .59)
    hook = (Line(250-t/2, 3).v(-109).vh(333, -225, .74).h(366)
            .v(-225+t).h(333).hv(250+t/2, -111, .76).v(3).end())
    ogonek = (Line(p(211, 197), 17).c(175, -29, 141, -70, 141, -122)
              .vh(244, -222, .68).c(273, -222, 304, -215, 334, -201)
              .to(322, -201+t).c(303, -211+t, 277, -222+t, 255, -222+t)
              .hv(141+t, -119, .69).c(141+t, -71, 241, -13, p(278, 287), 17).end())
    d = p(104, 122)
    shapes = {
        "\u0316": flip(tick), "\u0317": tick, "\u0318": tack, "\u0319": flip(tack),
        "\u031c": shift(cut(halo, box(255, -250, 400, 0)), 41),
        "\u031d": up, "\u031e": down(up, -296),
        "\u031f": join(rule(-147, 143, 357, t), post(250, -234, -60, t)),
        "\u0320": rule(-147, 120, 380, t), "\u0321": hook, "\u0322": flip(hook),
        BELOW: dot(250, -144, d+4, d),
        "\u0324": join(dot(149, -145, d-10), dot(351, -145, d-10)),
        "\u0325": halo, COMMA: size(g[","], 194, -241, 306, -66),
        CEDILLA: f.cedilla, OGONEK: ogonek,
    }
    for mark in UNDER:
        shape = shapes[mark]
        f.put(mark, shape, 8)
        l, y, r, top = shape.bounds
        a = min((r-l)/2, 97)
        f.put(form(mark, "pair"), size(shape, 126-a, y, 126+a, min(-10, top)), 7)
        # Fit the smaller forms entirely into the free part of the cell.
        width = min(142, r-l)
        f.put(form(mark, "narrow"), size(shape, 250-width/2, -233, 250+width/2,
                                         -233+min(137, top-y)), 7)
        width = min(74, r-l)
        f.put(form(mark, "tail"), size(shape, 250-width/2, -247, 250+width/2,
                                       -247+min(73, top-y)), 6)
        compose(f, form(mark, "left"), (form(mark, "tail"), -209, 0))
    compose(f, "¸", CEDILLA)


def special(f):
    p, g, v = f.p, f.paths, f.v
    # Keep y down to the bottom of its bowl. Turn the full-depth curl
    # back a little sooner to give the dot a space of its own at left.
    z, tip, end = f.X, p(172, 181), p(235, 262)
    t = p(-82, -74)
    tail = (Line(z-v, 40).v(-8).vh(290, -200+f.h, .74, .76)
            .c(p(252, 268), -200+f.h, end+5, t-25, end, t).h(tip)
            .c(tip+8, -158, 226, -200, 290, -200)
            .hv(z, -6, .74, .74).v(40).end())
    f.put("y.return", join(cut(g["y"], box(0, -250, 500, -6)), tail))
    compose(f, "ỵ", "y.return", (BELOW, -165, -44))
    f.put("caron.tick", poly(215, 724, 285, 724, 246, 552, 197, 552)
          if not f.b else poly(202, 724, 299, 724, 246, 552, 180, 552), 8)
    for ch, base, dx, dy in (("ď", "d.short", 194, 0), ("ľ", "l", 155, 0),
                             ("Ľ", "L", 51, 0), ("ť", "t", 117, 13)):
        compose(f, ch, base, ("caron.tick", dx, dy))
    compose(f, "ģ", "g", TURNED)
    # Tonos is narrower and more upright than acute. Capitals carry it on the left.
    w, b = p(60, 79), p(76, 98)
    f.put("΄", poly(213-w/2, 589, 284-b/2, 772, 284+b/2, 772, 213+w/2, 589), 8)
    f.put("tonos.cap", size(g["΄"], 23, 794, p(152, 168), 953), 8)
    d = p(87, 99)
    f.put("΅", join(dot(72, 667, d), dot(428, 667, d),
                    size(g["΄"], 187, 615, 313, 811)), 8)
    for ch, base in zip("ΆΈΉΊΌΎΏ", "AEHIOYΩ"):
        compose(f, ch, base, "tonos.cap")
    for ch, base in zip("άέήίόύώ", "αɛηιoυω"):
        compose(f, ch, base, ("΄", CROWN.get(base, 250)-250, 0))
    compose(f, "ΐ", "ι", ("΅", -17, 0))
    compose(f, "ΰ", "υ", "΅")
    stacks(f)


def stacks(f):
    """Narrow tones sit beside the vowel mark. Wide ones need a second row."""
    p, caps, g = f.p, f.accents[True], f.paths
    for mark in (CIRC, BREVE):
        f.put(form(mark, "vowel"), size(g[mark], 18, 795, 245, 946), 7)
    for mark in (ACUTE, GRAVE, HOOK):
        f.put(form(mark, "tone"), size(g[mark], 335, 795, 486, 955), 7)

    # The dots keep the size and separation of Ü. The roof and the
    # breve are flatter to leave air on either side of the wave.
    half = p(120, 127)
    y = p(782, 781)
    roof = bar(p(45, 55), 250-half, y, 250, p(846, 839), 250+half, y)
    breve = cup(127, 373, 762, 865, 851, p(49, 61), p(45, 55))
    dots = shift(caps[DOTS], y=p(-33, -36))
    for mark, path in ((CIRC, roof), (BREVE, breve), (DOTS, dots)):
        f.put(form(mark, "lower"), path, 7)

    left = p(60, 48)
    acute = poly(p(172, 158), 926, p(216, 219), 897,
                 p(333, 343), 984, p(277, 270), 1010)
    caron = bar(p(50, 62), 250-half, p(988, 984), 250, p(910, 916),
                250+half, p(988, 984))
    tones = {
        TILDE: size(caps[TILDE], left, p(904, 899), 500-left, 1010),
        MACRON: rule(960, 109, 391, p(52, 68)),
        ACUTE: acute, GRAVE: flip(acute), CARON: caron,
    }
    for mark, path in tones.items():
        f.put(form(mark, "upper"), path, 7)


def double(first, second, cap):
    if cap:
        if first == DOTS or second == TILDE:
            return [form(first, "lower"), form(second, "upper")]
        a, b = form(first, "vowel"), form(second, "tone")
        if second == GRAVE:
            return [(a, 237, 0), (b, -317, 0)]
        return [a, b]
    side = 0
    if first == CIRC and second != TILDE:
        side = -1 if second == GRAVE else 1
    return [(form(first, "short"), -28*side, 0), (form(second, "short"), 103*side, CLIMB)]


LATIN = (
    "ĀāĂăĄąĆćĈĉĊċČčĎĒēĔĕĖėĘęĚěĜĝĞğĠġĢĤĥĨĩĪīĬĭĮįİĴĵĶķĹĺĻļŃńŅņŇňŌōŎŏŐőŔŕŖŗŘřŚśŜŝŞşŠšŢţŤ"
    "ŨũŪūŬŭŮůŰűŲųŴŵŶŷŸŹźŻżŽžǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹȘșȚțḾḿṢṣẀẁẂẃẄẅ"
    + "".join(chr(c) for c in range(0x1ea0, 0x1efa) if chr(c) != "ỵ"))
CYRILLIC = "ЀЁЃЇЌЍЎЙӢӮѐёѓїќѝўйӣӯ"
MODELS = dict(zip("ЕГІКеікуΙΥ", "EΓIKeiĸyIY"))


def letters(f):
    g = f.paths
    for ch in LATIN+CYRILLIC+"ΪΫϊϋ":
        base, *marks = normalize("NFD", ch)
        if HORN in marks:
            base = normalize("NFC", base+HORN)
            marks.remove(HORN)
        base = MODELS.get(base, base)
        high = [m for m in marks if m in ABOVE]
        parts = []
        cap = base.isupper() or base in "hkld"
        if len(high) == 2:
            parts.extend(double(*high, cap))
        elif high:
            mark = form(high[0], "cap") if cap else high[0]
            parts.append((mark, CROWN.get(base, 250)-250, 0))
        body = {"i": "ı", "j": "dotlessj"}.get(base, base) if high else base
        for mark in marks:
            if mark in ABOVE:
                continue
            if mark == CEDILLA and base in "GKLNRklnr":
                mark = COMMA
            if mark in (CEDILLA, OGONEK):
                # The attachment crosses the edge of the bowl. Unite that join.
                centre = OGONEKS[base] if mark == OGONEK else FOOT.get(base, 250)
                tail = shift(g[mark], centre-250)
                if base in "AauT":
                    tail = cut(tail, box(0, 0, 500, 50))
                if base == "T":
                    # Start the neck at both edges of the stem. The turn
                    # below it is the same size as on Ş and ţ.
                    p = f.p
                    neck = poly(250-f.v/2, 0, 250+f.v/2, 0, p(268, 270), p(-46, -44),
                                230, -69, p(204, 184), -98)
                    tail = join(tail, neck)
                f.put(ch, join(g[base], tail), 9)
                break
            parts.append((mark, FOOT.get(base, 250)-250, 0))
        else:
            compose(f, ch, body, *parts)
    compose(f, "i.dotbelow", "ı", BELOW)
    f.put("i.ogonek", join(g["ı"], shift(g[OGONEK], OGONEKS["i"]-250)), 9)
