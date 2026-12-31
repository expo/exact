"""Arrows, the signs of keys, and shapes.

These stay upright in an italic: they point and count, and lean with nothing. Arrows and keys are
drawn in one stroke, that of − and +, and the arrows run along the same axis. They are narrower than
in the wide sibling where a shape allows it. Rings, squares and stars keep their proportions."""
from math import cos, pi, sin

from draw import flip, shape as p, shift
from .frame import box, cut, merge, oval

LETTERS = '←↑→↓↔↕↖↗↘↙↩↪↵⇥⇧⇪⌃⌘⌥⌫⎋⏎⏏␣■□▲▼◆○●★☆♥✓✗'
AXIS = 299
ROOT = 2**.5

HEART = (
    (512, p(256,8,(92,148,28,244,28,352),(28,446,86,512,162,512),(202,512,238,490,256,452),
            (274,490,310,512,350,512),(426,512,484,446,484,352),(484,244,420,148,256,8))),
    (540, p(270,0,(98,146,26,242,26,358),(26,458,90,526,172,526),(214,526,250,502,270,462),
            (290,502,326,526,368,526),(450,526,514,458,514,358),(514,242,442,146,270,0))))
# The long stroke of ✓ rises above the lowercase. That of ✗ does too, which tells it from x.
CHECK = (
    (500, p(30,250,(96,296),(190,136),(408,590),(472,556),(218,22),(162,22))),
    (536, p(22,252,(116,320),(212,178),(416,606),(512,554),(256,12),(178,12))))


def head(x, y, reach, t):
    """A head whose tip points right at x, y. Its arms reach that far up and down."""
    a, b = t/ROOT, t*ROOT
    return p(x,y,(x-reach,y+reach),(x-reach-a,y+reach-a),(x-b,y),(x-reach-a,y-reach+a),(x-reach,y-reach))


def right(x, y, start, reach, t):
    """A stroke from `start` to a tip at x."""
    return merge(head(x, y, reach, t), box(start, y-t/2, x-.8*t, y+t/2))


def arrows(m):
    pick, add, t = m.pick, m.add, m.pick(60,90)
    side, reach, w = 42, pick(172,194), pick(724,772)
    arrow = right(w-side, AXIS, side, reach, t)
    add('→', w, arrow)
    add('←', w, flip(arrow, w))
    wide = pick(800,852)
    half = right(wide-side, AXIS, wide/2-20, reach, t)
    both = merge(half, flip(half, wide))
    add('↔', wide, both)

    # The vertical arrows all span baseline to cap height.
    tall = pick(456,512)
    def upright(start):
        return right(716, AXIS, start, reach, t).transform(0, 1, -1, 0, tall/2+AXIS, 0)

    add('↑', tall, upright(0))
    add('↓', tall, flip(m.up('↑'), y=716))
    half = upright(338)
    add('↕', tall, half, flip(half, y=716))

    # Aslant, the arms of the head lie along the line and the stem.
    wide, size, arm = pick(572,616), pick(424,458), pick(278,306)
    x, y, a = (wide+size)/2, AXIS+size/2, t/ROOT
    slant = merge(p(x-size,y-size+a,(x-size+a,y-size),(x-.4*a,y-1.4*a),(x-1.4*a,y-.4*a)), box(x-arm, y-t, x, y), box(x-t, y-arm, x, y))
    add('↗', wide, slant)
    add('↖', wide, flip(slant, wide))
    add('↘', wide, flip(slant, y=2*AXIS))
    add('↙', wide, flip(slant, wide, 2*AXIS))

    # A turn from one line to the other.
    low, high, small = AXIS-pick(146,154), AXIS+pick(146,154), pick(156,176)
    bend = (high-low)/2+t/2
    turn = w-side-bend
    back = cut(oval(turn-bend, AXIS-bend, turn+bend, AXIS+bend), oval(turn-bend+t, AXIS-bend+t, turn+bend-t, AXIS+bend-t),
               box(0, -100, turn, 900))
    hooked = merge(flip(right(w-side, low, w-turn-1, small, t), w), back, box(pick(262,276), high-t/2, turn+1, high+t/2))
    hooked = shift(hooked, 0, small/2-t/4+12)
    add('↩', w, hooked)
    add('↪', w, flip(hooked, w))
    w, low = pick(668,716), pick(180,190)
    add('↵', w, flip(right(w-side, low, side, small, t), w), box(w-side-t, low-t/2, w-side, pick(566,580)))
    w, wall = pick(740,792), pick(206,228)
    add('⇥', w, right(w-side-t-pick(26,22), AXIS, side, pick(168,188), t), box(w-side-t, AXIS-wall, w-side, AXIS+wall))


def keys(m):
    pick, add, t = m.pick, m.add, m.pick(54,80)
    middle = 340        # of the signs that stand beside capitals

    w, neck = pick(640,676), pick(142,156)

    def shift_key(low):
        """⇧ standing on `low`."""
        x, top, out = w/2, 708, w/2-36
        fold, d = top-out, t*ROOT
        return cut(
            p(x,top,(x+out,fold),(x+neck,fold),(x+neck,low),(x-neck,low),(x-neck,fold),(x-out,fold)),
            p(x,top-d,(x+out-t*(1+ROOT),fold+t),(x+neck-t,fold+t),(x+neck-t,low+t),
              (x-neck+t,low+t),(x-neck+t,fold+t),(x-out+t*(1+ROOT),fold+t)))

    add('⇧', w, shift_key(0))
    add('⇪', w, shift_key(pick(160,178)), box(w/2-neck, 0, w/2+neck, pick(70,94)))
    w = pick(512,548)
    add('⌃', w, head(0, 0, pick(190,204), m.pick(60,90)).transform(0, 1, -1, 0, w/2, pick(604,616)))

    # Four rings at the corners of a square, whose sides they carry on.
    inner, r = pick(100,106), pick(92,97)
    w = 2*(inner+2*r+t/2+38)
    x, y, corner = w/2, 350, inner+r
    parts = []
    for a in (1,-1):
        for b in (1,-1):
            u, v = x+a*corner, y+b*corner
            parts.append(cut(oval(u-r-t/2, v-r-t/2, u+r+t/2, v+r+t/2), oval(u-r+t/2, v-r+t/2, u+r-t/2, v+r-t/2),
                             box(min(u,u-400*a), min(v,v-400*b), max(u,u-400*a), max(v,v-400*b))))
    for s in (-1,1):
        parts.append(box(x+s*inner-t/2, y-corner-1, x+s*inner+t/2, y+corner+1))
        parts.append(box(x-corner-1, y+s*inner-t/2, x+corner+1, y+s*inner+t/2))
    add('⌘', w, *parts)

    w, top, low = pick(700,744), 612, 88
    a, b, slope = pick(214,222), w-pick(240,250), t*.60
    add('⌥', w, p(40,top-t,(40,top),(a+slope,top),(b+slope*.9,low+t),(w-40,low+t),(w-40,low),(b-slope*.1,low),(a-slope*.1,top-t)),
        box(pick(412,434), top-t, w-40, top))

    # A key that points left, with a cross in it.
    w, half, nose = pick(840,888), pick(232,246), pick(216,228)
    l, r, d = 40, w-46, t*1.46
    body = cut(p(l,middle,(l+nose,middle+half),(r,middle+half),(r,middle-half),(l+nose,middle-half)),
               p(l+d,middle,(l+nose+t*.47,middle+half-t),(r-t,middle+half-t),(r-t,middle-half+t),(l+nose+t*.47,middle-half+t)))
    x, arm, a = (l+nose*.62+r)/2, pick(96,96), t*.9/ROOT
    cross = merge(*(p(x-arm-a,middle-s*arm,(x-arm,middle-s*(arm+a)),(x+arm+a,middle+s*arm),(x+arm,middle+s*(arm+a))) for s in (1,-1)))
    add('⌫', w, body, cross)

    # A ring open at the upper left, where an arrow leaves it.
    size = pick(284,298)
    w = 2*(size+46)
    x, y = w/2, 330
    ring = cut(oval(x-size, y-size, x+size, y+size), oval(x-size+t, y-size+t, x+size-t, y+size-t), box(x-700, y, x, y+700))
    tip, arm, a = size*.98, pick(200,216), t/ROOT
    u, v = x-tip, y+tip
    add('⎋', w, ring, box(u, v-t, u+arm, v), box(u, v-arm, u+t, v),
        p(x+36-a,y-36-a,(x+36,y-36),(u+1.4*a,v-.4*a),(u+.4*a,v-1.4*a)))

    # ⏎ is ↵ with room inside.
    w = pick(752,800)
    l, r = 40, w-46
    y, half, pipe, nose, top = pick(252,272), pick(232,258), pick(90,114), pick(244,272), pick(640,656)
    d = t*1.48
    rise = (nose-t-d)*half/nose     # of the room in the head
    add('⏎', w, cut(
        p(l,y,(l+nose,y+half),(l+nose,y+pipe),(r-2*pipe,y+pipe),(r-2*pipe,top),(r,top),(r,y-pipe),(l+nose,y-pipe),(l+nose,y-half)),
        p(l+d,y,(l+nose-t,y+rise),(l+nose-t,y+pipe-t),(r-2*pipe+t,y+pipe-t),(r-2*pipe+t,top-t),(r-t,top-t),
          (r-t,y-pipe+t),(l+nose-t,y-pipe+t),(l+nose-t,y-rise))))
    w = pick(648,676)
    add('⏏', w, p(44,236,(w/2,612),(w-44,236)), box(44, 64, w-44, pick(140,152)))
    w = 500
    add('␣', w, box(38, -136, w-38, -136+t), box(38, -136, 38+t, 36), box(w-38-t, -136, w-38, 36))


def shapes(m):
    """Bullets and marks. Their middle is that of the lowercase."""
    pick, add, t = m.pick, m.add, m.pick(54,76)
    y = pick(268,273)

    def framed(c, hollow, w, draw, inside):
        add(c, w, draw(0))
        add(hollow, w, cut(draw(0), draw(inside)))

    half = pick(204,214)
    w = 2*half+84
    framed('■', '□', w, lambda d: box(w/2-half+d, y-half+d, w/2+half-d, y+half-d), t)
    size = pick(230,242)
    v = 2*size+76
    framed('●', '○', v, lambda d: oval(v/2-size+d, y-size+d, v/2+size-d, y+size-d), t)
    w = pick(512,536)
    add('▲', w, p(30,28,(w/2,pick(508,526)),(w-30,28)))
    add('▼', w, flip(m.up('▲'), y=2*y))
    size = pick(260,272)
    w = 2*size+60
    add('◆', w, p(w/2-size,y,(w/2,y+size),(w/2+size,y),(w/2,y-size)))

    size = pick(280,292)
    v = 2*size+44

    def star(d):
        points = []
        for i in range(10):
            r = size-d*3 if i % 2 == 0 else size*.42-d*1.12
            points.append((v/2+r*sin(i*pi/5), y-16+r*cos(i*pi/5)))
        return p(*points[0], *points[1:])

    framed('★', '☆', v, star, pick(43,56))
    for c, drawings in ('♥', HEART), ('✓', CHECK):
        add(c, *pick(*drawings))

    def sloping(x, y, u, v, thick):
        """A straight stroke from x, y to u, v."""
        long = ((u-x)**2+(v-y)**2)**.5
        a, b = (v-y)/long*thick/2, (u-x)/long*thick/2
        return p(x-a,y+b,(u-a,v+b),(u+a,v-b),(x+a,y-b))

    add('✗', pick(526,566), sloping(*pick((98,-14,452,598,72), (104,-8,474,608,108))),
        sloping(*pick((60,462,438,-4,68), (68,474,480,0,102))))


def pointers(m):
    arrows(m)
    keys(m)
    shapes(m)
