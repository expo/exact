"""The two tiers of accents, attached hooks, and the two kinds of caron."""
from pen import Shape
from letters import G, glyph, dot, dotlessi, dotlessj
from accents import (acute, grave, tilde, ring_, circumflex, dieresis, cedilla,
                     CENTRE)


def macron(p, x, y, cap):
    dx = p.w(158, 172) + 6 * cap
    cy = 857 if cap else 710
    h = p.w(36, 49)
    return Shape().box(x-dx, cy-h, x+dx, cy+h)


def breve(p, x, y, cap):
    w = p.w
    base, top = (796, w(947, 956)) if cap else (w(644, 638), w(804, 820))
    a, b = w(186, 204), w(118, 106)
    y = base + w(69, 94)
    return (Shape().M(x-a, top).L(x-b, top)
            .C(x, y, (.09, -1), 'h', .74, .61).C(x+b, top, 'h', (.09, 1), .61, .74)
            .L(x+a, top).C(x, base, (-.06, -1), 'h', .69, .63)
            .C(x-a, top, 'h', (-.06, 1), .63, .69))


def caron(p, x, y, cap):
    w = p.w
    top, inner = (w(942, 950), w(854, 870)) if cap else (w(827, 838), w(712, 738))
    a, b, cut = w(168, 186), w(84, 69), w(11, 23)
    return Shape().poly(x-a, top, x-b, top, x, inner, x+b, top,
                        x+a, top, x+cut, y, x-cut, y)


def dot_above(p, x, y, cap):
    return dot(x, p.w(860, 866) if cap else p.w(724, 730), p.w(63, 79))


def double(p, x, y, cap):
    w = p.w
    top = w(940, 952) if cap else w(822, 830)
    dx, lean = w(100, 108) + 8 * cap, w(96, 84)
    left, right = w(36, 48), w(55, 66)
    def stroke(c):
        return Shape().poly(c-left, y, c+lean-right, top,
                            c+lean+right, top, c+left, y)
    return stroke(x-dx-lean/2) + stroke(x+dx-lean/2)


centres = dict(CENTRE, C=276, c=279, D=232, G=268, g=248, J=260, j=312,
               L=166, R=236, r=278, S=252, s=254)


def above(base, draw):
    cap = base.isupper()
    body = {'i': dotlessi, 'j': dotlessj}.get(base, G[base])
    y = (790 if draw is ring_ else 778) if cap else 630
    x = centres.get(base, 250)
    return lambda p: body(p) + draw(p, x, y, cap)


for mark, bases, accented in (
    (macron, 'AaEeIiOoUu', 'ĀāĒēĪīŌōŪū'),
    (breve, 'AaEeGgIiOoUu', 'ĂăĔĕĞğĬĭŎŏŬŭ'),
    (caron, 'CcDEeNnRrSsTZz', 'ČčĎĚěŇňŘřŠšŤŽž'),
    (acute, 'CcLNnRrSsWwZz', 'ĆćĹŃńŔŕŚśẂẃŹź'),
    (grave, 'WwYy', 'ẀẁỲỳ'),
    (dot_above, 'CcEeGgIZz', 'ĊċĖėĠġİŻż'),
    (double, 'OoUu', 'ŐőŰű'),
    (circumflex, 'CcGgHJjSsWwYy', 'ĈĉĜĝĤĴĵŜŝŴŵŶŷ'),
    (tilde, 'EeIiUu', 'ẼẽĨĩŨũ'),
    (dieresis, 'WwY', 'ẄẅŸ'),
    (ring_, 'Uu', 'Ůů'),
):
    for base, ch in zip(bases, accented, strict=True):
        G[ch] = above(base, mark)

G['ı'] = dotlessi
G['¨'] = lambda p: dieresis(p, 250, 630, False)
G['¯'] = lambda p: macron(p, 250, 630, False)
G['´'] = lambda p: G['`'](p).flip(500)
G['¸'] = lambda p: cedilla(p, 250).cut(Shape().box(0, 0, 500, 40))


# Keep the tilted heads of the two ascenders under their high accents.
@glyph('ĺ')
def lacute(p):
    body = G['l'](p).map(lambda x, y: (x, y-70 if y > 580 else y))
    return body + acute(p, 209, 784, True)


@glyph('ĥ')
def hcircumflex(p):
    body = G['h'](p).map(lambda x, y: (x, y-70 if y > 580 else y))
    return body + circumflex(p, 219, 784, True)


def comma(p, x):
    w = p.w
    s = Shape().M(x-w(78, 94), w(-211, -204))
    s.C(x-w(20, 31), -153, (1, .6), (.32, 1), .5, .56)
    s.C(x-w(55, 67), -109, (-3, 1), 'v', .55, .56)
    s.vh(x, w(-63, -58)).hv(x+w(53, 68), w(-120, -126), .58)
    return s.C(x-w(46, 57), w(-242, -246), 'v', (-1, -.5), .61, .5).move(4)


for ch, base, x in (
    ('Ș', 'S', 244), ('ș', 's', 246), ('Ț', 'T', 250), ('ț', 't', 294),
    ('Ģ', 'G', 263), ('Ķ', 'K', 250), ('ķ', 'k', 250), ('Ļ', 'L', 262),
    ('ļ', 'l', 311), ('Ņ', 'N', 250), ('ņ', 'n', 250), ('Ŗ', 'R', 252),
    ('ŗ', 'r', 192),
):
    G[ch] = lambda p, b=base, cx=x: G[b](p) + comma(p, cx)


@glyph('ģ')
def gcomma(p):
    return G['g'](p) + comma(p, 250).turn(500, 570).scale(1.09, 1.30, 250, 630)


for ch, base, x in (('Ş', 'S', 247), ('ş', 's', 248), ('Ţ', 'T', 250), ('ţ', 't', 296)):
    G[ch] = lambda p, b=base, cx=x: G[b](p).join(cedilla(p, cx))


def ogonek(p, edge, root, rounded=False):
    """At a flat foot the outside curve starts exactly at its right corner."""
    w = p.w
    x, y = (12, 58) if rounded else (0, 0)
    a, b = w(-112, -96), w(-184, -198)
    s = Shape().M(x, y).C(a, w(-136, -124), (-1, -.74), 'v', .51, .44)
    s.vh(w(-74, -65), w(-172, -159), .56, .6)
    s.frh(w(-12, -11), w(-145, -132), .42, .58, .52).L(w(7, 10), w(-197, -205))
    s.toh(w(-90, -88), w(-234, -244), .46, .5, .62).hv(b, w(-147, -142), .6)
    return s.C(-root, 42 if rounded else 0, 'v', (1, .74), .51, .48).move(edge)


for ch, base, edge, root in (
    ('Ą', 'A', (482, 489), (89, 123)), ('ą', 'a', (441, 455), (76, 107)),
    ('ų', 'u', (436, 452), (74, 102)), ('Ę', 'E', (449, 458), (84, 114)),
    ('Į', 'I', (426, 444), (84, 114)), ('į', 'i', (424, 442), (84, 114)),
    ('ę', 'e', (384, 384), (77, 101)), ('Ų', 'U', (354, 358), (76, 100)),
):
    G[ch] = lambda p, b=base, e=edge, r=root: G[b](p).join(
        ogonek(p, p.w(*e), p.w(*r), b in 'eU'))


def side(p, x, y):
    # A gently curved, narrow caron that reaches back towards the upright.
    w = p.w
    a = w(110, 137)
    return (Shape().M(0, 15).B(15, 75, 21, 148, 21, 227)
            .L(a, 236).B(a-6, 150, a-27, 62, w(49, 66), -5).move(x, y))


G['Ľ'] = lambda p: G['L'](p) + side(p, 250, 490)
G['ľ'] = lambda p: G['l'](p) + side(p, p.w(321, 319), 538)


@glyph('ť')
def tcaron(p):
    w = p.w
    body = G['t'](p).cut(Shape().box(w(393, 404), 420, 500, 570))
    return body + (Shape().M(329, 648).B(344, 688, 353, 730, 356, 770)
                   .L(w(440, 466), 778).B(w(432, 459), 718, 415, 678, w(376, 394), 630))


@glyph('ď')
def dcaron(p):
    # A slightly lighter, narrower d. Give the counter the width of each arch in m.
    w = p.w
    a, d = w(22, 11), w(335, 348)
    b, c = a+w(78, 102), d-w(76, 104)
    s = Shape().M(d, p.A).L(d, 0, c+w(11, 14), 0, c+w(5, 7), w(100, 92))
    s.toh(w(157, 149), -p.O, .38, .5, .74).hv(a, 255, .585, .575)
    s.vh(w(176, 169), p.XO, .575).frh(c, w(484, 492), .38, .74, .5).L(c, p.A-8)
    s.M(c, w(386, 384)).toh(181, p.XO-p.T, .38, .5, .74).hv(b, 262, .575)
    s.vh(w(171, 169), p.T-p.O, .585, .575).frh(c, w(206, 208), .38, .74, .5)
    a = w(395, 397)
    return s + (Shape().M(a, 556).B(a+10, 630, a+14, 699, a+14, 769)
                .L(w(475, 494), 777).B(w(472, 490), 696, w(461, 481), 614, w(439, 460), 540))
