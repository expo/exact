"""Extended Latin letters, with the hooks, returns and bowls of Narrow."""
from pen import Line, bar, box, cut, flip, join, poly, turn
from parts import bowl, compose, cup, dot, post, ring, rule, size

SHARED = {"Ð": "Đ", "Ɖ": "Đ"}


def draw(f):
    p, v, h, x, r, l, put = f.p, f.v, f.h, f.x, f.X, f.l, f.put
    g = f.paths
    s = x+v
    w = p(54, 70)
    put("ı", f.dotless)
    put("dotlessj", cut(g["j"], box(0, 540, 500, 800)))
    put("ĸ", f.kay(500, p(255, 256), 500))
    put("Đ", join(g["D"], rule(360, 2, 254, w)))
    put("đ", join(g["d"], rule(610, 246, 499, w)))
    put("Ħ", join(g["H"], rule(550, 5, 495, w)))
    put("ħ", join(g["h"], rule(610, 1, 254, w)))
    put("Ŧ", join(g["T"], rule(366, 106, 394, w)))
    put("ŧ", join(g["t"], rule(272, 50, 361, w)))
    for ch, base, a, z in (("Ł", "L", 0, 253), ("ł", "l", 105, 395)):
        put(ch, join(g[base], poly(a, 268, z, 447, z, 447+p(69, 94), a, 268+p(69, 94))))
    put("Þ", join(box(x, 0, s, 714), bowl(s-10, 264, f.r, 169, 566, v, h)))
    put("þ", join(g["b"], box(x, -192, s, 100)))
    put("Ɔ", flip(g["C"]))
    put("ɔ", flip(g["c"]))
    put("ə", turn(g["e"], 500))
    put("Ə", cut(Line(l, 389).h(f.r-v).c(f.r-v, 594, 365, 720-h, 240, 720-h)
        .c(158, 720-h, 124, 626, l+v+6, 548).h(l+6)
        .c(l+12, 664, 105, 720, 240, 720).hv(f.r, 357, .76, .80)
        .vh(250, -6, .76, .8).hv(l, 216, .74, .76).end(),
        Line(l+v, 389-h).h(f.r-v).vh(250, h-6, .8, .82)
        .hv(l+v, 221, .78, .78).end()))
    for ch, top, mid, reach in (("Ɛ", 720, 383, 162), ("ɛ", 506, 256, 127)):
        # A longer lower lip, the centre arm flat like the cross stroke of e.
        a, b, e = l+19, f.r-8, l+2
        t = p(58, 79) if ch == "ɛ" else h
        hi, lo = mid+t/2, mid-t/2
        put(ch, Line(b, top-reach).c(b-5, top-43, 381, top, 256, top)
            .hv(a, (top+mid)/2, .72, .69)
            .c(a, mid+66, a+26, mid+20, a+91, mid+4)
            .c(e+40, mid-12, e, mid-58, e, mid*.53)
            .vh(252, -6, .73, .72).c(386, -6, f.r-5, 40, f.r-2, reach-5)
            .h(f.r-2-v).c(f.r-v-6, t+22, 330, t-6, 252, t-6)
            .hv(e+v, (lo+t-6)/2, .77, .72).vh(254, lo, .76, .72)
            .h(338).v(hi).h(258).hv(a+v, (hi+top-t)/2, .76, .72)
            .vh(256, top-t, .77, .72)
            .c(336, top-t, b-v-6, top-t-26, b-v, top-reach).end())
    # Eth and the partial derivative share a lower loop. Their ascenders part company.
    high = p(454, 467)
    loop = ring(l, -6, f.r, high, v, h)
    eth = (Line(142, 667).to(158, 726).c(349, 679, f.r, 529, f.r, 232)
           .h(f.r-v).c(f.r-v, 475, 302, 617, 142, 667).end())
    put("ð", join(loop, eth, bar(p(51, 66), 159, 538, 405, 699)))
    put("∂", join(loop, Line(76, 660).c(116, 696, 167, 720, 244, 720)
        .hv(f.r, 380, .77, .78).v((high-6)/2).h(f.r-v).v(380)
        .vh(244, 720-h, .8, .8).c(192, 720-h, 154, 720-h-14, 110, 660-h).end()))
    # Narrow the two letters of IJ separately, keeping their stems full.
    t, b = p(56, 75), p(55, 70)
    a, z = 126, 397
    put("Ĳ", join(post(a, 0, 714, t), box(22, 714-b, 230, 714), box(22, 0, 230, b),
        Line(285, 714).h(z+t/2).v(175).vh(278, -6, .75, .74).h(262)
        .v(b-6).h(276).hv(z-t/2, 175, .77, .78).v(714-b).h(285).end()))
    put("ĳ", join(post(a, 0, 500, t), box(34, 500-b, a, 500), box(19, 0, 233, b),
        dot(a, 656, p(102, 123), p(112, 129)), dot(z, 656, p(102, 123), p(112, 129)),
        Line(273, 500).h(z+t/2).v(-36).vh(284, -200, .72).hv(144, -77, .72)
        .h(144+t).vh(284, b-200, .76).hv(z-t/2, -36, .76).v(500-b).h(273).end()))
    compose(f, "Ŀ", "L", ("·", 96, 41))
    compose(f, "ŀ", "l", ("·", 161, 41))
    narrow_forms(f)
    tail = (Line(r, 40).v(-14).vh(255, -200, .74).h(161).v(-200+h)
            .h(255).hv(r-v, -14, .78).v(40).end())
    put("ŋ", join(g["n"], tail))
    put("Ŋ", join(poly(x, 0, x, 714, s+p(4, 0), 714, r-v, p(129, 188), r-v, 714,
             r, 714, r, 0, r-v, 0, s, p(585, 526), s, 0), tail))
    put("ſ", cut(g["f"], box(p(172, 154)+v, 325, 500, 455)))
    put("ẞ", Line(x, 0).v(493).vh(238, 714, .74).h(362)
        .c(440, 714, 455, 661, 420, 606).to(285, 416)
        .c(393, 401, f.r, 358, f.r, 210).vh(253, -6, .74)
        .h(p(184, 190)).v(h-6).h(253).hv(f.r-v, 207, .78)
        .vh(243, 366, .76).h(211).v(416).to(p(368, 341), 714-h)
        .h(238).hv(s, 489, .78).v(0).end())
    hooks(f)
    horns(f)


def narrow_forms(f):
    """Narrow the counters for ŉ and ď, keeping the uprights close to full weight."""
    p, h = f.p, f.h
    v = p(62, 91)
    a, z = p(134, 143), p(458, 464)
    s = a+v
    f.put("n.apostrophe", Line(a, 0).v(500).h(s).v(p(436, 430))
          .c(s+31, 480, 261, 506, 323, 506)
          .hv(z, p(314, 280), .72, .70).v(0).h(z-v).v(p(312, 276))
          .vh(312, 506-h, .74, .70)
          .c(263, 506-h, s+p(28, 17), p(410, 385), s, p(356, 317)).v(0).end())
    compose(f, "ŉ", "n.apostrophe", ("’", -169, 0))

    a, z, v = p(26, 17), p(347, 337), p(60, 88)
    s = z-v
    outside = (Line(z, 0).v(714).h(s).v(p(440, 434))
               .c(s-27, 480, 223, 506, 158, 506)
               .hv(a, 250, .74, .75).vh(158, -6, .74, .75)
               .c(223, -6, s-27, 24, s, p(60, 66)).v(0).end())
    inside = (Line(s, p(362, 330)).c(s-p(28, 18), p(413, 389), 220, 506-h, 165, 506-h)
              .hv(a+v, 250, .80).vh(165, h-6, .80)
              .c(220, h-6, s-p(28, 18), p(87, 111), s, p(138, 170)).end())
    f.put("d.short", cut(outside, inside))


def hooks(f):
    p, g, v, h, put = f.p, f.paths, f.v, f.h, f.put
    x, r, l = f.x, f.X, f.l
    # Hooked capitals leave room for a short outside curl.
    a, e = p(128, 137), p(17, 7)
    fly = (Line(a+v, 714).h(a).hv(e, 545, .78)
           .h(e+p(55, 78)).vh(a+8, 714-h, .79).h(a+v).end())
    for ch, base in (("Ɓ", "B"), ("Ɗ", "D"), ("Ƙ", "K")):
        body = size(g[base], a, 0, p(466, 480), 714)
        stem = v if ch == "Ƙ" else p(58, 84)
        put(ch, join(fly, body, box(a, 0, a+stem, 714)))
    head = (Line(x, 502).v(556).vh(229, 720, .74)
            .c(287, 720, 329, 696, 355, 641).to(p(306, 288), p(609, 601))
            .c(270, 720-h-9, 254, 720-h, 227, 720-h)
            .hv(x+v, 548, .77).v(502).end())
    for ch, base in (("ɓ", "b"), ("ƙ", "k")):
        put(ch, join(cut(g[base], box(0, 523, 500, 800)), head))
    z = p(374, 386)
    put("ɗ", join(cut(size(g["d"], l-12, -6, z, 714), box(0, 520, 500, 800)),
        Line(z-v, 0).v(547).vh(464, 720, .74).h(494).v(720-h).h(469)
        .hv(z, 550, .78).v(0).end()))
    inside = r-22-v*(r-22-l+8)/(f.r-x)
    put("ɖ", join(size(g["d"], l-8, -6, r-22, 714),
        Line(inside, 110).v(-52).vh(477, -200, .72).h(500).v(-200+h).h(470)
        .hv(r-22, -48, .74).v(110).end()))
    a = p(120, 105)
    put("Ƒ", join(Line(10, -200).h(44).hv(a+v, -46, .74).v(714-h)
        .h(474).v(714).h(a).v(-45)
        .vh(42, -200+h, .74).h(10).end(), rule(385, a, 422, h)))
    integral = (Line(36, -200).h(70).c(170, -200, 222, -142, 237, -22)
        .to(316, 534).c(329, 634, 364, 720-h, 424, 720-h).h(466)
        .v(720).h(424).c(315, 720, 267, 673, 316-v, 550)
        .to(237-v, -5).c(222-v, -113, 128, -200+h, 70, -200+h).h(36).end())
    put("ƒ", join(integral, rule(362, 64, 418, h)))
    put("∫", size(integral, 60, -183, 440, 829))
    # The arm of Y lifts off horizontally.
    a, w = p(39, 20), v+2
    put("Ƴ", Line(a, 714).h(a+w).c(a+w+6, 598, 157, 531, 240, p(384, 416))
        .to(p(317, 299), 580).c(p(355, 337), 677, 385, 714, 456, 714).h(493)
        .v(714-h).h(458).c(419, 714-h, p(407, 417), p(621, 601), p(381, 393), 561)
        .to(240+v/2, 323).v(0).h(240-v/2).v(323)
        .c(95, 488, a+6, 576, a, 714).end())
    z = p(383, 395)
    inside = z-v*(z-26)/(r-x)
    put("ƴ", join(cut(size(g["y"], 26, -200, z, 500), box(inside-10, 358, z+10, 520)),
        Line(inside, 260).v(353).vh(468, 506, .72).h(496).v(506-h).h(466)
        .hv(z, 356, .77).v(260).end()))
    for ch, top, low, cross in (("Ɣ", 714, -6, 315), ("ɣ", 500, -200, 120)):
        w, b = p(69, 92), p(56, 75)
        a = p(108, 93)
        put(ch, cut(Line(x-12, top).h(x-12+w).to(250, cross+w, r+12-w, top, r+12, top,
            250+w/2, cross).c(338, cross-78, 500-a, low+181, 500-a, low+123)
            .vh(250, low, .68).hv(a, low+123, .68)
            .c(a, low+181, 162, cross-78, 250-w/2, cross).end(),
            Line(250, cross-w).c(278, cross-w-48, 500-a-b, low+162, 500-a-b, low+123)
            .vh(250, low+b, .7).hv(a+b, low+123, .7)
            .c(a+b, low+162, 222, cross-w-48, 250, cross-w).end()))
    for ch, top in (("Ʋ", 720), ("ʋ", 506)):
        put(ch, Line(x, top-6).v(199).vh(250, -6, .76).hv(r, 199, .76)
            .v(top-192).vh(301, top, .74).h(246).v(top-h).h(296)
            .hv(r-v, top-192, .78).v(199).vh(250, h-6, .81)
            .hv(x+v, 199, .81).v(top-6).end())


def horn(f, x, y):
    """The horn starts inside the shoulder and turns to a short upright."""
    t = f.p(53, 71)
    return (Line(x, y).h(399).hv(491, y+113, .74).v(y+181)
            .h(491-t).v(y+113).vh(383, y+t, .76).h(x).end())


def horns(f):
    p, v, h = f.p, f.v, f.h
    l, r = p(27, 15), p(397, 400)
    for ch, top in (("Ơ", 714), ("ơ", 500), ("Ư", 714), ("ư", 500)):
        if ch in "Ơơ":
            body = ring(l, -6, r, top+6, v, h, .81 if top == 714 else .745, .86 if top == 714 else .75)
            arm = horn(f, 318, top-p(108, 123))
        else:
            if ch == "Ư":
                # Leave room for the right edge of Đ and the head of T.
                body = cup(p(71, 66), r-5, -6, top, 204, v, h)
            else:
                body = size(f.paths["u"], l+9, -6, r-12, top)
            arm = horn(f, 346, top-p(108, 123))
        f.put(ch, join(body, arm))
