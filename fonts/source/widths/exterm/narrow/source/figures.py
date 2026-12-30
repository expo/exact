"""Small figures. One cut for indices, a second, taller cut for the fractions."""
from pen import Line, box, cut, flip, join, oval, poly, turn
from parts import compose, post, ring, rule, slant

RAISED = "⁰¹²³⁴⁵⁶⁷⁸⁹"
FRACTIONS = {"¼": "14", "½": "12", "¾": "34", "⅓": "13", "⅔": "23",
             "⅛": "18", "⅜": "38", "⅝": "58", "⅞": "78"}


def digits(l, r, low, high, v, h, foot):
    """The 3 has a level head, the 4 is closed and the zero is an oval."""
    m = (l+r)/2
    w, t = r-l, high-low

    def y(fraction):
        return low+t*fraction

    out = {}
    out[0] = ring(l, low, r, high, v, h, .55, .58)
    a = m+v*.25
    one = poly(l, y(.76), a-v*.4, high, a+v/2, high, a+v/2, low,
               a-v/2, low, a-v/2, high-h*1.22, l+v*.53, y(.76)-h*.76)
    out[1] = join(one, box(l, low, r, low+h)) if foot else one
    out[2] = (Line(l, y(.73)).vh(m, high, .73).hv(r, y(.74), .73)
              .c(r, y(.55), r-w*.1, y(.48), l+v*1.46, low+h).h(r).v(low)
              .h(l).v(low+h).c(l+w*.55, y(.48), r-v, y(.57), r-v, y(.73))
              .vh(m, high-h, .75).hv(l+v, y(.73), .75).end())
    neck = l+w*.36
    out[3] = (Line(l, high).h(r-5).v(high-h).to(m+v*.34, y(.63))
              .c(r-22, y(.61), r, y(.51), r, y(.32)).vh(m, low, .74)
              .hv(l, y(.24), .7).h(l+v).vh(m, low+h, .72).hv(r-v, y(.32), .76)
              .vh(m, y(.63)-h, .75).h(neck).v(y(.63)).to(r-v*1.47, high-h).h(l).end())
    a, b = r-v*1.52, y(.2)
    out[4] = cut(poly(l, b, l, b+h, a, high, a+v, high, a+v, b+h, r, b+h, r, b,
                      a+v, b, a+v, low, a, low, a, b),
                 poly(l+v, b+h, a, b+h, a, high-h*1.5))
    out[5] = (Line(l+3, high).h(r-6).v(high-h).h(l+v+3).v(y(.64))
              .c(m-8, y(.66), m, y(.66), m+5, y(.66)).hv(r, y(.33), .73)
              .vh(m, low, .73).hv(l, y(.24), .69).h(l+v)
              .vh(m, low+h, .74).hv(r-v, y(.33), .77).vh(m, y(.66)-h, .76)
              .c(m-20, y(.66)-h, l+v, y(.65)-h, l+v*.65, y(.6)-h).h(l+3).end())
    out[6] = cut(Line(r-15, high).h(m+19).hv(l, y(.51), .73)
                 .v(y(.31)).vh(m, low, .73).hv(r, y(.31), .73)
                 .vh(m+6, y(.61), .73).c(m-19, y(.61), l+v+9, y(.59), l+v, y(.55))
                 .vh(m+18, high-h, .74).h(r-15).end(),
                 oval(l+v, low+h, r-v, y(.61)-h, .74))
    out[7] = poly(l, high, r, high, r, high-h, m, low, m-v*1.11, low,
                  r-v*1.15, high-h, l, high-h)
    a, b = l+6, r-6
    out[8] = cut(Line(m, high).hv(b, y(.77), .72)
        .c(b, y(.66), b-11, y(.59), r-w*.22, y(.54))
        .c(r-14, y(.5), r, y(.42), r, y(.28)).vh(m, low, .72).hv(l, y(.28), .72)
        .c(l, y(.42), l+14, y(.5), l+w*.22, y(.54))
        .c(a+11, y(.59), a, y(.66), a, y(.77)).vh(m, high, .72).end(),
        oval(a+v, y(.54)+h*.47, b-v, high-h, .71),
        oval(l+v, low+h, r-v, y(.54)-h*.47, .74))
    out[9] = turn(out[6], low+high)
    return out


def ordinal_a(f, a, z, v, h):
    """Two storeys at the weight of º. Leave the upper opening clear."""
    p, stem = f.p, z-v
    top = p(590, 595)
    outside = (Line(a+p(28, 35), p(661, 638)).to(a+p(22, 21), p(710, 705))
               .c(178, 717, 210, 720, 249, 720)
               .hv(z, 602, .74, .72).v(404).h(stem).v(p(448, 444))
               .c(stem-25, 415, 267, 400, 222, 400)
               .hv(a, 493, .72).vh(235, top, .72, .74).h(stem).v(604)
               .vh(249, 720-h, .73, .79)
               .c(211, 720-h, 178, p(667, 650), a+p(28, 35), p(661, 638)).end())
    counter = (Line(stem, top-p(46, 55)).h(237)
               .hv(a+v, 496, .76).vh(232, 400+h, .76)
               .c(272, 400+h, stem-20, p(464, 476), stem, p(499, 505)).end())
    return cut(outside, counter)


def draw(f):
    p, put = f.p, f.put
    a, v, h = p(125, 111), p(53, 71), p(49, 63)
    z = 500-a
    for n, path in digits(a, z, 306, 720, v, h, True).items():
        put(RAISED[n], path, 8)
        compose(f, chr(0x2080+n), (RAISED[n], 0, -474))

    put("⁄", slant(93, -72, 407, 778, p(46, 60)), 7)
    l, r = p(13, 6), p(197, 204)
    small = digits(l, r, 422, 778, p(44, 54), p(42, 52), False)
    for digit in "1234578":
        put("part"+digit, small[int(digit)], 6)
    for ch, (upper, lower) in FRACTIONS.items():
        compose(f, ch, "part"+upper, "⁄", ("part"+lower, 500-l-r, -494))

    put("⁻", rule(513, a, z, h), 8)
    put("⁺", join(f.paths["⁻"], post(250, 513+a-250, 513+z-250, v)), 8)
    put("⁽", Line(332, 766).c(272, 671, 185+v, 607, 185+v, 514)
        .c(185+v, 421, 272, 355, 332, 261).h(332-v-7)
        .c(187, 348, 185, 418, 185, 514).c(185, 610, 187, 680, 332-v-7, 766).end(), 8)
    put("⁾", flip(f.paths["⁽"]), 8)
    put("ⁿ", Line(a, 306).v(664).h(a+v).v(620)
        .c(a+v+23, 651, 239, 669, 276, 669).hv(z, 537, .71)
        .v(306).h(z-v).v(534).vh(267, 669-h, .75)
        .c(231, 669-h, a+v+20, 590, a+v, 554).v(306).end(), 8)
    put("º", join(ring(a, 400, z, 720, v, h), rule(288, a, z, h)), 8)
    put("ª", join(ordinal_a(f, a, z, v, h), rule(288, a, z, h)), 8)
