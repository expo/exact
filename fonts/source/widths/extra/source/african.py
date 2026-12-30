"""Hooked and open letters for Hausa, Ewe and Yoruba, and three small letters of older spellings.

The hooks turn back at the shoulder like those of Ƙ and Ƴ. The open letters are other letters seen in a mirror."""
from pen import A, H, V, mirror, shift
from glyphs import CAP, CB, CL, CS, L, N0, O, S, X, bowl
from shared import put, raw
from cyrillic import hc
from latin import small_comma

SAME = {"Ɖ": "Đ", "ɛ": "ε", "ĸ": "к"}
LETTERS = "ŉſƁƆƊƐƑƒƔƘƙƲƳƴɓɔɖɗɣʋ"
RISE = CAP - CB                                      # the underside of a capital's top bar


def head(x, top, reach, drop):
    """Up the stem and back down with an open return like that of Ƙ."""
    r = x + reach
    return [(x, top - 192), V(x + 156, top, .59, .61), H(r, top - 142, .60, .60),
            (r, top - drop), (r - 84, top - drop), (r - 84, top - 142),
            V(x + (S + reach - 84) / 2, top - 90, .60, .60), H(x + S, top - 192, .59, .59)]


def curl(rest):
    """A stem whose top runs over to the left and hangs there, then the rest of the capital."""
    return [(CL, 0), (CL, RISE), H(CL - 76, 552, .6, .6), (CL - 76, 496), (CL - 162, 496), (CL - 162, 564), V(CL - 4, CAP, .6, .6)] + rest


def hooked(G):
    # the head of f
    put(G, "ſ", 258, [[(L, 0), (L, 596), V(L + 143, 784, .56, .56), A(L + 228, 773.5, 0, None),
                       (L + 228, 681), A(L + 168, 694, None, 180), H(N0, 597, .56, .56), (N0, 0)]])
    outer, white = bowl()
    put(G, "ɓ", 440.5, [[(L, 0)] + head(L, 798, 302, 178) + outer + [(L, 0)], white])
    _, (d, white) = raw(G, "d")
    dr, dl = d[0][0], d[1][0]
    roof = d.index((dl, X))
    put(G, "ɗ", dl + 248, [d[:roof + 1] + head(dl, 798, 286, 194) + [(dr, 0)], white])
    _, (y,) = raw(G, "y")
    r = y[0][0]
    arm = head(r - S, 734, 260, 180)
    put(G, "ƴ", r - S + 284, [[(r, 542)] + y[1:-2] + arm])

    # Keep the ascender of k and turn the rising diagonal over.
    _, (k,) = raw(G, "k")
    arm = [(271, 492), A(374, 582, 60, 0, .5, .6), H(490, 450, .6, .6), (490, 384),
           (410, 384), (410, 438), V(376, 490, .6, .6), A(330, 434, 180, 240, .6, .4)]
    put(G, "ƙ", 502, [k[:4] + arm + k[6:]])

    # the tail of j
    w, (f,) = raw(G, "f")
    x, r = f[0][0], f[-1][0]
    tail = [(r, -39), V(r - 157.5, -230, .56, .56), A(r - 234.5, -218, 180, None), (r - 234.5, -133),
            A(r - 174.5, -145, None, 0), H(x, -33, .60, .56)]
    put(G, "ƒ", w + 8, [shift(f[1:-1] + tail + [f[1]], 8)])
    tail = [(dr, -33), V(dl + 174.5, -145, .56, .60), A(dl + 234.5, -133, 0, None), (dl + 234.5, -218),
            A(dl + 157.5, -230, None, 180), H(dl, -39, .56, .56)]
    put(G, "ɖ", 452, [tail + d[2:-1] + [(dr, -33)], white])
    w, (f,) = raw(G, "F")
    r = CS
    tail = [(r, -34), V(r - 168, -230, .57, .57), A(r - 244, -219, 180, None, .5, .5), (r - 244, -132),
            A(r - 186, -143, None, 0, .5, .5), H(CL, -28, .60, .56)]
    put(G, "Ƒ", w, [f[1:-1] + tail + [f[1]]])

    # a curl at the shoulder of a capital
    for c, b in ("Ɓ", "B"), ("Ɗ", "D"):
        w, (body, *whites) = raw(G, b)
        put(G, c, w + 128, [shift(k, 128) for k in [curl(body[2:])] + whites])
    arm = [(CS, 390), (292, 612), A(420, 728, 61, 0, .5, .6), H(536, 606, .6, .6), (536, 540), (449, 540), (449, 594),
           V(416, 640, .6, .6), A(366, 580, 180, 247.7, .6, .4), (313, 450.5)]
    put(G, "Ƙ", 545, [[(CL, 0)] + hc(CL) + arm + [(517, 0), (380, 0), (238, 336), (CS, 233), (CS, 0)]])
    arm = [(247, 409), (318, 612), A(430, 728, 70.7, 0, .5, .6), H(552, 606, .6, .6), (552, 540), (465, 540), (465, 590),
           V(434, 638, .58, .58), A(386, 566, 180, 250.6, .58, .4), (287.5, 287)]
    put(G, "Ƴ", 558, [[(4.5, CAP), (147, CAP)] + arm + [(287.5, 0), (166.5, 0), (166.5, 287)]])


def opened(G):
    for c, b in ("Ɔ", "C"), ("ɔ", "c"), ("Ɛ", "3"):
        w, cs = raw(G, b)
        put(G, c, w, [mirror(k, w / 2) for k in cs])
    put(G, "ʋ", 441, [[(37, X), (149.5, X), (149.5, 230), V(226, 69, .62, .58), H(302, 264, .58, .62),
                       A(232, 440, 90, 142, .62, .5), (270, 536),
                       A(414, 264, 334, 270, .5, .6), V(222, -O, .60, .57), H(37, 228, .57, .60)]])
    put(G, "Ʋ", 520, [hc(43.5) + [(164.5, 296), V(264, 73.5, .60, .57), H(368, 350, .57, .60),
                                  V(310, 618, .61, .58), A(268, 586, 180, 235, .54, .54), (244, 680),
                                  A(326, 728, 48, 0, .55, .55), H(489, 350, .58, .61),
                                  V(254, -O, .60, .57), H(43.5, 288, .57, .60)]])


def gammas(G):
    """Two strokes that meet, and part again in a loop."""
    put(G, "ɣ", 389, [[(7, X), (133.5, X), (215, 206), (298, X), (382, X), (266, 92), A(312, -90, None, 270, .35, .6),
                       V(192, -228, .58, .58), H(74, -96, .58, .58), A(136, 76, 90, None, .6, .35)],
                      [(199, 40), A(145, -90, None, 270, .35, .6), V(192, -156, .58, .58), H(227, -92, .58, .58),
                       A(199, 40, 90, None, .6, .35)]])
    put(G, "Ɣ", 450, [[(4.5, CAP), (147, CAP), (247, 420), (354.5, CAP), (445.5, CAP), (308, 306),
                       A(364, 144, None, 270, .35, .6), V(222, -O, .58, .58),
                       H(84, 134, .58, .58), A(162, 306, 90, None, .6, .35)],
                      [(231, 264), A(162, 142, None, 270, .35, .6), V(222, 64, .58, .58), H(266, 142, .58, .58),
                       A(231, 264, 90, None, .6, .35)]])


def add(G, M):
    hooked(G)
    opened(G)
    gammas(G)
    w, cs = raw(G, "n")
    put(G, "ŉ", w + 122, [small_comma(76, 748, .80)] + [shift(k, 122) for k in cs])
