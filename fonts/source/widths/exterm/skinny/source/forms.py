"""The parts that letters of all three alphabets are made of, with the measures of design.py."""
from types import SimpleNamespace

from ink import path, poly, roundel, cut
from pen import TURN, bar, stem, stroke as raw


def forms(k):
    """The measures and tools of one weight, as attributes.

    v and h are the weights of an upright and a level stroke; l and r the outer edges of n,
    L and R the middles of its stems. Heights called TOP, BOT, CAP and LOW are the middles
    of a level stroke at the top of the x-height, at the baseline, at the top of a capital
    and at the foot of a descender, for a round; those with S are for a straight one.
    """
    w = k.w
    v, h = w(61, 92), w(58, 80)
    l = w(47, 34)
    r = 430 - l
    f = SimpleNamespace(
        w=w, v=v, h=h, l=l, r=r, L=l + v / 2, R=r - v / 2,
        TOP=506 - h / 2, BOT=h / 2 - 6, CAP=720 - h / 2, LOW=h / 2 - 205,
        STOP=500 - h / 2, SBOT=h / 2, SCAP=714 - h / 2,
        X=w(38, 27), thin=w(52, 66), T=TURN)

    def stroke(*items, v=v, h=h, **more):
        return raw(*items, v=v, h=h, **more)

    def shoulder(left, right, foot=0, top=506, v=v):
        """The arch of n between the inner edge of its stem and its outer edge."""
        a, b, size = left, right - v, right - left
        m = a + size * w(.495, .437)
        under = top - h
        return path((a - 20, top - w(167, 205)), (a - 20, top - w(84, 93)), (a, top - w(84, 93)),
                    (a + 32, top - 31, a + size * w(.25, .19), top, m, top),
                    (right - 39, top, right, top - 54, right, top - w(203, 226)), (right, foot), (b, foot),
                    (b, top - w(209, 231)), (b, under - 39, b - 17, under, m - 10, under),
                    (a + size * w(.265, .204), under, a + 27, top - w(113, 139), a, top - w(167, 205)))

    def cup(left, right, height=500, v=v):
        """The bowl of u, open to the stem whose inner edge is on the right."""
        flat = shoulder(430 - right, 430 - left, 500 - height, v=v)
        return flat.transform(-1, 0, 0, -1, 430, 500)

    def belly(a, X, v=v):
        """The bowl of b, on a stem whose right edge is a."""
        m = a + (X - a) * w(.505, .457)
        i = m - 12
        side = X - v
        return cut(path((a - 20, w(74, 86)), (a - 20, w(426, 414)), (a, w(426, 414)),
                        (a + 36, 479, a + (m - a) * .61, 506, m, 506), (X - 37, 506, X, 436, X, 250),
                        (X, 64, X - 37, -6, m, -6), (a + (m - a) * .61, -6, a + 36, 21, a, w(74, 86))),
                   path((a, w(345, 310)), (a + 30, 465 - h, a + (i - a) * .63, 506 - h, i, 506 - h),
                        (side - 25, 506 - h, side, 470 - h, side, 250),
                        (side, h + 30, side - 25, h - 6, i, h - 6),
                        (a + (i - a) * .63, h - 6, a + 30, h + 35, a, w(155, 190))))

    def crook(left, right, foot=0, top=720):
        """A stem that bends over to the right as in f. The numbers are its outer edges."""
        size = right - left
        i, o = left + v, right - v
        m = left + size * .54
        return path((left, foot), (left, top - 167), (left, top - 45, left + size * .145, top, m, top),
                    (left + size * .83, top, right - 7, top - 34, right, top - 114), (right, top - 124),
                    (o, top - 124),
                    (o - 2, top - 114), (o - 7, top - h - 13, m + 37, top - h, m - w(2, 14), top - h),
                    (i + 20, top - h, i, top - h - 22, i, top - 167), (i, foot))

    def tail(x, start, end, v=v, h=h, rise=-92):
        """The tail of y on a stem with its middle at x; it turns up again at end."""
        low = h / 2 - 205
        return stroke((x, start, "d", v), (x, -5, "d", v), (.74, .75), ((x + end) / 2 + 3, low, "l", h),
                      (.75, .6), (end, rise, "u", v), v=v, h=h)

    def ring(x0, y0, x1, y1, v=v, h=h, k=.739, ky=.754):
        x, y, a, b = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2
        return cut(roundel(x, y, a, b, k, ky), roundel(x, y, a - v, b - h, k + .045, ky + .045))

    def fork(x, height, m, top, foot, width, crotch, half, low=0):
        """The arms of k: they leave the edge x at the height m and end at top and foot."""
        return poly((x - 8, m + half), (x, m + half), (top - width, height), (top, height), (x + crotch, m),
                    (foot, low), (foot - width, low), (x, m - half), (x - 8, m - half), r=0)

    def upright(x, y0, y1, weight=v): return stem(x, y0, y1, weight)

    def level(y, x0, x1, weight=h): return bar(y, x0, x1, weight)

    for tool in (stroke, shoulder, cup, belly, crook, tail, ring, fork):
        setattr(f, tool.__name__, tool)
    f.stem, f.bar = upright, level
    return f
