"""Greek. Capitals grow from A, O and U. Lowercase has sloping joins and long returns."""
from pen import Line, box, cut, flip, join, oval, poly
from parts import cup, post, ring, rule, slant

SHARED = dict(zip("ΑΒΕΖΗΙΚΜΝΟΡΤΥΧοκε;·Ω", "ABEZHIKMNOPTYXoĸɛ;·Ω"))


def draw(f):
    capitals(f)
    rounds(f)
    arms(f)
    tails(f)


def capitals(f):
    x, z, v, h, p, put = f.x, f.X, f.v, f.h, f.p, f.put
    s, e = x+v, p(454, 470)
    put("Γ", join(box(x, 0, s, 714), box(x, 714-h, e, 714)))
    put("Π", poly(x, 0, x, 714, z, 714, z, 0, z-v, 0, z-v, 714-h, s, 714-h, s, 0))
    put("Θ", join(f.paths["O"], rule(357, 83, 417, p(57, 79))))
    # The walls of A begin to lean close to the foot.
    a, d, tip = p(39, 23), p(66, 100), p(27, 41)
    put("Λ", Line(a, 0).c(a+8, 297, 115, 528, 250-tip, 714).h(250+tip)
        .c(385, 528, 492-a, 297, 500-a, 0).h(500-a-d)
        .c(487-a-d, 262, p(337, 321), p(487, 449), 250, p(630, 588))
        .c(p(163, 179), p(487, 449), a+d+13, 262, a+d, 0).end())
    a, t, e = p(25, 10), p(33, 49), p(109, 136)
    put("Δ", cut(poly(a, 0, 250-t, 714, 250+t, 714, 500-a, 0),
                 poly(e, h, 500-e, h, 250, p(592, 536))))
    put("Ξ", join(box(x, 714-h, z, 714), rule(364, x+32, z-32, h), box(x-5, 0, z+5, h)))
    for ch, low in (("Σ", 0), ("∑", -96)):
        y = (714+low)/2+16
        d = p(78, 116)
        put(ch, poly(x-6, low, x-6, low+h, p(252, 225), y, x, 714-h, x, 714,
                     z, 714, z, 714-h, x+d, 714-h, p(326, 332), y+11,
                     p(326, 332), y-11, x-6+d, low+h, z+8, low+h, z+8, low))
    a, t, b = p(26, 13), p(58, 79), p(56, 76)
    put("Φ", join(ring(a, 95, 500-a, 619, t, b), post(250, 0, 714, p(59, 84))))
    put("Ψ", join(cup(a+4, 496-a, 221, 714, 423, t, b), post(250, 0, 714, p(59, 84))))
    # A single outline avoids a lump where each foot joins the curve.
    a, u, j, r = f.l, p(139, 120), p(207, 216), f.r
    put("Ω", Line(x-8, 0).h(j).v(p(91, 112))
        .c(a+v+22, 196, a+v, 272, a+v, 389).vh(250, 720-h, .82, .85)
        .hv(r-v, 389, .82, .85).c(r-v, 272, r-v-22, 196, 500-j, p(91, 112))
        .v(0).h(z+8).v(h).h(500-u).c(r-16, 169, r, 260, r, 390)
        .vh(250, 720, .76, .8).hv(a, 390, .76, .8)
        .c(a, 260, a+16, 169, u, h).h(x-8).end())


def rounds(f):
    p, put, v, h, l, r = f.p, f.put, f.v, f.h, f.l, f.r
    x, s = f.x, f.x+v
    # Two distinct turns where alpha's bowl meets the descending diagonal.
    a, m = p(382, 358), p(213, 211)
    put("α", cut(Line(l, 250).vh(m, 506, .74)
        .c(289, 506, 338, 472, a, p(418, 428)).to(a+15, 500, a+15+v, 500)
        .to(a+v-25, 247).c(a+v-43, 110, a+v-16, h-6, 475, h-6)
        .v(-6).c(406, -6, 357, 23, a-17, p(82, 86))
        .c(316, 22, 272, -6, m-4, -6).hv(l, 250, .74).end(),
        Line(l+v, 250).vh(m+6, 506-h, .79)
        .c(290, 506-h, a-13, 390, a-18, 273)
        .c(a-26, 117, 287, h-6, m-1, h-6).hv(l+v, 250, .79).end()))
    hi, lo = p(431, 440), p(374, 361)
    put("β", cut(Line(x, -192).v(516).vh(241, 720, .74)
        .hv(r-28, 562, .72).c(r-28, 482, 393, 430, 342, 408)
        .c(415, 385, r, 334, r, 214).vh(280, -6, .74)
        .c(209, -6, s+29, 25, s, 73).v(-192).end(),
        Line(s, p(152, 174)).v(520).vh(241, 720-h, .78).hv(r-28-v, 553, .77)
        .vh(241, hi, .75).h(p(177, 187)).v(lo).h(259)
        .hv(r-v, 211, .78).vh(270, h-6, .78)
        .c(201, h-6, s+28, 98, s, p(152, 174)).end()))
    # Delta's upper curl flows into the right side of the bowl.
    put("δ", cut(Line(l, 221).vh(225, 445, .75)
        .c(250, 445, 274, 440, 294, 432)
        .c(211, 491, 118, 511, 118, 601).vh(255, 720, .69).hv(417, 592, .72)
        .h(417-v).vh(255, 720-h, .73).hv(118+v, 601, .72)
        .c(118+v, 532, r, 495, r, 230).vh(250, -6, .74).hv(l, 221, .74).end(),
        oval(l+v, h-6, r-v, 445-h, .77)))
    put("θ", join(ring(l+21, -6, r-21, 720, v, h, .68, .79),
                  rule(357, 108, 392, p(56, 76))))
    put("ρ", cut(Line(x, -192).v(246).vh(253, 506, .75).hv(r, 250, .75)
        .vh(269, -6, .745).c(199, -6, s+32, 24, s, 72).v(-192).end(),
        Line(s, p(149, 181)).v(247).vh(253, 506-h, .8).hv(r-v, 250, .8)
        .vh(262, h-6, .8).c(198, h-6, s+30, 96, s, p(149, 181)).end()))
    a, b, m = l, r-33, 228
    put("σ", cut(Line(a, 247).vh(m, 500, .75).h(r+12).v(500-h)
        .h(p(369, 385)).c(b-15, 399, b, 335, b, 247)
        .vh(m, -6, .75).hv(a, 247, .75).end(),
        oval(a+v, h-6, b-v, 500-h, .8)))
    t, d, a = p(57, 78), p(56, 75), p(30, 17)
    put("φ", cut(Line(250-t/2, -192).v(-5).c(89, 1, a, 70, a, 245)
        .c(a, 395, 69, 468, 157, 504).to(181, 504-d)
        .c(119, 420, a+t, 370, a+t, 245)
        .c(a+t, 116, 129, d+7, 250-t/2, d-5).v(352)
        .vh(343, 506, .71).hv(500-a, 262, .76, .79)
        .c(500-a, 70, 407, 1, 250+t/2, -5).v(-192).end(),
        Line(250+t/2, d-5).v(352).vh(343, 506-d, .72)
        .hv(500-a-t, 262, .78, .8)
        .c(500-a-t, 117, 373, d+7, 250+t/2, d-5).end()))
    # Omega inherits w's short central upright, with two curved entrance strokes.
    w = cut(f.paths["w"], box(0, 225, 500, 510))
    a, t = p(33, 24), p(56, 79)
    hook = (Line(a, 202).c(a, 371, 61, 455, 142, 506).to(170, 506-d)
            .c(117, 413, a+t, 336, a+t, 202).end())
    put("ω", join(w, hook, flip(hook), post(250, 190, 326, p(54, 74))))


def arms(f):
    p, put, v, h, x, r, g = f.p, f.put, f.v, f.h, f.x, f.X, f.paths
    w = p(68, 99)
    put("γ", Line(24, 506).h(65)
        .c(164, 506, 207, 368, 256, p(89, 140))
        .to(425-w/2, 500, 425+w/2, 500, 250+v/2, -36)
        .v(-192).h(250-v/2).v(-37)
        .c(173, 322, 120, 506-h, 60, 506-h).h(24).end())
    put("η", join(g["n"], box(r-v, -192, r, 70)))

    def foot(a, z):
        m = (a+z)/2
        return (Line(a, 500).v(p(162, 179)).vh(m, -6, .73)
                .hv(z, p(137, 151), .71).h(z-p(60, 90)).vh(m, h-6, .74)
                .hv(a+v, p(164, 181), .78).v(500).end())

    put("ι", foot(p(147, 128), p(375, 397)))
    put("τ", join(foot(p(199, 177), p(444, 461)), box(x, 500-h, r, 500)))
    a, z, t = p(99, 81), p(339, 321), p(61, 92)
    put("π", join(box(25, 500-h, 475, 500), box(a, 0, a+t, 500),
        Line(z, 500).v(142).vh(465, 0, .74).v(h).hv(z+t, 142, .77).v(500).end()))
    put("λ", join(Line(45, 720).h(90)
        .c(166, 720, 190, 676, 229+w/2, 543).to(413+w/2, 0, 413-w/2, 0, 229-w/2, 523)
        .c(128, 631, 115, 720-h, 88, 720-h).h(45).end(), slant(94, 0, 235, 423, w)))
    a, t = p(43, 26), p(32, 51)
    put("ν", Line(a, 500).c(a+12, 370, a+66, 250, 250-t, 0).h(250+t)
        .c(414, 220, 500-a, 343, 500-a, 500).h(500-a-v-3)
        .c(500-a-v-5, 363, 345, 258, 250, p(90, 123))
        .c(p(138, 156), 300, a+v+14, 400, a+v+3, 500).end())
    put("υ", cup(x, r, -6, 500, 206, v, h))
    put("χ", join(Line(19, 506).h(53).c(134, 506, 170, 442, 208+w/2, 321)
        .to(339+w/2, -8).c(415, -98, 437, -200+h, 464, -200+h).h(484)
        .v(-200).h(451).c(380, -200, 348, -144, 339-w/2, -27)
        .to(208-w/2, 302).c(133, 395, 103, 506-h, 52, 506-h).h(19).end(),
        slant(85, -192, 415, 500, p(66, 92))))
    a = p(30, 17)
    put("ψ", join(cup(a, 500-a, -6, 500, 199, p(58, 78), p(56, 75)),
                  post(250, -192, 500, p(59, 84))))


def tails(f):
    p, put, v, h, l = f.p, f.put, f.v, f.h, f.l
    r, t, b = p(414, 430), p(61, 88), p(57, 77)

    def finish(line):
        return (line.vh(271, 5, .74).h(302).hv(r-t, -66, .71)
                .c(r-t, -96, 318, -127, 274, -146).to(303, -202)
                .c(378, -170, r, -124, r, -62).vh(307, 5+b, .71).h(271)
                .hv(l+v, 228, .78))

    put("ς", finish(Line(f.r-2, p(362, 349))
        .c(f.r-6, 465, 389, 506, 258, 506).hv(l, 252, .75))
        .vh(258, 506-h, .78).c(344, 506-h, 376, 420, f.r-2-v, p(362, 349)).end())
    put("ζ", finish(Line(83, 714).v(714-h).h(p(319, 294))
        .c(144, 525, l, 402, l, 239))
        .c(l+v, 383, 271, 548, p(429, 444), 714-h).v(714).end())
    a, m = l+36, 393
    put("ξ", finish(Line(82, 714).v(714-h).h(188)
        .c(108, 623, a, 584, a, 531).c(a, 469, 115, 423, 179, m+6)
        .c(86, 373, l, 319, l, 224))
        .vh(276, m-b/2, .75).h(380).v(m+b/2).h(266)
        .hv(a+v, 538, .74).vh(312, 714-h, .72).h(410).v(714).end())
