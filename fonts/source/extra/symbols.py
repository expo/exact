"""Punctuation, signs, money and accents."""
from math import cos, radians, sin

from extra.outline import box, flip, Hole, scale, shift, turn
from extra.parts import CAP, HC, O, S, SC, X


def symbols(sheet):
    glyph = sheet.glyph

    def disc(cx, cy, d):
        r = d / 2
        return [(cx - r, cy, 90), .5523, (cx, cy + r, 0), .5523, (cx + r, cy, -90), .5523, (cx, cy - r, 180), .5523]

    D = 166
    glyph("period", [disc(76, 68, D)], 48, 48)
    glyph("ellipsis", [disc(76, 68, D), disc(76 + 246, 68, D), disc(76 + 492, 68, D)], 48, 48)
    glyph("colon", [disc(76, 68, D), disc(76, 450, D)], 52, 52)
    glyph("colon.num", [disc(76, 167, D), disc(76, 549, D)], 52, 52)
    comma = [(2, 68, 90), .5523, (78, 144, 0), (.56, .6), (164, 44, -90), (.5, .5), (50, -152, 228, None), (0, -104, None, 48), (.5, .5), (66, -6, 66, 186), (.4, .5523)]
    glyph("comma", [comma], 44, 48)
    glyph("semicolon", [comma, disc(80, 450, D)], 44, 52)
    Q = CAP + 12 - 144
    glyph("quoteright", [shift(comma, 0, Q)], 40, 36)
    glyph("quoteleft", [turn(shift(comma, 0, Q), 82, 566)], 36, 40)
    glyph("quotedblright", [shift(comma, 0, Q), shift(comma, 214, Q)], 40, 36)
    glyph("quotedblleft", [turn(shift(comma, x, Q), 189, 566) for x in (0, 214)], 36, 40)
    glyph("quotesinglbase", [comma], 44, 48)
    glyph("quotedblbase", [comma, shift(comma, 214)], 44, 48)
    tick = [(0, CAP), (138, CAP), (114, 452), (24, 452)]
    glyph("quotesingle", [tick], 48, 48)
    glyph("quotedbl", [tick, shift(tick, 204)], 48, 48)
    glyph("exclam", [disc(76, 68, D), [(-4, CAP), (156, CAP), (130, 236), (22, 236)]], 58, 60)
    glyph("question", [disc(196, 68, D), [(0, 684, None, 16), (.5, .5), (216, CAP + O, 0), (.6, .6), (442, 571, -90), (.71, .48), (263, 236, -102, None), (133, 236, None, 82), (.76, .45),
          (292, 556, 90), (.6, .6), (188, 636, 180), (.5, .5), (0, 580, 200, None)]], 24, 30)
    for name, below in (("exclam", 60), ("question", 24)):       # their dots stand at the x-height
        glyph(name + "down", [turn(c, 0, 261) for c in sheet.glyphs[name][0]], below, below)
    glyph("hyphen", [box(0, 226, 260, 322)], 40, 40)
    glyph("endash", [box(0, 226, 460, 322)], 40, 40)
    glyph("emdash", [box(0, 226, 800, 322)], 40, 40)
    glyph("underscore", [box(0, -130, 500, -50)], 0, 0)
    glyph("bullet", [disc(130, 274, 260)], 60, 60)
    glyph("periodcentered", [disc(76, 274, D)], 48, 48)
    glyph("bar", [box(0, -170, 96, 830)], 90, 90)
    glyph("slash", [[(0, -90), (104, -90), (386, 790), (282, 790)]], 14, 14)
    glyph("backslash", [[(0, 790), (104, 790), (386, -90), (282, -90)]], 14, 14)
    par = [(160, 800), (.5, .6), (0, 330, 270), (.6, .5), (160, -140, None, None), (252, -140), (.5, .6), (130, 324, 90), (.6, .5), (252, 800)]
    par = [(150, 806, None, 236), (.5, .55), (0, 332, 270), (.55, .5), (150, -142, 304, None), (262, -142, None, 122), (.5, .55), (128, 332, 90), (.55, .5), (262, 806, 58, None)]
    glyph("parenleft", [par], 46, 18)
    glyph("parenright", [turn(par, 131, 332)], 18, 46)
    glyph("bracketleft", [[(0, -142), (0, 806), (238, 806), (238, 722), (124, 722), (124, -58), (238, -58), (238, -142)]], 66, 22)
    glyph("bracketright", [turn(sheet.glyphs["bracketleft"][0][0], 119, 332)], 22, 66)
    brace = [(286, 806), (234, 806, 180), (.6, .6), (84, 660, -90), (84, 500, -90), (.6, .6), (0, 376, 188, None), (0, 288, None, -8), (.6, .6), (84, 164, -90), (84, 4, -90), (.6, .6), (234, -142, 0), (286, -142),
             (286, -58), (258, -58, 180), (.6, .6), (206, 0, 90), (206, 184, 90), (.6, .6), (118, 332, 156, 24), (.6, .6), (206, 480, 90), (206, 664, 90), (.6, .6), (258, 722, 0), (286, 722)]
    glyph("braceleft", [brace], 26, 26)
    glyph("braceright", [turn(brace, 143, 332)], 26, 26)

    angle = [(0, 262), (138, 456), (258, 456), (128, 262), (258, 68), (138, 68)]
    for name, marks in (("guilsingl", [angle]), ("guillemot", [angle, shift(angle, 188)])):
        glyph(name + "left", marks, 40, 38)
        glyph(name + "right", [flip(c, 129) for c in marks], 38, 40)

    # arithmetic sits on the middle of the figures
    m, t, w = 336, 96, 468
    c = w / 2; h = t / 2
    glyph("plus", [[(0, m - h), (0, m + h), (c - h, m + h), (c - h, m + c), (c + h, m + c), (c + h, m + h), (w, m + h), (w, m - h), (c + h, m - h), (c + h, m - c), (c - h, m - c), (c - h, m - h)]], 48, 48)
    glyph("minus", [box(0, m - h, w, m + h)], 48, 48)
    glyph("plusminus", [shift(sheet.glyphs["plus"][0][0], 0, 54), box(0, 0, w, t)], 48, 48)
    glyph("equal", [box(0, m + 46, w, m + 46 + t), box(0, m - 46 - t, w, m - 46)], 48, 48)
    glyph("divide", [box(0, m - h, w, m + h), disc(c, m + 180, 136), disc(c, m - 180, 136)], 48, 48)
    q = 68; e = 186
    glyph("multiply", [[(c, m + q), (c + e, m + q + e), (c + e + q, m + e), (c + q, m), (c + e + q, m - e), (c + e, m - e - q), (c, m - q), (c - e, m - e - q), (c - e - q, m - e), (c - q, m), (c - e - q, m + e), (c - e, m + e + q)]], 40, 40)
    glyph("greater", [[(0, m + 234), (0, m + 126), (328, m), (0, m - 126), (0, m - 234), (w, m - 52), (w, m + 52)]], 48, 48)
    glyph("less", [flip(sheet.glyphs["greater"][0][0], c)], 48, 48)
    glyph("asciitilde", [[(0, 268), (0, 292, 90), (.6, .6), (132, 420, 0), (.5, .5), (246, 372, -28), (.5, .5), (322, 344, 0), (.6, .6), (372, 412, 90, None), (462, 412), (462, 388, -90), (.6, .6), (330, 252, 180), (.5, .5), (216, 300, 152), (.5, .5), (140, 328, 180), (.6, .6), (90, 268, 270, None)]], 48, 48)
    glyph("asciicircum", [[(0, 400), (166, CAP), (274, CAP), (440, 400), (334, 400), (220, 622), (106, 400)]], 30, 30)

    # --------------------------------------------------------------- & @ # % * and money
    glyph("ampersand", [
        [(668, 0), (494, 0), (438, 62, None, 218), (.5, .5), (234, -O, 180), (.6, .6), (-10, 184, 90), (.6, .5), (156, 398, 38, 124), (.5, .6), (98, 562, 90), (.6, .6), (288, CAP + O, 0), (.6, .6),
         (468, 574, -90), (.6, .5), (330, 402, 214, -49), (482, 228, None, 58), (.5, .5), (520, 386, 86, None), (646, 386, None, -96), (.5, .5), (572, 122, 236, None)],
        Hole([(386, 130, None, 222), (.5, .5), (258, 82, 180), (.6, .6), (138, 192, 90), (.6, .5), (226, 322, 40, None)]),
        Hole([(262, 462, 216, 128), (.5, .6), (226, 562, 90), (.6, .6), (286, 642, 0), (.6, .6), (340, 572, -90), (.6, .5)]),
    ], 34, 10)
    glyph("at", [
        [(664, -66, None, 206), (.5, .5), (440, -158, 180), (.6, .6), (0, 276, 90), (.6, .6), (452, 728, 0), (.6, .6), (872, 334, -90), (.6, .6), (696, 82, 180), (.6, .5), (576, 168, 122, 228), (.5, .5), (416, 82, 180), (.6, .6), (226, 288, 90), (.6, .6), (424, 508, 0), (678, 508), (660, 214, -90), (.6, .6), (704, 158, 0), (.6, .6), (790, 336, 90), (.6, .6), (448, 650, 180), (.6, .6),
         (86, 280, 270), (.6, .6), (446, -80, 0), (.5, .5), (664, 6, 22, None)],
        Hole([(566, 430), (556, 268, None, 252), (.6, .6), (426, 158, 180), (.6, .6), (330, 292, 90), (.6, .6), (446, 430, 0)]),
    ], 44, 44)
    glyph("numbersign", [box(16, 432, 566, 512), box(0, 204, 550, 284), [(92, 0), (182, 0), (270, CAP), (180, CAP)], [(296, 0), (386, 0), (474, CAP), (384, CAP)]], 26, 26, True)
    ring = [[(0, 178, 90), (.6, .6), (156, 370, 0), (.6, .6), (300, 192, -90), (.6, .6), (144, 0, 180), (.6, .6)],
            Hole([(88, 196, 270), (.6, .6), (156, 66, 0), (.6, .6), (212, 174, 90), (.6, .6), (144, 304, 180), (.6, .6)])]
    glyph("percent", [shift(c, 0, 358) for c in ring] + [shift(c, 480, -O) for c in ring] + [[(148, -O), (238, -O), (632, CAP + O), (542, CAP + O)]], 34, 34)
    def spoke(a):
        u = (cos(radians(a)), sin(radians(a))); v = (-u[1], u[0])
        return [(200 + u[0] * r + v[0] * w, 536 + u[1] * r + v[1] * w) for r, w in ((-14, -26), (-14, 26), (196, 50), (196, -50))]
    glyph("asterisk", [spoke(a) for a in (90, 162, 234, 306, 18)], 28, 28, True)
    glyph("dollar", sheet.glyphs["S"][0] + [box(238, 640, 326, 822), box(224, -106, 312, 60)], 34, 32, True)
    euro = [(586, 142), (586, 34, None, 203), (.5, .5), (372, -O, 180), (.6, .6), (56, 344, 90), (.6, .6), (366, CAP + O, 0), (.5, .5), (586, 684, -18, None), (586, 572, None, 156), (.5, .5),
            (394, 634, 180), (.6, .6), (56 + SC, 374, 270), (.6, .6), (396, 82, 0), (.5, .5), (586, 142, 25, None)]
    glyph("Euro", [euro, box(0, 392, 446, 468), box(0, 252, 416, 328)], 22, 22, True)
    glyph("sterling", [[(0, 0), (0, HC), (78, HC), (78, 296), (0, 296), (0, 378), (78, 378), (78, 520, 90), (.6, .6), (308, CAP + O, 0), (.5, .5), (478, 692, -15, None), (478, 584, None, 160), (.5, .5),
                        (332, 634, 180), (.6, .6), (78 + SC, 516, 270), (78 + SC, 378), (392, 378), (392, 296), (78 + SC, 296), (78 + SC, HC), (500, HC), (500, 0)]], 28, 28)
    glyph("yen", sheet.glyphs["Y"][0] + [box(72, 262, 508, 340), box(72, 116, 508, 194)], 8, 8, True)
    glyph("degree", [disc(140, 588, 280), Hole(disc(140, 588, 132))], 34, 34)
    glyph("copyright", [disc(380, 358, 760), Hole(disc(380, 358, 628)),
        [(540, 254), (540, 176, None, 206), (.5, .5), (404, 142, 180), (.6, .6), (190, 352, 90), (.6, .6), (398, 574, 0), (.5, .5), (536, 544, -20, None), (536, 462, None, 154), (.5, .5),
         (412, 494, 180), (.6, .6), (288, 364, 270), (.6, .6), (416, 222, 0), (.5, .5), (540, 254, 26, None)]], 44, 44)

    def small(name, k, x, y):
        return [shift(scale(c, k), x, y) for c in sheet.glyphs[name][0]]

    glyph("registered", [disc(380, 358, 760), Hole(disc(380, 358, 628)), *small("R", .52, 230, 172)], 44, 44)
    glyph("trademark", [*small("T", .44, 0, 401), *small("M", .44, 262, 401)], 24, 40)
    glyph("ordfeminine", small("a", .62, 0, 394), 24, 28)
    glyph("ordmasculine", small("o", .62, 0, 394), 24, 24)

    # --------------------------------------------------------------- accents: light below, strong above
    acute = [(0, 602), (84, 602), (236, 772), (100, 772)]
    glyph("acute", [acute], 40, 40)
    glyph("grave", [flip(acute, 118)], 40, 40)
    glyph("circumflex", [[(0, 602), (118, 772), (236, 772), (354, 602), (250, 602), (177, 700), (104, 602)]], 40, 40)
    glyph("dieresis", [disc(68, 684, 136), disc(68 + 206, 684, 136)], 40, 40)
    glyph("dotlessi.wide", [box(0, 0, S, X)], 76, 76)
    glyph("circumflex.i", [[(0, 602), (92, 772), (196, 772), (288, 602), (192, 602), (144, 688), (96, 602)]], 40, 40)
    glyph("dieresis.i", [disc(62, 684, 124), disc(62 + 164, 684, 124)], 40, 40)
    glyph("tilde", [[(0, 618), (0, 636, 90), (.6, .6), (104, 752, 0), (.5, .5), (196, 716, -26), (.5, .5), (250, 698, 0), (.6, .6), (284, 744, 90, None), (362, 744), (362, 728, -90), (.6, .6), (256, 610, 180), (.5, .5), (166, 646, 154), (.5, .5), (112, 664, 180), (.6, .6), (78, 618, 270, None)]], 40, 40)
    glyph("ring", [disc(118, 702, 236), Hole(disc(118, 702, 108))], 40, 40)
    cedilla = [(26, 12), (108, 12), (88, -42, None, -8), (.5, .6), (178, -132, -90), (.6, .6), (46, -230, 180), (.5, .5), (-46, -216, 171, None), (-46, -148, None, -10), (.5, .5), (22, -158, 0), (.6, .6), (68, -128, 90), (.6, .5), (-4, -88, 176, None)]
    glyph("cedilla", [cedilla], 40, 40)
    glyph("ccedilla", sheet.glyphs["c"][0] + [shift(cedilla, 224)], 36, 22, True)
    glyph("Ccedilla", sheet.glyphs["C"][0] + [shift(cedilla, 308)], 39, 20, True)
    glyph("Aring", [*sheet.glyphs["A"][0], disc(305, 795, 236), Hole(disc(305, 795, 108))], 6, 6, "solids")

    LIFT = 162               # how far accents rise for capitals
    for marks, letters in {
        "acute": "aeouiAEIOU", "grave": "aeouiAEIOU", "circumflex": "aeouiAEIOU", "dieresis": "aeouiyAEIOUY", "tilde": "anoANO", "ring": "a",
    }.items():
        for ch in letters:
            narrow = ch in "iI" and marks in ("circumflex", "dieresis")
            sheet.accented[ch + marks] = ("dotlessi.wide" if ch == "i" else ch, marks + ".i" * narrow,
                                          {"E": 8, "acute": 22, "grave": -22}.get(ch if ch == "E" else marks, 0), LIFT if ch.isupper() else 0)
