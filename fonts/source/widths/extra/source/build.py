"""Draw Extra Skinny: python3 source/build.py [out.ttf] writes font.ttf beside source/, or the file named."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.ttLib import newTable
from fontTools.ttLib.tables import ttProgram
import pathops
import pen as P, glyphs, kern, sides, shared, latin, cyrillic, greek, symbols, keys
import accents, african, turkic, money, small, maths, signs, anchors, room

NAMES = {" ": "space", "!": "exclam", '"': "quotedbl", "#": "numbersign", "$": "dollar", "%": "percent", "&": "ampersand", "'": "quotesingle",
         "(": "parenleft", ")": "parenright", "*": "asterisk", "+": "plus", ",": "comma", "-": "hyphen", ".": "period", "/": "slash",
         "0": "zero", "1": "one", "2": "two", "3": "three", "4": "four", "5": "five", "6": "six", "7": "seven", "8": "eight", "9": "nine",
         ":": "colon", ";": "semicolon", "<": "less", "=": "equal", ">": "greater", "?": "question", "@": "at", "[": "bracketleft",
         "\\": "backslash", "]": "bracketright", "^": "asciicircum", "_": "underscore", "`": "grave", "{": "braceleft", "|": "bar",
         "}": "braceright", "~": "asciitilde", "‘": "quoteleft", "’": "quoteright", "“": "quotedblleft", "”": "quotedblright",
         "–": "endash", "—": "emdash", "…": "ellipsis", "•": "bullet", "·": "periodcentered", "©": "copyright", "°": "degree",
         "×": "multiply", "÷": "divide", "−": "minus", "€": "Euro", "£": "sterling", "¥": "yen", "æ": "ae", "œ": "oe", "ø": "oslash",
         "Æ": "AE", "Œ": "OE", "Ø": "Oslash", "ß": "germandbls", "ı": "dotlessi"}
ACC = {"acute": "áéíóúýÁÉÍÓÚÝ", "grave": "àèìòùÀÈÌÒÙ", "circumflex": "âêîôûÂÊÎÔÛ", "dieresis": "äëïöüÿÄËÏÖÜŸ", "tilde": "ãñõÃÑÕ", "ring": "åÅ", "cedilla": "çÇ"}
import unicodedata
for a, s in ACC.items():
    for c in s: NAMES[c] = unicodedata.normalize("NFD", c)[0] + a


def name(c):
    if len(c) > 1: return c                     # already a glyph name, such as zero.tnum
    return NAMES.get(c) or (c if c.isascii() and c.isalpha() else shared.called(c))


R = lambda p: (math.floor(p[0] + .5), math.floor(p[1] + .5))


def area(contours, merge):
    path = pathops.Path()
    for c in contours: P.draw(path.getPen(), c)
    if merge: path.simplify(fix_winding=True, clockwise=True)
    return abs(path.area)


def segments(contours):
    """The drawing as quadratic steps (offcurves, oncurve). Overlapping parts are merged first; clean drawings go straight through."""
    if len(contours) > 1 and abs(area(contours, False) - area(contours, True)) > 5:
        path = pathops.Path()
        for c in contours: P.draw(path.getPen(), c)
        path.simplify(fix_winding=True, clockwise=True)
        src = RecordingPen(); path.draw(src)
    else:
        src = RecordingPen()
        for c in contours: P.draw(src, c)
    rec = RecordingPen(); src.replay(Cu2QuPen(rec, .5))
    shapes = []
    for op, a in rec.value:
        if op == "moveTo": cur = [((), R(a[0]))]; shapes.append(cur)
        elif op == "lineTo": cur.append(((), R(a[0])))
        elif op == "qCurveTo": cur.append((tuple(R(p) for p in a[:-1]), R(a[-1])))
    return shapes


def outline(contours):
    """Cubic drawing -> TrueType glyph on whole units."""
    g = TTGlyphPen(None)
    for sh in segments(contours):
        start = sh[0][1]
        if sh[-1][1] != start: sh.append(((), start))
        segs, p = [], start
        for off, on in sh[1:]:
            if on == p: continue
            if not off and segs and not segs[-1][0]:     # merge straight steps in one direction
                q = segs[-1][2]; u = (p[0] - q[0], p[1] - q[1]); v = (on[0] - p[0], on[1] - p[1])
                if u[0] * v[1] == u[1] * v[0] and u[0] * v[0] + u[1] * v[1] > 0: segs[-1] = ((), on, q); p = on; continue
            segs.append((off, on, p)); p = on
        g.moveTo(start)
        for off, on, _ in segs: g.qCurveTo(*off, on) if off else g.lineTo(on)
        g.closePath()
    return g.glyph()


def by_script(G, alike):
    """The letters of each script, those that share a drawing included."""
    scripts = {"LATIN": "", "CYRILLIC": "", "GREEK": ""}
    for c in sorted(set(G) | set(alike)):
        s = unicodedata.name(c, "").split()[0] if len(c) == 1 and c.isalpha() else ""
        if s in scripts: scripts[s] += alike.get(c, c)
    return list(scripts.values())


def build(path):
    G = glyphs.make()                           # char or name -> (advance, [contours])
    approved = set(G); alike = cyrillic.SAME | greek.SAME
    M = latin.add(G); cyrillic.add(G, M); greek.add(G, M); symbols.add(G, M); keys.add(G)
    scripts = by_script(G, alike)
    for part in accents, african, turkic, money, small, maths, signs, anchors: part.add(G, M)
    alike |= african.SAME | turkic.SAME | maths.SAME | signs.SAME
    order = [".notdef", "space"] + [name(c) for c in G if c not in (" ", ".notdef")]
    glyf, hmtx, cmap = {}, {}, {}
    for c, (adv, cs) in G.items():
        n = name(c); glyf[n] = outline(cs) if cs else TTGlyphPen(None).glyph()
        if len(c) == 1: cmap[ord(c)] = n
        hmtx[n] = round(adv)
    cmap[0xA0] = "space"
    for c, d in alike.items(): cmap[ord(c)] = name(d)      # one drawing for letters that look alike
    fb = FontBuilder(1000, isTTF=True); fb.setupGlyphOrder(order); fb.setupCharacterMap(cmap); fb.setupGlyf(glyf)
    fb.setupHorizontalMetrics({n: (w, getattr(glyf[n], "xMin", 0) or 0) for n, w in hmtx.items()})
    fb.setupHorizontalHeader(ascent=960, descent=-250, lineGap=0)
    fb.setupNameTable({"copyright": "Copyright 2026 The Extra Project Authors (https://github.com/expo/exact)",
                       "familyName": "Extra Skinny", "styleName": "Regular", "uniqueFontIdentifier": "1.000;NONE;ExtraSkinny-Regular",
                       "fullName": "Extra Skinny", "version": "Version 1.000", "psName": "ExtraSkinny-Regular",
                       "licenseDescription": "This Font Software is licensed under the SIL Open Font License, Version 1.1. This license is available with a FAQ at: https://openfontlicense.org",
                       "licenseInfoURL": "https://openfontlicense.org"})
    ys = [getattr(g, "yMax", 0) or 0 for g in glyf.values()]; yn = [getattr(g, "yMin", 0) or 0 for g in glyf.values()]
    fb.setupOS2(version=4, sTypoAscender=960, sTypoDescender=-250, sTypoLineGap=0, usWinAscent=max(990, *ys), usWinDescent=max(250, -min(yn)), usWeightClass=400,
                usWidthClass=3, sxHeight=530, sCapHeight=716, achVendID="NONE", fsSelection=0x40 | 0x80, fsType=0)
    fb.setupPost(underlinePosition=-120, underlineThickness=80)
    f = fb.font
    f["head"].fontRevision = 1.0; f["head"].flags = 3; f["head"].lowestRecPPEM = 3
    f["head"].created = f["head"].modified = 3881260800
    f.recalcTimestamp = False
    prep = newTable("prep"); prep.program = ttProgram.Program(); prep.program.fromBytecode(bytes.fromhex("b00021" * 6)); f["prep"] = prep   # as in Extra: says nothing, and keeps the autohinter away
    gasp = newTable("gasp"); gasp.version = 1; gasp.gaspRange = {0xFFFF: 0x000A}; f["gasp"] = gasp
    original = room.kerning(kern)
    sides.join(kern)
    sides.clear(G, kern, approved, scripts)
    room.join(kern)
    code = [kern.features(G, name), room.opened(G, kern, name, alike),
            room.approved_pairs(approved, original, kern, name),
            small.features(G, name), anchors.features(G, name, alike)]
    addOpenTypeFeaturesFromString(f, "\n".join(code))
    f["OS/2"].recalcUnicodeRanges(f); f["OS/2"].recalcAvgCharWidth(f); f["OS/2"].usMaxContext = 3
    f["OS/2"].ulCodePageRange1 = 0x19F           # Latin 1 and 2, Cyrillic, Greek, Turkish, Baltic, Vietnamese
    f.save(path)
    return f


if __name__ == "__main__":
    build(sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "font.ttf"))
