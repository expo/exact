"""Cyrillic for the Slavic languages: straight stems, the k's arms, and one low bowl that eight letters share."""
from pen import H, V, A, C, box, oval, shift, mirror
from glyphs import X, CAP, ASC, DESC, O, S, L, R, N0, N1, N2, BAR, K, CL, CS, CB, cut, arch, leaf
from shared import raw, put

# Letters with the shape of one that is already drawn.
SAME = dict(zip("АВЕЅІЈКМНОРСТХЁЀЇаеоросхуѕіјёѐїћ", "ABESIJKMHOPCTXËÈÏaeopocxysijëèïħ"))

M = 146                                              # white between two straight stems
A0, A1 = N0 + M, N0 + M + S                          # right stem of н п ц
MID, LOW = 307, 229                                  # crossbar of н
CM = 188                                             # white of П
P0, P1 = CS + CM, CS + CM + K
hc = lambda x, w=K: cut(x, w, 724, 42)


def tail(x, wide=80, bar=BAR, deep=-126, out=54):
    """The foot of ц щ, hanging from the bar beyond a stem that ends at x."""
    return [(x, bar), (x + out, bar), (x + out, deep), (x + out - wide, deep), (x + out - wide, 0)]


def leg(x, r, top=X, bar=BAR, s=S, t=78):
    """л: a light leg that swings out to the left, a level roof, a strong stem."""
    return [(8, -6), (8, bar + 1), A(x, top - 160, 7, 88, .60, .52), (x, top), (r, top), (r, 0), (r - s, 0), (r - s, top - bar), (x + t, top - bar), (x + t, top - 200), A(32, -10, 269, 171, .62, .62)]


def soft(x, r, t=318, bar=71, s=S):
    """The low bowl of ь beside a stem that ends at x; r is its right edge, t its roof."""
    k = t / 2; m = k - bar
    return ([(x, t), (r - k - 6, t), H(r, k + 1, .58, .57), V(r - k - 10, 0, .57, .58)],
            [(x, t - bar), (x, bar), (r - s - m + 8, bar), H(r - s, k + 1, .57, .57), V(r - s - m + 12, t - bar, .57, .57)])


def small(G):
    flat = [(L, 0), (L, X), (N0, X)]
    put(G, "н", A1 + L, [flat + [(N0, MID), (A0, MID), (A0, X), (A1, X), (A1, 0), (A0, 0), (A0, LOW), (N0, LOW), (N0, 0)]])
    put(G, "п", A1 + L, [[(L, 0), (L, X), (A1, X), (A1, 0), (A0, 0), (A0, X - BAR), (N0, X - BAR), (N0, 0)]])
    a, b = A0 + 15, A1 + 15
    put(G, "и", b + L, [flat + [(N0, 188), (a, X), (b, X), (b, 0), (a, 0), (a, 342), (N0, 0)]])
    put(G, "г", 321, [[(L, 0), (L, X), (312, X), (312, X - BAR), (N0, X - BAR), (N0, 0)]])
    put(G, "ґ", 321, [[(L, 0), (L, X), (232, X), (232, X + 104), (312, X + 104), (312, X - BAR), (N0, X - BAR), (N0, 0)]])
    put(G, "т", 356, [[(12, X), (344, X), (344, X - BAR), (178 + S / 2, X - BAR), (178 + S / 2, 0), (178 - S / 2, 0), (178 - S / 2, X - BAR), (12, X - BAR)]])
    put(G, "м", 578, [[(L, 0), (L, X), (160, X), (290, 196), (418, X), (537, X), (537, 0), (425, 0), (425, 352), (302, 0), (246, 0), (124, 346), (124, 0)]])
    well = flat + [(N0, BAR), (A0, BAR), (A0, X), (A1, X)]
    put(G, "ц", A1 + 68, [well + tail(A1) + [(L, 0)]])
    m = (L + A1) / 2
    put(G, "џ", A1 + L, [well + [(A1, 0), (m + 42, 0), (m + 42, -126), (m - 42, -126), (m - 42, 0)]])
    s, w = 109, 128; x = [L + i * (s + w) for i in range(3)]
    comb = [(x[0], 0), (x[0], X), (x[0] + s, X), (x[0] + s, BAR), (x[1], BAR), (x[1], X), (x[1] + s, X), (x[1] + s, BAR), (x[2], BAR), (x[2], X), (x[2] + s, X)]; e = x[2] + s
    put(G, "ш", e + L, [comb + [(e, 0)]]); put(G, "щ", e + 68, [comb + tail(e)])
    put(G, "ч", 444, [[(37, X), (149.5, X), (149.5, 352), V(224, 258, .60, .58), A(290.5, 278, 0, None, .5, .5), (290.5, X), (403, X), (403, 0), (290.5, 0), (290.5, 196), A(194, 172, None, 180, .5, .5), H(37, 344, .60, .60)]])
    put(G, "л", 434, [leg(100, 393)])
    put(G, "д", 432, [[(12, -126), (12, BAR), (50, BAR), (118, X), (366, X), (366, BAR), (420, BAR), (420, -126), (340, -126), (340, 0), (92, 0), (92, -126)], [(134, BAR), (366 - S, BAR), (366 - S, X - BAR), (190, X - BAR)]])

    arms = [(139.5, X), (235.5, X), (120.5, 338.5), (274, 0), (148.5, 0), (55, 240)]      # of k, from the stem
    put(G, "к", 433, [flat + [(N0, 290)] + [(N0 + x, y) for x, y in arms] + [(N0, 158), (N0, 0)]])
    q, h = .89, 51; c = 7 + arms[3][0] * q + h
    right = [(h, 284)] + [(h + x * q, y) for x, y in arms] + [(h, 164)]
    put(G, "ж", 2 * c, [[(c - h, 0)] + [(c - x, y) for x, y in reversed(right)] + [(c - h, X), (c + h, X)] + [(c + x, y) for x, y in right] + [(c + h, 0)]])

    body, white = soft(N0, 380); put(G, "ь", 407, [flat + body + [(L, 0)], white])
    body, white = soft(210.5, 430); put(G, "ъ", 457, [[(12, X), (210.5, X)] + body + [(98, 0), (98, X - BAR), (12, X - BAR)], white])
    body, white = soft(N0, 358); put(G, "ы", 562, [flat + body + [(L, 0)], white, box(408.5, 0, 521, X)])
    a, b = N0 + 134, N0 + 134 + S
    body, white = soft(b, a + 326); put(G, "њ", a + 353, [flat + [(N0, 318), (a, 318), (a, X), (b, X)] + body + [(a, 0), (a, 247), (N0, 247), (N0, 0)], white])
    lj = leg(98, 372); body, white = soft(372, 372 - S + 326); i = lj.index((372, X)); put(G, "љ", 372 - S + 353, [lj[:i + 1] + body + lj[i + 2:], white])
    put(G, "в", 427, [[(L, 0), (L, X), (232, X), H(377, 396, .58, .56), A(310, 283, 270, 206, .58, .5), A(401, 150, 338, 270, .58, .56), V(236, 0, .56, .58)],
                      [(N0, 310), A(266, 384, 2, 90, .62, .58), V(206, X - 72, .56, .56), (N0, X - 72)], [(N0, 70), (222, 70), H(287, 155, .57, .57), V(224, 240, .57, .57), (N0, 240)]])
    put(G, "з", 386, [[(31, 508), A(178, X + O, None, 0, .5, .5), H(338, 402, .57, .56), A(272, 284, 270, 210, .57, .5), A(360, 150, 336, 270, .57, .56), V(178, -O, .56, .57), A(19, 22, 180, None, .5, .5), (19, 114), A(152, 65, None, 0, .5, .5), H(246, 156, .57, .57), V(158, 238, .56, .56),
                       (86, 238), (86, 310), (152, 310), H(226, 390, .56, .56), V(154, 465, .57, .57), A(31, 419, 180, None, .5, .5)]])
    put(G, "я", 439.5, [[(286, 0), (286, 182), (232, 182), (134, 0), (7, 0), (126, 205), A(20, 364, 155, 90, .5, .57), V(196, X, .57, .58), (398.5, X), (398.5, 0)], [(286, X - 74), (212, X - 74), H(131, 357, .57, .57), V(208, 256, .57, .57), (286, 256)]])

    _, (c,) = raw(G, "c")
    put(G, "є", 372, [c, box(100, 229, 292, 303)]); put(G, "э", 372, [mirror(c, 186), box(80, 229, 272, 303)])
    put(G, "ю", 590, [box(L, 0, N0, X), box(N0 - 8, 228, 236, 306), oval(209, -O, 563, X + O, .57, kv=.60), oval(322, 67, 450, 463, .57, hole=True, kv=.62)])
    put(G, "б", 444, [[(27, 300), A(214, 674, 90, 8, .62, .62), A(376, 772, 8, 60, .5, .5), (376, 662), A(240, 580, 238, 187, .5, .5), A(137, 452, 187, 252, .60, .5), A(238, 512, None, 0, .5, .5), H(417.5, 254, .57, .60), V(221, -O, .60, .57), H(27, 300, .57, .60)],
                      oval(142, 67, 302.5, 434, .57, hole=True, kv=.61)])
    put(G, "ф", 630, [[(27, 263), V(214, X, .60, .57), (264, X)] + cut(264, 102) + [(366, X), (416, X), H(603, 267, .57, .60), V(416, 0, .60, .57), (366, 0), (366, DESC), (264, DESC), (264, 0), (214, 0), H(27, 263, .57, .60)],
                      [(137, 264), V(216, 74, .62, .57), (264, 74), (264, X - 74), (216, X - 74), H(137, 264, .57, .62)], [(493, 266), V(414, X - 74, .62, .57), (366, X - 74), (366, 74), (414, 74), H(493, 266, .57, .62)]])
    r = N2 - N0                                      # ђ is ћ with the tail of j
    hook = [(N2, -39), V(-4 + r, -230, .56, .56), A(-81 + r, -218, 180, None), (-81 + r, -133), A(-21 + r, -145, None, 0), H(N1, -33, .60, .56)]
    put(G, "ђ", N2 + R + 2, [shift(k, 2) for k in [[(L, 0)] + cut(L) + [(N0, 403)] + arch(N0, N2) + hook + leaf(N0, N1) + [(N0, 0)], box(0, 606, 238, 678)]])


def big(G):
    T = CAP - CB; stem = [(CL, 0)] + hc(CL)
    put(G, "П", P1 + CL, [[(CL, 0), (CL, CAP), (P1, CAP), (P1, 0), (P0, 0), (P0, T), (CS, T), (CS, 0)]])
    a = CS + 210; put(G, "И", a + K + CL, [[(CL, 0), (CL, CAP), (CS, CAP), (CS, 230), (a, CAP), (a + K, CAP), (a + K, 0), (a, 0), (a, 486), (CS, 0)]])
    put(G, "Г", 386, [[(CL, 0), (CL, CAP), (374, CAP), (374, T), (CS, T), (CS, 0)]])
    put(G, "Ґ", 386, [[(CL, 0), (CL, CAP), (288, CAP), (288, CAP + 118), (374, CAP + 118), (374, T), (CS, T), (CS, 0)]])
    well = stem + [(CS, CB), (P0, CB)] + hc(P0); t = lambda x: tail(x, 88, CB, -148, 58)
    put(G, "Ц", P1 + 74, [well + t(P1)])
    m = (CL + P1) / 2; put(G, "Џ", P1 + CL, [well + [(P1, 0), (m + 45, 0), (m + 45, -148), (m - 45, -148), (m - 45, 0)]])
    s, w = 117, 147; x = [CL + i * (s + w) for i in range(3)]; e = x[2] + s
    comb = [(CL, 0)] + hc(x[0], s) + [(x[0] + s, CB), (x[1], CB)] + hc(x[1], s) + [(x[1] + s, CB), (x[2], CB)] + hc(x[2], s)
    put(G, "Ш", e + CL, [comb + [(e, 0)]]); put(G, "Щ", e + 74, [comb + t(e)])
    put(G, "Ч", 526, [hc(44) + [(165, 462), V(264, 344, .60, .58), A(357, 372, 0, None, .5, .5)] + hc(357) + [(478, 0), (357, 0), (357, 280), A(228, 248, None, 180, .5, .5), H(44, 450, .60, .60)]])
    put(G, "Л", 504, [leg(120, 456.5, CAP, CB, K, 88)])
    put(G, "Д", 518, [[(12, -148), (12, CB), (58, CB), (146, CAP), (446, CAP), (446, CB), (506, CB), (506, -148), (418, -148), (418, 0), (100, 0), (100, -148)], [(150, CB), (446 - K, CB), (446 - K, T), (226, T)]])
    arms = [(199.5, CAP), (306, CAP), (144.5, 450.5), (348.5, 0), (211.5, 0), (69.5, 336)]     # of K
    q, h = .88, 55.5; c = 7 + arms[3][0] * q + h
    right = [(h, 383)] + [(h + x * q, y) for x, y in arms] + [(h, 240)]
    put(G, "Ж", 2 * c, [[(c - h, 0)] + [(c - x, y) for x, y in reversed(right)] + [(c - h, CAP), (c + h, CAP)] + [(c + x, y) for x, y in right] + [(c + h, 0)]])

    low = lambda x, r, t=424: soft(x, r, t, CB - 5, K)
    body, white = low(CS, 464)
    put(G, "Б", 488, [[(CL, 0), (CL, CAP), (420, CAP), (420, T), (CS, T)] + body, white]); put(G, "Ь", 488, [stem + body, white])
    body, white = low(239, 527); put(G, "Ъ", 551, [[(13, CAP), (239, CAP)] + body + [(118, 0), (118, T), (13, T)], white])
    body, white = low(CS, 444); put(G, "Ы", 663, [stem + body, white, [(495, 0)] + hc(495) + [(616, 0)]])
    a = CS + 168; b = a + K
    body, white = low(b, a + 402, 407); put(G, "Њ", a + 426, [stem + [(CS, 407), (a, 407)] + hc(a) + body + [(a, 0), (a, 326), (CS, 326), (CS, 0)], white])
    lj = leg(116, 434, CAP, CB, K, 86); body, white = low(434, 434 - K + 402, 407); i = lj.index((434, CAP)); put(G, "Љ", 434 - K + 426, [lj[:i + 1] + body + lj[i + 2:], white])
    put(G, "З", *raw(G, "3"))
    w, cs = raw(G, "R"); put(G, "Я", w, [mirror(k, w / 2) for k in cs])
    w, (c,) = raw(G, "C"); put(G, "Є", w, [c, box(110, 316, 384, 400)]); put(G, "Э", w, [mirror(c, w / 2), box(w - 384, 316, w - 110, 400)])
    put(G, "Ю", 736, [stem + [(CS, 0)], box(CS - 8, 316, 262, 402), oval(226, -O, 705, CAP + O, .57, kv=.585), oval(349, 75.5, 582, 640.5, .57, hole=True, kv=.60)])
    a, b, t, u = 285, 399, 640, 78
    put(G, "Ф", 684, [[(31, 356), V(248, t, .60, .57), (a, t)] + hc(a, b - a) + [(b, t), (436, t), H(653, 362, .57, .60), V(436, u, .60, .57), (b, u), (b, 0), (a, 0), (a, u), (248, u), H(31, 356, .57, .60)],
                      [(151, 357), V(250, u + 82, .62, .57), (a, u + 82), (a, t - 82), (250, t - 82), H(151, 357, .57, .62)], [(533, 361), V(434, t - 82, .62, .57), (b, t - 82), (b, u + 82), (434, u + 82), H(533, 361, .57, .62)]])
    put(G, "У", 459, [[(4.5, CAP), (145, CAP), (262, 326), (363, CAP), (454, CAP), (313, 196), A(150, -O, 255, 180, .60, .60), A(48, 4, 180, None, .5, .5), (48, 104), A(122, 86, None, 0, .5, .5), A(200, 180, 0, 68, .60, .55)]])

    top = [(14, CAP), (404, CAP), (404, T), (239, T), (239, 390), A(354, 444, 47, 0, .56, .56), H(498, 270, .62, .60)]
    back = [(377, 252), V(320, 354, .62, .60), A(239, 306, 180, 228, .56, .5), (239, 0), (118, 0), (118, T), (14, T)]
    put(G, "Ћ", 538, [top + [(498, 0), (377, 0)] + back])
    put(G, "Ђ", 538, [top + [(498, -26), V(330, -218, .57, .57), A(258, -207, 180, None, .5, .5), (258, -118), A(314, -130, None, 0, .5, .5), H(377, -16, .60, .56)] + back])


def marked(G, M):
    for c, b, m, x in (("й", "и", "breve", 234), ("ѝ", "и", "grave", 234), ("ў", "y", "breve", 222.5), ("ѓ", "г", "acute", 180), ("ќ", "к", "acute", 236),
                       ("Й", "И", "breve", 273.5), ("Ѝ", "И", "grave", 273.5), ("Ў", "У", "breve", 236), ("Ѓ", "Г", "acute", 216), ("Ќ", "K", "acute", 286)):
        w, cs = raw(G, b); put(G, c, w, cs + [shift(k, x, 160 if c.isupper() else 0) for k in M[m]])


def add(G, M):
    small(G); big(G); marked(G, M)
