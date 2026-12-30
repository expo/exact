"""Additional terminal grid drawings. The blank Braille pattern is a full cell."""
from unicodedata import name

from boxes import TOP, BOT
from letters import dot
from pen import Shape
from signs import ring
from terminal import WIDTH


def braille(g):
    # Exact half-cell columns. Round row centres independently, including
    # the half-unit remainders, so the two middle rows straddle the centre.
    pitch = WIDTH // 2
    rows = [round(TOP - (2*i+1)*(TOP-BOT)/8) for i in range(4)]
    g[chr(0x2800)] = None
    g['⠁'] = dot(pitch//2, rows[0], 81)
    for bits in range(2, 256):
        left = bits & 0x47
        right = ((bits & 0x38) >> 3) | ((bits & 0x80) >> 1)
        if right:
            parts = [chr(0x2800 + left)] if left else []
            parts.append((chr(0x2800 + right), pitch, 0))
        else:
            parts = [('⠁', 0, y-rows[0]) for y, mask in zip(rows, (1, 2, 4, 64))
                     if left & mask]
        g[chr(0x2800 + bits)] = tuple(parts)


def sextants(g):
    edges = [round(TOP - i*(TOP-BOT)/3) for i in range(4)]
    for cp in range(0x1fb00, 0x1fb3c):
        s = Shape()
        for digit in name(chr(cp)).split('-')[1]:
            row, col = divmod(int(digit)-1, 2)
            x = WIDTH//2 * col
            s.box(x, edges[row+1], x+WIDTH//2, edges[row])
        g[chr(cp)] = s


def powerline(g, p):
    mid = (TOP+BOT)//2
    solid = Shape().poly(0, TOP, WIDTH, mid, 0, BOT)
    t = 92
    line = Shape().poly(0, TOP, t, TOP, WIDTH, mid, t, BOT, 0, BOT, WIDTH-t, mid)
    for i, form in enumerate((solid, line, solid.flip(WIDTH), line.flip(WIDTH))):
        g[chr(0xe0b0+i)] = form

    w = p.w
    a, b = 130, 372
    r, sw, h = w(90, 99), w(53, 68), w(34, 45)
    eye = ring(0, 0, r, r, sw, sw)
    stem = Shape().box(a-h, 124, a+h, 590)
    arc = (Shape().M(a, 211).L(a, 211+2*h)
           .hv(b-h, 484, .65, .55).L(b+h, 484).vh(a, 211, .6, .63))
    g['\ue0a0'] = (stem.join(arc).join(eye.move(a, 59))
                   .join(eye.move(a, 651)).join(eye.move(b, 558)))

    # The top corner of N shares the end of the L's foot.
    a, t, k = w(48, 34), w(68, 90), w(62, 80)
    x, y, d = w(190, 171), w(385, 393), w(458, 471)
    u, rise = w(70, 91), w(124, 162)
    ell = Shape().poly(a, 722, a+t, 722, a+t, 349+k, x+u, 349+k, x+u, 349, a, 349)
    n = Shape().poly(x, 0, x, y, x+u, y, d-k, rise, d-k, y,
                     d, y, d, 0, d-u, 0, x+k, y-rise, x+k, 0)
    g['\ue0a1'] = ell.join(n)

    a, t = w(108, 93), w(72, 96)
    arch = (Shape().M(a, 388).L(a, 546).vh(250, 722+p.O, .6, .58)
            .hv(500-a, 546, .58, .6).L(500-a, 388, 500-a-t, 388, 500-a-t, 539)
            .vh(250, w(663, 642), .6, .58).hv(a+t, 539, .58, .6).L(a+t, 388))
    a, k = w(55, 37), w(35, 44)
    hole = dot(250, 270, w(68, 79)).join(Shape().box(250-k, 96, 250+k, 235))
    g['\ue0a2'] = Shape().box(a, 0, 500-a, 428).join(arch).cut(hole)


def draw(p):
    g = {}
    braille(g)
    sextants(g)
    powerline(g, p)
    return g
