"""Cyrillic letters for Kazakh, Kyrgyz, Tatar and Tajik, made from the Slavic ones."""
from pen import A, H, V, box, shift
from glyphs import CB, CL, CS, K
from shared import put, raw
from cyrillic import BAR, hc

SAME = {"Ү": "Y", "һ": "h", "Ә": "Ə", "ә": "ə"}
LETTERS = "ҒғҖҗҚқҢңүҰұҲҳҶҷҺӢӣӨөӮӯ"


def footed(G, c, b, stem, foot, w):
    """c is b with the foot of ц or Ц: stem is where its last stroke leaves the bar, foot the right side of the foot."""
    _, cs = raw(G, b)
    wide, bar, deep = (88, CB, -148) if b.isupper() else (80, BAR, -126)
    put(G, c, w, cs + [[(stem, bar), (foot, bar), (foot, deep), (foot - wide, deep), (foot - wide, 0), (stem, 0)]])


def add(G, M):
    right = lambda c: max(s[0] for s in raw(G, c)[1][0] if isinstance(s, tuple))     # of the last stem or foot
    for c, b in ("ң", "н"), ("ҷ", "ч"), ("Ң", "H"), ("Ҷ", "Ч"):
        x = right(b)
        out = 58 if b.isupper() else 54
        footed(G, c, b, x - 40, x + out, x + out + (16 if b.isupper() else 14))
    for c, b in ("қ", "к"), ("ҳ", "x"), ("җ", "ж"), ("Қ", "K"), ("Ҳ", "X"), ("Җ", "Ж"):       # a slanted leg reaches out by itself
        x = right(b)
        out = 44 if b.isupper() else 42
        footed(G, c, b, x - 96, x + out, x + out + 10)

    # bars
    _, cs = raw(G, "Г")
    put(G, "Ғ", 436, [shift(k, 50) for k in cs + [box(CL - 86, 316, CS + 132, 400)]])
    _, cs = raw(G, "г")
    put(G, "ғ", 355, [shift(k, 34) for k in cs + [box(-22, 226, 256, 302)]])
    w, cs = raw(G, "Y")
    put(G, "Ұ", w, cs + [box(54, 152, 400, 234)])
    w, cs = raw(G, "γ")
    put(G, "ү", w, cs)                               # a glyph of its own: its neighbours are Cyrillic
    put(G, "ұ", w, cs + [box(48, -50, 357, 24)])
    w, cs = raw(G, "O")
    put(G, "Ө", w, cs + [box(100, 316, 480, 400)])
    w, cs = raw(G, "o")
    put(G, "ө", w, cs + [box(80, 229, 360, 303)])

    # The stance and stems of H, with a lower join than h.
    r = 469
    put(G, "Һ", 516, [[(CL, 0)] + hc(CL) + [(CS, 424), A(CS + 136, 480, 36, 0, .6, .5),
                       H(r, 282, .62, .62), (r, 0), (r - K, 0), (r - K, 260), V(CS + 90, 390, .62, .62),
                       A(CS, 338, 180, 222, .5, .6), (CS, 0)]])
    for c, b, x in ("ӣ", "и", 234), ("Ӣ", "И", 273.5), ("ӯ", "y", 222.5), ("Ӯ", "У", 236):
        w, cs = raw(G, b)
        put(G, c, w, cs + [shift(k, x, 160 * b.isupper()) for k in M["macron"]])
