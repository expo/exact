"""Mathematical signs. They stand on the middle of the figures, as + does, with its strokes and its width."""
from pen import A, C, H, V, box, mirror, shift, turn
from glyphs import CAP
from shared import raw

SAME = {"\u2126": "Ω", "\u2206": "Δ"}
LETTERS = "¬∂∏∑√∞∫≈≠≤≥"
M, T = 336, 84                                       # the middle and the stroke of +


def add(G, MARKS):
    h = T / 2
    G["¬"] = 440, [[(40, M - h), (40, M + h), (400, M + h), (400, 162), (316, 162), (316, M - h)]]
    wave = [(38, 262), (38, 278), V(122, 394, .56, .56), C(176, 394, 252, 334, 296, 334), H(326, 388, .56, .56), (402, 388),
            (402, 372), V(318, 250, .56, .56), C(264, 250, 188, 316, 144, 316), H(114, 262, .56, .56)]
    G["≈"] = 440, [shift(wave, 0, 104), shift(wave, 0, -76)]
    G["≠"] = 440, G["="][1] + [[(98, 82), (252, 590), (342, 590), (188, 82)]]
    c = 404
    over = [(40, c + 212), (400, c + 44), (400, c - 44), (40, c - 212), (40, c - 114), (284, c), (40, c + 114)]
    G["≥"] = 440, [over, box(40, 0, 400, T)]
    G["≤"] = 440, [mirror(over, 220), box(40, 0, 400, T)]

    G["∞"] = 612, [shift(k, 34) for k in (
        [(0, M), V(136, M + 168, .61, .61), A(272, M + 68, 0, 306, .55, .5), A(408, M + 168, 54, 0, .5, .55), H(544, M, .61, .61),
         V(408, M - 168, .61, .61), A(272, M - 68, 180, 126, .55, .5), A(136, M - 168, 234, 180, .5, .55), H(0, M, .61, .61)],
        [(86, M), V(142, M - 90, .6, .6), A(222, M, 0, 57, .55, .5), A(142, M + 90, 123, 180, .5, .55), H(86, M, .6, .6)],
        [(458, M), V(402, M + 90, .6, .6), A(322, M, 180, 237, .55, .5), A(402, M - 90, 303, 0, .5, .55), H(458, M, .6, .6)])]
    G["√"] = 516, [shift(k, 14) for k in (
        [(0, 334), (0, 412), (132, 412), (216, 166), (348, 806), (490, 806), (490, 730), (410, 730), (258, 0), (154, 0), (52, 334)],)]
    s = 108                                          # ∫: the head of f and the tail of j on one stem
    top = [V(s + 45, 826, .56, .56), A(s + 118, 815, 0, None), (s + 118, 723), A(s + 62, 735, None, 180), H(s, 640, .56, .56)]
    foot = turn([(0, 634)] + top, s / 2, 332)
    G["∫"] = 380, [shift([(0, 634)] + top + foot, 136)]
    w, six = raw(G, "6")
    G["∂"] = w, [mirror(k, w / 2) for k in six]

    # sums and products are taller than the letters they come from
    top, low, bar = CAP + 60, -104, 84
    G["∑"] = 496, [[(24, low), (24, low + 78), (208, 338), (29, top - 76), (29, top), (462, top), (462, top - bar),
                    (180, top - bar), (350, 342), (166, low + bar), (474, low + bar), (474, low)]]
    G["∏"] = 572, [[(18, top), (554, top), (554, top - bar), (492, top - bar), (492, low), (378, low), (378, top - bar),
                    (194, top - bar), (194, low), (80, low), (80, top - bar), (18, top - bar)]]
