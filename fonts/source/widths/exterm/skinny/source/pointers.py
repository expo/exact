"""Arrows, keys, and the shapes of status lines."""
from math import cos, hypot, pi, sin

from ink import cut, flip, join, path, poly, reflect, ring, roundel, shift, turn
from pen import bar, clip, line, stem, stroke, zigzag

AXIS = 322


def draw(k, f):
    arrows(k, f)
    keys(k, f)
    shapes(k, f)
    stars(k, f)


def inset(points, weight):
    """The polygon that runs at a distance inside another one."""
    if sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(points, points[1:] + points[:1])) < 0:
        points = points[::-1]
    edges = []
    for (x, y), (X, Y) in zip(points, points[1:] + points[:1]):
        n = hypot(X - x, Y - y)
        d = (X - x) / n, (Y - y) / n
        edges.append(((x - d[1] * weight, y + d[0] * weight), d))
    out = []
    for (a, d), (b, e) in zip(edges[-1:] + edges[:-1], edges):
        t = ((b[0] - a[0]) * e[1] - (b[1] - a[1]) * e[0]) / (d[0] * e[1] - d[1] * e[0])
        out.append((a[0] + d[0] * t, a[1] + d[1] * t))
    return out


def solid(points):
    return poly(*points, r=0)


def hollow(points, weight):
    return cut(solid(points), solid(inset(points, weight)))


def neck(reach, rise, weight):
    """Half the width of a hollow shaft whose white runs into that of the head without a step."""
    lean = rise / reach
    return rise - weight * (lean + hypot(1, lean) - 1)


def arrows(k, f):
    w, y = f.w, AXIS
    s = w(59, 80)                       # the weight of a head
    v, h = w(60, 84), w(60, 82)

    tip = w(424, 428) - s * .7
    head = zigzag((tip - w(98, 92), y + w(122, 118)), (tip, y), (tip - w(98, 92), y - w(122, 118)), weight=s)
    k["↔"] = join(bar(y, 60, 370, h), head, flip(head))
    m = 350
    head = zigzag((w(62, 58), m + 206), (215, m + 361 - s * .7), (430 - w(62, 58), m + 206), weight=s)
    k["↕"] = join(stem(215, m - 290, m + 290, v), head, reflect(head, m))
    a, b = w(372, 378), 162
    k["↗"] = join(line(215 - b, y - b, a - w(30, 42), y + a - 215 - w(30, 42), s),
                  bar(y + a - 215 - h / 2, a - 236, a, h), stem(a - v / 2, y + a - 215 - 236, y + a - 215, v))
    k["↖"] = flip(k["↗"])
    k["↘"] = reflect(k["↗"], y)
    k["↙"] = turn(k["↗"], y)

    x, low = w(6, 2) + s * .7, 200
    head = zigzag((x + 138, low + 156), (x, low), (x + 138, low - 156), weight=s)
    k["↵"] = join(head, bar(low, x + 12, 392, h), stem(392 - v / 2, low, 630, v))
    low, high = 172, w(500, 498)
    head = zigzag((x + 134, low + 150), (x, low), (x + 134, low - 150), weight=s)
    side = w(400, 408) - v / 2
    k["↩"] = join(head, stroke((x + 12, low, "r"), (w(236, 232), low, "r"), (.74, .74), (side, (low + high) / 2, "u"),
                               (.74, .74), (w(236, 232), high, "l"),
                              (w(160, 160), high, "l"), v=v, h=h))
    k["↪"] = flip(k["↩"])
    tip = w(318, 306)
    end = w(56, 78)
    k["⇥"] = join(zigzag((tip - 134, y + 150), (tip, y), (tip - 134, y - 150), weight=s),
                  bar(y, w(16, 8), tip - 12, h),
                  stem(w(410, 420) - end / 2, y - 206, y + 206, end))

    d, t = w(80, 92), w(54, 72)
    s = w(56, 76)
    tip = w(422, 426) - s * .72
    reach, rise = w(170, 168), w(196, 198)
    head = zigzag((tip - reach, y + rise), (tip, y), (tip - reach, y - rise), weight=s)
    end = tip - d * reach / rise        # under the head, on its middle line
    k["⇒"] = join(head, bar(y + d, w(16, 8), end, t), bar(y - d, w(16, 8), end, t))
    k["⇐"] = flip(k["⇒"])
    d, t = w(72, 80), w(48, 58)
    s = w(54, 66)
    reach, rise = w(106, 104), w(146, 150)
    head = zigzag((tip - reach, y + rise), (tip, y), (tip - reach, y - rise), weight=s)
    end = tip - d * reach / rise
    k["⇔"] = join(head, flip(head), bar(y + d, 430 - end, end, t), bar(y - d, 430 - end, end, t))

    t, a, reach = w(48, 58), w(8, 2), w(214, 214)
    b = 215 - neck(reach, 215 - a, t)

    def shift_key(base, top):
        low = top - reach
        return [(215, top), (430 - a, low), (430 - b, low), (430 - b, base), (b, base), (b, low), (a, low)]

    k["⇧"] = hollow(shift_key(30, 690), t)
    k["⇪"] = join(hollow(shift_key(150, 710), t), bar(30 + t / 2, b, 430 - b, t))


def keys(k, f):
    w, y = f.w, AXIS
    s = w(54, 70)
    k["⌃"] = zigzag((w(38, 34), y - 100), (215, y + 118), (w(392, 396), y - 100), weight=w(60, 84))
    a, m, e = w(66, 64), w(124, 124), w(182, 182)
    v, h = w(48, 62), w(47, 58)
    loop = stroke((a, -4, "u"), (a, m, "u"), (.6, .6), ((a + e) / 2, e, "r"), (.6, .6), (e, (a + e) / 2, "d"),
                  (.6, .6), (m, a, "l"), (-4, a, "l"),
                  v=v, h=h)
    loop = shift(loop, 215, y)
    half = join(loop, reflect(loop, y))
    k["⌘"] = join(half, flip(half))
    d, t = 210, w(58, 78)
    k["⌥"] = join(zigzag((w(16, 8), y + d), (w(140, 136), y + d), (w(292, 296), y - d), (w(414, 422), y - d),
                         weight=t), bar(y + d, w(258, 258), w(414, 422), t))
    frame = [(w(5, 2), y), (w(132, 130), y + 226), (w(418, 425), y + 226), (w(418, 425), y - 226),
             (w(132, 130), y - 226)]
    x, d = w(258, 254), w(62, 62)
    one = line(x - d, y + d + 14, x + d, y - d - 14, w(46, 58))
    k["⌫"] = join(hollow(frame, w(50, 64)), one, flip(one, x))
    # A ring that opens towards the arrow which leaves it.
    x, low, r, tall = w(226, 224), 280, w(188, 194), w(216, 220)
    t = w(50, 64)
    whole = ring(x, low, r, tall, t, t, .64)
    rest = join(clip(whole, y1=low + 6), clip(whole, x0=x - 6))
    a, b = w(20, 12), 690
    k["⎋"] = join(rest, line(x + 34, low - 52, a + 40, b - 50, t), bar(b - t / 2, a, a + 190, t),
                  stem(a + t / 2, b - 214, b, t))
    low, rise, t = 236, 238, w(48, 57)
    a, z, side, shoulder = w(6, 2), w(176, 172), w(420, 426), w(244, 230)
    half = neck(z - a, rise, t)
    frame = [(a, low), (z, low + rise), (z, low + half), (shoulder, low + half), (shoulder, 700), (side, 700),
             (side, low - half),
             (z, low - half), (z, low - rise)]
    k["⏎"] = hollow(frame, t)
    k["⏏"] = join(solid([(w(28, 20), 178), (215, 596), (430 - w(28, 20), 178)]),
                  bar(30 + s / 2, w(28, 20), 430 - w(28, 20), s))
    v, h = w(60, 88), w(58, 80)
    k["␣"] = join(bar(h / 2, w(28, 18), 430 - w(28, 18), h), stem(w(28, 18) + v / 2, 0, 210, v),
                  stem(430 - w(28, 18) - v / 2, 0, 210, v))


def shapes(k, f):
    w, x, y = f.w, 215, AXIS
    r, t = 178, w(56, 74)
    disc = roundel(x, y, r, r, .6)
    k["●"] = disc
    k["○"] = ring(x, y, r, r, t, t, .6, inner=.02)
    k["◉"] = join(ring(x, y, r, r, w(44, 54), w(44, 54), .6, inner=.02), roundel(x, y, w(86, 82), w(86, 82), .6))

    def square(q): return [(x - q, y - q), (x + q, y - q), (x + q, y + q), (x - q, y + q)]

    k["■"] = solid(square(178))
    k["□"] = hollow(square(178), t)
    k["▪"] = solid(square(98))
    k["▫"] = hollow(square(98), w(42, 52))

    def rhomb(q): return [(x - q, y), (x, y - q), (x + q, y), (x, y + q)]

    k["◆"] = solid(rhomb(207))
    k["◇"] = hollow(rhomb(207), t)
    q = 200
    up = [(-q, -q * .84), (q, -q * .84), (0, q * .98)]
    ways = {"▲△": lambda a, b: (a, b), "▼▽": lambda a, b: (-a, -b), "▶▷": lambda a, b: (b, -a), "◀◁": lambda a,
            b: (-b, a)}
    for (full, empty), way in ways.items():
        points = [(x + a, y + b) for a, b in (way(*p) for p in up)]
        k[full] = solid(points)
        k[empty] = hollow(points, w(52, 68))
    k["❯"] = zigzag((w(108, 112), y + 262), (w(300, 292), y), (w(108, 112), y - 262), weight=w(76, 108), cap="hh")
    k["❮"] = flip(k["❯"])
    half = line(x - 158, y + 170, x + 158, y - 170, w(70, 100))
    k["✕"] = join(half, flip(half))
    s = w(64, 92)
    k["✗"] = join(line(w(66, 74), 574, w(332, 324), 96, s), line(w(384, 380), 636, w(48, 54), 62, s))


def stars(k, f):
    w, x, y = f.w, 215, AXIS

    def star(outer, inner):
        return [(x + (inner if i % 2 else outer) * sin(i * pi / 5),
                 y - 8 + (inner if i % 2 else outer) * cos(i * pi / 5)) for i in range(10)][::-1]

    k["★"] = solid(star(216, 98))
    k["☆"] = hollow(star(222, 104), w(40, 48))
    low = y - 196
    half = path((x, low), (168, low + 62, 20, low + 160, 20, low + 276),
                (20, low + 350, 62, low + 388, 122, low + 388),
                (164, low + 388, 198, low + 364, x, low + 320))
    k["♥"] = join(half, flip(half))
