"""Arrows and terminal symbols on the centreline of the approved hyphen."""
from math import pi, sin, cos
from pen import Line, bar, box, cut, down, flip, join, poly, turn
from parts import bowl, dot, post, ring, rule

AXIS = 322


def draw(f):
    arrows(f)
    keys(f)
    shapes(f)


def arrows(f):
    put, p, g, v, h = f.put, f.p, f.paths, f.v, f.h
    w = p(61, 82)

    def head(x, y, dx, dy, weight=w):
        return bar(weight, x+dx, y+dy, x, y, x+dx, y-dy)

    a = p(59, 67)
    y = AXIS
    tip = head(a, y, 132, 148)
    put("↔", join(tip, flip(tip), rule(y, a+5, 495-a, h)), 9)
    top = p(668, 656)
    tip = bar(w, 85, top-165, 250, top, 415, top-165)
    put("↕", join(tip, down(tip, 700), post(250, 710-top, top-10, w)), 9)
    a = p(61, 51)
    z, b = 500-a, y+250-a
    put("↗", join(bar(w, a, y-250+a, z-30, b-30), box(z-232, b-h, z, b),
                  box(z-v, b-232, z, b)), 9)
    put("↖", flip(g["↗"]), 9)
    put("↙", turn(g["↗"], 644), 9)
    put("↘", down(g["↗"], 644), 9)
    put("↵", join(head(69, 201, 160, 175), rule(201, 74, 450, h),
                  box(450-v, 201, 450, 617)), 9)
    put("↩", join(head(69, 166, 149, 162),
                  bowl(77, 300, 465, 166-h/2, 536, v, h, .72)), 9)
    g["↩"] = cut(g["↩"], box(0, 370, 198, 630))
    put("↪", flip(g["↩"]), 9)
    put("⇥", join(rule(y, 16, 316, h), head(320, y, -153, 173),
                  post(p(451, 446), 89, 555, p(59, 80))), 9)
    # The rails end on the sloping centreline, inside the point.
    d, t = p(74, 82), p(53, 68)
    for ch, double in (("⇒", False), ("⇔", True)):
        a = p(61, 69)
        dx, dy = (138, 197) if double else (192, 221)
        left = head(a, y, dx, dy, p(57, 74))
        start = a+d*dx/dy if double else 32
        rails = [rule(y+i*d, start, 500-a-d*dx/dy, t) for i in (-1, 1)]
        put(ch, join(*rails, flip(left), *([left] if double else [])), 9)
    put("⇐", flip(g["⇒"]), 9)
    t = p(50, 64)
    for ch, base, top in (("⇧", 46, 707), ("⇪", 177, 728)):
        shoulder = top-286
        cap = cut(poly(250, top, 495, shoulder, 362, shoulder, 362, base,
                       138, base, 138, shoulder, 5, shoulder),
                  poly(250, top-t*1.52, 495-t*2.15, shoulder+t, 362-t, shoulder+t,
                       362-t, base+t, 138+t, base+t, 138+t, shoulder+t, 5+t*2.15, shoulder+t))
        put(ch, cap if ch == "⇧" else join(cap, box(138, 36, 362, 36+t)), 8)


def keys(f):
    put, p, h = f.put, f.p, f.h
    y, w = AXIS, p(59, 81)
    put("⌃", bar(w, 50, 204, 250, 424, 450, 204), 9)
    # One quarter of the continuous command loop.
    t, e, r = p(46, 60), p(453, 466), 335
    high, m = y+e-250, (r+e)/2
    arc = (Line(r-t/2, y-8).v(y+m-250)
           .vh(m, high, .61).hv(e, y+m-250, .61)
           .vh(m, y+r-250-t/2, .61).h(244).v(y+r-250+t/2).h(m)
           .hv(e-t, y+m-250, .63).vh(m, high-t, .63)
           .hv(r+t/2, y+m-250, .63).v(y-8).end())
    put("⌘", join(arc, down(arc, 644), flip(arc), turn(arc, 644)), 7)
    put("⌥", join(bar(w, 22, 528, 158, 528, 344, 116, 478, 116),
                  rule(528, 309, 478, w)), 9)
    t = p(50, 65)
    frame = cut(poly(4, y, 162, 539, 484, 539, 484, 105, 162, 105),
                poly(4+1.25*t, y, 162+t*.52, 539-t, 484-t, 539-t,
                     484-t, 105+t, 162+t*.52, 105+t))
    put("⌫", join(frame, bar(t, 215, 403, 377, 241), bar(t, 215, 241, 377, 403)), 8)
    outside = ring(55, 43, 481, 469, t, t, .58)
    put("⎋", join(cut(outside, box(0, 265, 250, 550)),
                  bar(t, 69, 587, 307, 238), box(25, 640-t, 217, 640), box(25, 442, 25+t, 640)), 8)
    put("⏎", cut(poly(4, 242, 202, 509, 202, 379, 281, 379, 281, 698, 477, 698,
                       477, 105, 202, 105, 202, -25),
                 poly(4+1.25*t, 242, 202-t, 509-2.8*t, 202-t, 379-t, 281+t, 379-t,
                      281+t, 698-t, 477-t, 698-t, 477-t, 105+t, 202-t, 105+t, 202-t, -25+2.8*t)), 8)
    put("⏏", join(poly(42, 186, 250, 582, 458, 186), box(42, 37, 458, 37+w)))
    put("␣", join(box(42, 0, 458, h), box(42, 0, 42+w, 222), box(458-w, 0, 458, 222)))


def shapes(f):
    put, p = f.put, f.p
    y, w = AXIS, p(54, 70)
    r = 195
    put("●", dot(250, y, 2*r, k=.59))
    put("○", ring(250-r, y-r, 250+r, y+r, w, w, .59))
    t = p(46, 56)
    put("◉", join(ring(250-r, y-r, 250+r, y+r, t, t, .59),
                 dot(250, y, p(187, 179), k=.6)))
    for a, solid, empty, t in ((182, "■", "□", w), (102, "▪", "▫", p(43, 52))):
        outer = box(250-a, y-a, 250+a, y+a)
        put(solid, outer, 9)
        put(empty, cut(outer, box(250-a+t, y-a+t, 250+a-t, y+a-t)), 9)

    def diamond(r):
        return poly(250-r, y, 250, y-r, 250+r, y, 250, y+r)

    put("◆", diamond(236))
    put("◇", cut(diamond(236), diamond(236-w*1.41)))
    triangle = poly(33, y-184, 467, y-184, 250, y+219)
    open_tri = cut(triangle, poly(33+w*1.67, y-184+w, 467-w*1.67, y-184+w, 250, y+219-w*2.1))
    for ch, path in (("▲▶▼◀", triangle), ("△▷▽◁", open_tri)):
        for symbol in ch:
            put(symbol, path, 10)
            path = path.transform(0, -1, 1, 0, 250-y, y+250)

    def star(r, d):
        points = []
        for i in range(10):
            theta, radius = i*pi/5, d if i % 2 else r
            points.extend((250+radius*sin(theta), y-6+radius*cos(theta)))
        return poly(*points)

    put("★", star(243, 110), 8)
    put("☆", cut(star(246, 119), star(p(149, 126), p(71, 60))), 7)
    put("♥", Line(250, 100).c(218, 158, 25, 263, 25, 415)
        .vh(138, 549, .63).c(190, 549, 229, 522, 250, 468)
        .c(271, 522, 310, 549, 362, 549).hv(475, 415, .63)
        .c(475, 263, 282, 158, 250, 100).end())
    d = p(65, 91)
    put("✕", join(bar(d, 77, y-173, 423, y+173), bar(d, 77, y+173, 423, y-173)))
    put("✗", join(bar(d, 90, 577, 412, 97), bar(d, 440, 626, 71, 73)))
    put("❯", bar(p(78, 103), 153, 574, 344, y, 153, 70))
    put("❮", flip(f.paths["❯"]))
