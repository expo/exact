"""The letters of the other European languages in the Latin script."""
from unicodedata import normalize

from fontTools import agl

from european import LETTERS
from extra.outline import box, Hole, scale, shift, turn
from extra.parts import CAP, cut, S, SC, X


def called(c):
    return agl.UV2AGL.get(ord(c), f'uni{ord(c):04X}')


def decomposed(c):
    return normalize('NFD', c)[0]


NAMES = {called(c): ord(c) for c in LETTERS}
# The letter whose right side, or left side, each one shows to its neighbours: its base, but for these.
RIGHT_SIDE = dict(zip('ĳĲŋþÞðəƏẞłŁĐÐŧŦ', 'jJjpDooDBlLDDtT')) | dict.fromkeys('ďľťĽđħŀĿŊĦı')
LEFT_SIDE = dict(zip('ĳŋðəŧŦ', 'inootT')) | dict.fromkeys('ĲđþÞƏẞłŁĐÐħŀĿŊĦı')


def alike(names, sides):
    """The new letters that show a neighbour the same side as one of `names`."""
    return [called(c) for c in LETTERS if sides.get(c, decomposed(c)) in names]


def european(sheet):
    glyph, drawn = sheet.glyph, sheet.glyphs

    def disc(cx, cy, d):
        r = d / 2
        return [(cx - r, cy, 90), .5523, (cx, cy + r, 0), .5523, (cx + r, cy, -90), .5523, (cx, cy - r, 180), .5523]

    def add(c, base, *parts, left=0, right=0, union=True):
        """c is base with parts joined on, and with its side bearings moved."""
        contours, l, r = drawn[base]
        glyph(called(c), contours + list(parts), l + left, r + right, union)

    # --------------------------------------------------------------- marks above
    comma = drawn["comma"][0][0]
    glyph("macron.mark", [box(0, 634, 324, 726)], 40, 40)
    glyph("macron.i", [box(0, 634, 236, 726)], 40, 40)
    for name, w, t in ("breve.mark", 340, 110), ("breve.i", 270, 98):
        glyph(name, [[(0, 772), (t, 772, None, -84), (.55, .55), (w / 2, 684, 0), (.55, .55), (w - t, 772, 84, None),
                      (w, 772, None, -92), (.58, .58), (w / 2, 602, 180), (.58, .58), (0, 772, 92, None)]], 40, 40)
    for end in "", ".i":     # a caron is a circumflex turned half round
        glyph("caron" + (end or ".mark"), [turn(drawn["circumflex" + end][0][0], 177, 687)], 40, 40)
    glyph("tilde.i", [[(0, 618), (0, 636, 90), (.6, .6), (90, 748, 0), (.5, .5), (164, 716, -28), (.5, .5), (206, 700, 0), (.6, .6), (232, 740, 90, None), (304, 740), (304, 724, -90), (.6, .6),
                       (214, 612, 180), (.5, .5), (140, 646, 152), (.5, .5), (98, 662, 180), (.6, .6), (72, 618, 270, None)]], 40, 40)
    glyph("dotaccent.mark", [disc(74, 690, 148)], 40, 40)
    stroke = [(0, 602), (82, 602), (206, 772), (84, 772)]
    glyph("hungarumlaut.mark", [stroke, shift(stroke, 168)], 40, 40)
    small = scale(comma, .66)
    glyph("commabelow.mark", [shift(small, 0, -46 - .66 * 144)], 40, 40)
    glyph("commaabove.mark", [turn(shift(small, 0, 602 + .66 * 144), 54, 699)], 40, 40)
    for name, mark in ("circumflex.tall", [(0, 602), (92, 740), (196, 740), (288, 602), (192, 602), (144, 672), (96, 602)]), ("acute.tall", [(0, 602), (92, 602), (222, 740), (96, 740)]):
        glyph(name, [mark], 40, 40)     # flatter, above h and l
    glyph("dotlessj.wide", drawn["j"][0][:1], *drawn["j"][1:])
    glyph("ogonek.mark", [[(-48, 6), (58, 6), (58, 0, None, 216), (.6, .6), (-22, -90, -90), (.6, .6), (26, -134, 0), (.5, .5), (84, -120, 18, None), (102, -204, None, 198), (.5, .5),
                           (-6, -232, 180), (.6, .6), (-154, -114, 90), (.6, .5), (-48, 6, 48, None)]], 40, 40)

    marks = {
        "acute": "ĆćŃńŔŕŚśŹźÝýẂẃĹĺ", "grave": "ẀẁỲỳ", "circumflex": "ĈĉĜĝĤĥĴĵŜŝŴŵŶŷ", "tilde": "ĨĩŨũ", "macron": "ĀāĒēĪīŌōŪū",
        "breve": "ĂăĔĕĞğĬĭŎŏŬŭ", "dotaccent": "ĊċĖėĠġİŻż", "dieresis": "Ẅẅ", "ring": "Ůů", "hungarumlaut": "ŐőŰű", "caron": "ČčĎĚěŇňŘřŠšŤŽž",
        "commabelow": "ĶķĻļŅņŖŗȘșȚțĢ", "commaabove": "ģ"}
    aside = dict(C=14, G=14, D=-14, E=8, R=-20, L=-138, J=60, h=-174, l=-55, j=76, c=8, r=6)
    lean = dict(acute=22, grave=-22, hungarumlaut=16)
    for mark, letters in marks.items():
        for c in letters:
            base = decomposed(c)
            narrow = f"{mark}.i" in drawn and base in "iIj"
            name = f"{mark}.tall" if base in "hl" and mark != "commabelow" else f"{mark}.i" if narrow else mark if mark in drawn else f"{mark}.mark"
            dx = aside.get(base, 0) + lean.get(mark, 0)
            if mark == "commabelow":
                dx = dict(r=-109, G=14, L=0, l=0).get(base, 0)
            rise = 0 if mark == "commabelow" else 214 if base in "hl" else 162 if base.isupper() else 0
            sheet.accented[called(c)] = (dict(i="dotlessi.wide", j="dotlessj.wide").get(base, base), name, dx, rise)

    # --------------------------------------------------------------- hooks below, joined on
    ogonek = drawn["ogonek.mark"][0][0]
    for c, x in dict(ą=424, ę=330, ų=438, Ą=576, Ę=394, Į=102, Ų=322).items():
        # Under a curve the hook starts inside it.
        add(c, decomposed(c), shift(ogonek, x, 10 if c in "ęŲ" else 0), union="solids")
    add("į", "i", shift(ogonek, 90))
    cedilla = drawn["cedilla"][0][0]
    for c, x in dict(Ş=214, ş=172, Ţ=209, ţ=150).items():
        add(c, decomposed(c), shift(cedilla, x))

    # --------------------------------------------------------------- an apostrophe beside a tall letter
    def tick(k, x, top):
        return shift(scale(comma, k), x, top - 144 * k)

    add("ď", "d", tick(.68, 526, 772), right=-52, union=False)
    add("ľ", "l", tick(.68, 182, 772), right=-4, union=False)
    add("ť", "t", tick(.62, 254, 778), right=-4, union=False)
    add("Ľ", "L", tick(.8, 232, 722), union=False)

    # --------------------------------------------------------------- bars and strokes
    add("đ", "d", box(238, 600, 554, 682), right=-52)
    add("ħ", "h", box(-54, 600, S + 110, 682), left=-50)
    for c in "ÐĐ":
        add(c, "D", box(-60, 314, SC + 142, 404), left=-46)
    add("Ħ", "H", box(-60, 518, 614, 600), left=-48, right=-48)
    add("Ŧ", "T", box(85, 292, 441, 382))
    add("ŧ", "t", box(6, 232, 322, 312))
    add("Ł", "L", [(-74, 240), (-74, 340), (SC + 122, 496), (SC + 122, 396)], left=-58)
    add("ł", "l", [(-64, 312), (-64, 406), (S + 64, 588), (S + 64, 494)], left=-50)
    add("Ŀ", "L", disc(SC + 168, 350, 150), union=False)
    add("ŀ", "l", disc(S + 128, 330, 146), right=16, union=False)

    # --------------------------------------------------------------- two letters in one, and letters of their own
    glyph(called("ĳ"), drawn["i"][0] + [shift(c, 255) for c in drawn["j"][0]], 45, 46)
    glyph(called("Ĳ"), drawn["I"][0] + [shift(c, 237) for c in drawn["J"][0]], 61, 56)
    hook = drawn["j"][0][0]
    add("ŋ", "n", shift([(S, 40), *hook[1:-1], (0, 40)], 496 - S))
    r = 586
    add("Ŋ", "N", [(r, 60), (r, -40, -90), (.62, .62), (r - 210, -230, 180), (.5, .5), (r - 290, -220, 171, None), (r - 290, -130, None, -13), (.5, .5), (r - 230, -142, 0), (.6, .62), (r - 158, 2, 78, None), (r - 158, 60)])
    add("þ", "p", [(0, 400), *cut(0), (S, 400)], union="solids")
    glyph(called("Þ"), [[(0, 0), *cut(0, SC, CAP + 2), (SC, 590), (298, 590, 0), (.61, .61), (552, 358, -90), (.61, .61), (SC, 100, 187, None), (SC, 0)],
                    shift(drawn["P"][0][1], 0, -126)], 60, 24)
    glyph(called("ð"), [[(138, 712), (196, 802, None, -20), (.62, .62), (540, 290, -90), (.61, .61), (262, -12, 180), (.61, .61), (0, 232, 90), (.61, .61), (238, 474, 0), (.5, .5), (366, 432, -32, None),
                   (366, 432, None, 108), (.5, .5), (138, 712, 152, None)],
                  Hole([(152, 230, 270), (.62, .61), (262, 70, 0), (.61, .62), (388, 238, 90), (.62, .61), (266, 392, 180), (.61, .62)]),
                  [(152, 554), (110, 636), (438, 810), (480, 728)]], 36, 34, True)
    glyph(called("ẞ"), [[(0, 0), (0, 446, 90), (.61, .61), (308, 728, 0), (.5, .5), (580, 654, -27, None), (580, 604), (404, 436, None, -14), (.6, .6), (614, 212, -90), (.6, .6), (334, -12, 180), (.5, .5),
                       (208, 8, 167, None), (208, 114, None, -14), (.5, .5), (318, 90, 0), (.6, .6), (450, 206, 90), (.6, .6), (232, 352, 180, None), (232, 430), (404, 594, None, 156), (.5, .5),
                       (300, 626, 180), (.61, .61), (SC, 444, 270), (SC, 0)]], 60, 32)
    glyph(called("ə"), [turn(c, 262, X / 2) for c in drawn["e"][0]], 30, 36)
    glyph(called("Ə"), [[(0, 418), (512, 418, None, 98), (.6, .6), (302, 628, 180), (.5, .5), (30, 534, 205, None), (30, 642, None, 25), (.5, .5), (322, 728, 0), (.61, .61), (680, 364, -90), (.61, .61),
                         (338, -12, 180), (.61, .61), (0, 336, 90)],
                        Hole([(158, 326), (156, 310, 270), (.62, .61), (338, 78, 0), (.61, .6), (518, 326, 82, None)])], 39, 39)
