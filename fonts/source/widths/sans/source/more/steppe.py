"""Cyrillic letters of Kazakh, Kyrgyz, Tatar and Tajik. Tails hang as those of ц and Ц do, and bars
have the weight of a crossbar."""
from draw import flip, join, shape as p, shift
from stems import measures
from .accents import CAPITAL, MACRON, SMALL
from .frame import box, drawn, edges, find, regrow, rings, span

LETTERS = 'ҒғҖҗҚқҢңҮүҰұҲҳҶҷҺһӘәӢӣӨөӮӯ'

# ү stands on a stem as Y does, one that goes below the line.
STRAIGHT_U = (
    (406, p(16,536,(96,536),(206,176),(318,536),(388,536),(243,98),(243,-226),(168,-226),(168,98))),
    (456, p(8,547,(142,547),(234,232),(326,547),(446,547),(293,112),(293,-231),(171,-231),(171,112))),
    (398, p(18,536,(93,536),(205,176),(308,536),(382,536),(239,98),(239,-226),(164,-226),(164,98))),
    (449, p(12,547,(140,547),(232,232),(316,547),(440,547),(288,112),(288,-231),(166,-231),(166,112))))


def tailed(m, c, base, corner, inner, out):
    """A tail under the last foot of `base`, whose corners on the line are `corner` and `inner`."""
    s = measures(m.bold)
    bar, wide, drop = (s.B, m.pick(72,114), m.pick(-138,-148)) if c.isupper() else (s.b, m.pick(66,106), m.pick(-118,-130))
    ring, i = find(m.up(base), (corner,0))
    x, y = ring[i-1][-2:]
    start = corner+(x-corner)*bar/y        # where the side of the leg passes the top of the bar
    end = corner+out
    steps = [(start,bar), (end,bar), (end,drop), (end-wide,drop), (end-wide,0), (inner,0)]
    m.add(c, max(m.width(base), end+m.pick(16,14)), regrow(m.up(base), (corner,0), (inner,0), steps))


def steppe(m):
    pick, up, width = m.pick, m.up, m.width
    m.copy('ҮY һh ӘƏ әə')
    for c, base, x in (('Ӣ','И',(281,306,276,301)), ('ӣ','и',(230,252,222,243)),
                       ('Ӯ','У',(244,274,240,269)), ('ӯ','у',(207,237,204,230))):
        m.add(c, width(base), up(base), shift(m.marks[MACRON, CAPITAL if c.isupper() else SMALL], pick(*x)))

    # The corners of the last foot, and how far the tail stands out from it.
    for c, base, corner, inner, out in (
            ('Ң','Н',(488,549,478,539),(410,420,400,410),(60,62)), ('ң','н',(400,455,392,447),(325,333,317,325),(52,50)),
            ('Ҷ','Ч',(437,491,428,482),(359,362,350,353),(60,62)), ('ҷ','ч',(377,429,370,422),(302,307,295,300),(52,50)),
            ('Җ','Ж',(690,792,677,779),(610,658,600,649),(36,30)), ('җ','ж',(548,634,536,622),(472,510,463,502),(32,26)),
            ('Қ','К',(491,552,476,535),(398,404,389,396),(36,32)), ('қ','к',(400,458,None,None),(314,318,None,None),(32,28)),
            ('Ҳ','Х',(479,537,469,526),(389,393,383,389),(36,32)), ('ҳ','х',(391,456,378,446),(305,321,297,318),(32,28))):
        corner, inner = pick(*corner), pick(*inner)
        if corner is None:
            inner, corner = sorted(s[0] for s in feet(up(base)))[-2:]
        tailed(m, c, base, corner, inner, pick(*out))

    # A bar through the stem, in the middle.
    s = measures(m.bold)
    room = pick(24,26)
    m.add('Ғ', width('Г')+room, shift(up('Г'), room), box(pick(18,12), 318, room+pick(318,344), 318+pick(62,96)))
    if m.lean:      # through the spine of the handwritten one
        left, _, right, _ = up('г').bounds
        half, x, room = pick(212,238), (left+right)/2, pick(60,66)
        m.add('ғ', width('г')+2*room, shift(up('г'), room), box(x-half+room, pick(237,229), x+half+room, pick(297,317)))
    else:
        room = pick(14,18)
        m.add('ғ', width('г')+room, shift(up('г'), room), box(pick(12,8), 224, room+pick(236,268), 224+s.b))

    stem, half, y = pick(240,266.5,237,263.5), pick(134,168), pick(142,126)
    m.add('Ұ', width('Y'), up('Y'), box(stem-half, y, stem+half, y+pick(60,92)))
    w, body = pick(*STRAIGHT_U)
    m.add('ү', w, body)
    stem, half = pick(205.5,232,201.5,227), pick(124,150)
    m.add('ұ', w, body, box(stem-half, -24, stem+half, -24+pick(56,82)))

    # Turn Ч about and raise the arch without changing its thickness.
    arch, = rings(flip(up('Ч'), width('Ч'), 716))
    lift = s.x+34-max(y for step in arch for y in step[1::2] if 0 < y < 716)
    lifted = [tuple(v+lift if i%2 and 0 < v < 716 else v for i, v in enumerate(step)) for step in arch]
    m.add('Һ', width('Ч'), drawn([lifted]))
    for c, base, y, thick in ('Ө','О',358,pick(62,92)), ('ө','о',pick(268,273),pick(57,80)):
        hole = [part for part in up(base).contours if not part.clockwise]
        l, r = span(edges(join(*hole)), y)
        m.add(c, width(base), up(base), box(l-20, y-thick/2, r+20, y+thick/2))


def feet(path):
    """The points on the baseline."""
    return [s[-2:] for ring in rings(path) for s in ring if s[-1] == 0]
