"""The other European letters in the Latin script: their marks, and the letters no mark can make."""
from unicodedata import normalize
from pen import H, V, A, C, box, shift, turn, squeeze
from glyphs import (X, CAP, ASC, DESC, O, S, L, R, N0, N1, N2, NOTCH, K, CL, CS, CB, cut, arch, leaf, bowl, comma, accents)
from shared import raw, put, scaled, disc

UP = 160                                             # how far marks rise for capitals, as on the approved ones
# where a mark stands over each letter
MID = dict(a=219, e=219.5, n=227.5, o=221.5, u=222.5, y=222.5, c=202, g=216, s=191, r=184, z=184, w=307.5, i=96.75, j=96.75, h=97, l=97,
           A=238, E=218, I=109, N=272, O=291.5, U=264, Y=225, C=270, G=284, S=233, R=264, Z=227, W=352.5, H=258, J=186, L=109, T=212.5, D=268)
# and under it
FOOT = dict(k=236, K=284, l=142, L=209, n=228, N=272, r=97, R=276, s=190, S=232, t=152, T=212.5, G=288)
MARKS = {"\u0301": "acute", "\u0300": "grave", "\u0302": "circumflex", "\u0303": "tilde", "\u0304": "macron", "\u0306": "breve", "\u0307": "dotaccent", "\u0308": "dieresis",
         "\u030a": "ring", "\u030b": "hungarumlaut", "\u030c": "caron"}
ACCENTED = "ĀāĂăĆćĈĉĊċČčĎĒēĔĕĖėĚěĜĝĞğĠġĤĥĨĩĪīĬĭİĴĵĹĺŃńŇňŌōŎŏŐőŔŕŘřŚśŜŝŠšŤŨũŪūŬŭŮůŰűŴŵŶŷŸŹźŻżŽžẀẁẂẃẄẅỲỳ"
COMMA = "ĢĶķĻļŅņŖŗȘșȚț"


def marks():
    """Over x = 0, on the x-height, beside the approved ones in glyphs.accents()."""
    M = accents()
    M["caron"] = [turn(M["circumflex"][0], 0, 686)]
    M["macron"] = [box(-121, 640, 121, 722)]
    M["breve"] = [[(-131, 770), (-48, 770), A(0, 682, 276, 0, .56, .56), A(48, 770, 0, 84, .56, .56), (131, 770), A(0, 604, 268, 180, .58, .58), A(-131, 770, 180, 92, .58, .58)]]
    M["dotaccent"] = [disc(0, 688, 62)]
    stroke = [(-124, 604), (-70, 770), (30, 770), (-54, 604)]
    M["hungarumlaut"] = [stroke, shift(stroke, 126)]
    # narrower over i, I and j
    M["caron.i"] = [scaled(M["caron"][0], .82, 1)]; M["circumflex.i"] = [scaled(M["circumflex"][0], .82, 1)]
    M["macron.i"] = [box(-88, 640, 88, 722)]
    M["breve.i"] = [[(-104, 770), (-29, 770), A(0, 682, 276, 0, .5, .5), A(29, 770, 0, 84, .5, .5), (104, 770), A(0, 604, 268, 180, .58, .58), A(-104, 770, 180, 92, .58, .58)]]
    M["tilde.i"] = [[(-112, 616), (-112, 634), V(-52, 746, .56, .56), C(-14, 746, 22, 692, 44, 692), H(58, 742, .56, .56), (112, 742), (112, 724), V(54, 612, .56, .56), C(16, 612, -20, 668, -42, 668), H(-58, 616, .56, .56)]]
    # flatter over h and l
    M["circumflex.tall"] = [[(-112, 604), (-42, 738), (42, 738), (112, 604), (38, 604), (0, 674), (-38, 604)]]
    M["acute.tall"] = [[(-60, 604), (-4, 738), (100, 738), (12, 604)]]
    M["ogonek"] = [[(-46, 6), (40, 6), (40, 0), A(-14, -92, 222, 270, .6, .6), V(18, -142, .56, .56), A(62, -130, 0, None, .5, .5), (74, -206), A(-4, -232, None, 180, .5, .5), H(-118, -118, .58, .58), A(-46, 6, 90, 44, .55, .5)]]
    return M


def small_comma(x, top, k): return scaled(comma(0, 0), k, dx=x, dy=top - 60 * k)


def accented(G, M):
    for c in ACCENTED:
        b, m = normalize("NFD", c); m = MARKS[m]
        w, cs = raw(G, "ı" if b == "i" else b); x = MID[b]; y = UP if b.isupper() else 0
        if b == "j": cs = cs[:1]
        if b in "hl": m += ".tall"; y = 212
        elif b in "iIj" and m + ".i" in M: m += ".i"
        if b == "i": d = 113 - x; w = 226; cs = [shift(k, d) for k in cs]; x = 113      # room for the mark, as on î
        put(G, c, w, cs + [shift(k, x, y) for k in M[m]])
    for c in COMMA:
        b = normalize("NFD", c)[0]; w, cs = raw(G, b)
        put(G, c, w, cs + [small_comma(FOOT[b], -44, .72)])
    w, cs = raw(G, "g"); put(G, "ģ", w, cs + [turn(small_comma(MID["g"], 772, .72), MID["g"], 688)])


def joined(G, M):
    """Hooks and tails that grow out of the letter."""
    for c, x, y in (("ą", 352, 0), ("ę", 262, 0), ("ų", 370.5, 0), ("Ą", 449, 0), ("Ę", 349, 0), ("Į", 130, 0), ("Ų", 284, -4), ("į", 113.5, 0)):
        w, cs = raw(G, normalize("NFD", c)[0]); put(G, c, w, cs + [shift(M["ogonek"][0], x, y)])
    for c, x in ("Ş", 231), ("ş", 188), ("Ţ", 212.5), ("ţ", 184):
        w, cs = raw(G, normalize("NFD", c)[0]); put(G, c, w, cs + [shift(M["cedilla"][0], x)])


def beside(G):
    """An apostrophe beside a tall letter, and the Catalan dot."""
    w, cs = raw(G, "d"); put(G, "ď", 516, cs + [small_comma(473, 772, .70)])
    w, cs = raw(G, "l"); put(G, "ľ", 275, cs + [small_comma(229, 772, .70)])
    w, cs = raw(G, "t"); put(G, "ť", 303, cs + [small_comma(249, 778, .66)])
    w, cs = raw(G, "L"); put(G, "Ľ", w, cs + [small_comma(244, 722, .80)])
    w, cs = raw(G, "L"); put(G, "Ŀ", w, cs + [disc(292, 350, 62)])
    w, cs = raw(G, "l"); put(G, "ŀ", 326, cs + [disc(250, 316, 60)])


def barred(G):
    def bar(c, b, *parts, left=0, right=0):
        w, cs = raw(G, b); put(G, c, w + left + right, [shift(k, left) for k in cs + list(parts)])
    bar("đ", "d", box(208, 606, 440, 678))
    bar("ħ", "h", box(0, 606, 238, 678), left=2)
    for c in "ÐĐ": bar(c, "D", box(CL - 46, 319, CS + 104, 401), left=8)
    bar("Ħ", "H", box(CL - 44, 524, 468.5 + 44, 596), left=6, right=6)
    bar("Ŧ", "T", box(72, 290, 353, 372))
    bar("ŧ", "t", box(8, 230, 254, 304))
    bar("Ł", "L", [(CL - 50, 246), (CL - 50, 338), (CS + 92, 482), (CS + 92, 390)], left=6)
    bar("ł", "l", [(L - 43, 310), (L - 43, 396), (N0 + 47, 548), (N0 + 47, 462)], left=4)


def letters(G):
    w, (i, d) = raw(G, "i"); _, js = raw(G, "j")
    put(G, "ĳ", 2 * w + 4, [i, d] + [shift(k, w + 4) for k in js])
    _, cs = raw(G, "I"); w, js = raw(G, "J"); put(G, "Ĳ", w + 222, cs + [shift(k, 222) for k in js])

    r = N2 - N0                                      # j's hook, on the right stem of n
    hook = [(N2, -39), V(-4 + r, -230, .56, .56), A(-81 + r, -218, 180, None), (-81 + r, -133), A(-21 + r, -145, None, 0), H(N1, -33, .60, .56)]
    put(G, "ŋ", N2 + R, [[(L, 0), (L, X), (N0, X)] + arch(N0, N2) + hook + leaf(N0, N1) + [(N0, 0)]])
    put(G, "Ŋ", 544, [[(45.5, 0), (45.5, CAP), (163.5, CAP), (408, 222), (408, CAP), (498.5, CAP), (498.5, -34), V(330, -230, .57, .57), A(254, -219, 180, None, .5, .5), (254, -132), A(312, -143, None, 0, .5, .5), H(392.5, -28, .60, .56), (392.5, 0), (136, 513), (136, 0)]])

    outer, white = bowl()
    put(G, "þ", 440.5, [[(L, DESC)] + cut(L) + outer + [(N0, 0), (N0, DESC)], white])
    d = -124                                         # the bowl of P, let down its stem
    outer = [(CL, 0)] + cut(CL, K, 724, 42) + [(CS, CAP + d), (271, CAP + d), H(467, 508 + d, .58, .56), A(CS, 225 + d, 270, 187, .60, .56), (CS, 0)]
    white = [(CS, 307 + d), A(343, 498 + d, 8, 90, .56, .56), V(253, CAP - CB + d, .58, .56), (CS, CAP - CB + d)]
    put(G, "Þ", 484.5, [squeeze(k, CS, 344, 2) for k in (outer, white)])

    put(G, "ð", 446, [[(92, 706), (126, 790), A(420, 300, 340, 270, .62, .60), V(222, -O, .60, .57), H(27, 236, .57, .60), V(204, 484, .60, .57), A(302, 440, 0, 318, .5, .5), A(92, 706, 108, 160, .60, .5)],
                      [(144, 234), V(221, 67, .62, .57), H(303, 240, .57, .62), V(222, 408, .62, .57), H(144, 234, .57, .62)],
                      [(140, 560), (106, 626), (374, 774), (408, 708)]])
    put(G, "ẞ", 551, [[(CL, 0), (CL, 474), V(286, CAP + O, .58, .57), A(486, 662, 0, None, .5, .5), (486, 612), (352, 440), A(520, 214, 346, 270, .60, .58), V(304, -O, .58, .57), A(212, 4, 180, None, .5, .5), (212, 102), A(290, 77, None, 0, .5, .5),
                       H(397, 206, .57, .57), V(226, 350, .57, .56), (226, 428), (352, 596), A(278, 636, None, 180, .5, .5), H(CS, 474, .57, .58), (CS, 0)]])
    w, cs = raw(G, "e"); put(G, "ə", w, [turn(k, w / 2 + 2, X / 2) for k in cs])
    put(G, "Ə", 582, [[(31, 418), (424, 418), A(266, 640.5, 97, 180, .58, .58), A(58, 562, 180, None, .5, .5), (58, 668), A(284, CAP + O, None, 0, .5, .5), H(551, 360, .57, .585), V(290, -O, .585, .57), H(31, 340, .57, .585)],
                      [(425, 334), (155, 334), V(290, 75.5, .60, .57), A(425, 334, 0, 84, .57, .60)]])


def add(G):
    M = marks()
    accented(G, M); joined(G, M); beside(G); barred(G); letters(G)
    return M
