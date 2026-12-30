"""Draw the four Explain Sans Skinny fonts: python3 source/build.py, from the folder above source/."""
from concurrent.futures import ProcessPoolExecutor
import os
from fontTools.fontBuilder import FontBuilder
from fontTools.misc.roundTools import otRound
from fontTools.ttLib import newTable
from draw import rect, hollow, shift, merged, pair, blend, outlines as truetype
import letters, figures, marks, extended, latin, signs, greek, cyrillic, spacing, grid
import italic
import more
from more.frame import name

CHARS = "".join(map(chr,range(32,127)))+"‘’“”–—…•·©°×÷−€£¥áàâäãåçéèêëíìîïñóòôöõøúùûüÿæœßÁÀÂÄÃÅÇÉÈÊËÍÑÓÖØÜÆŒ"
ALL = CHARS + latin.CHARS + signs.CHARS + greek.CHARS + cyrillic.CHARS

# How far the Regular leans from its own drawing towards the Bold. A few
# hundredths firm up every stroke together and tune its colour in small text.
GRADE = .05
FILES = {"Regular": "font.ttf", "Bold": "bold.ttf", "Italic": "italic.ttf", "Bold Italic": "bold-italic.ttf"}


def drawings(bold):
    f = {".notdef": (444, hollow(rect(51,0,393,716), rect(104,53,340,663)))}
    letters.keys(f,bold)
    letters.lower(f,bold)
    letters.diagonals(f,bold)
    letters.caps(f,bold)
    figures.figures(f,bold)
    marks.punctuation(f,bold)
    marks.symbols(f,bold)
    extended.joined(f,bold)
    extended.diacritics(f,CHARS,bold)
    # Between figures the colon stands in the middle of their height.
    f["colon.time"] = f[":"][0], shift(f[":"][1],0,86 if bold else 91)
    latin.latin(f,bold)
    signs.signs(f,bold)
    greek.greek(f,bold)
    cyrillic.cyrillic(f,bold)
    assert set(c for c in f if len(c)==1) == set(ALL)
    return f


def convert(leaning=False):
    """Outlines and widths of both weights, the names that do not match, and the features of each.
    The italics are drawn standing up, like the uprights, and lean once their weight is set."""
    upright = drawings(False), drawings(True)
    light, dark = map(italic.drawings, upright, (False,True)) if leaning else map(dict, upright)
    sheets = more.draw((light, dark), upright, leaning)
    if leaning:
        light, dark = map(italic.room.give, (light, dark), (False,True))
    features = more.features(sheets, GRADE, leaning)
    fonts, odd = ({}, {}), []
    for c,(w,p) in light.items():
        W,P = dark[c]
        a,b = merged(p), merged(P)
        q = pair(a,b,c not in upright[0])
        if q is None:
            odd.append(c)
            glyphs = [*truetype([a]), *truetype([b])]
        else:
            weights = [blend(a,q,GRADE), q]
            glyphs = truetype(italic.lean(weights) if leaning and c not in more.UPRIGHT else weights)
        for font,g,v in zip(fonts,glyphs,(w+(W-w)*GRADE, W)):
            g.recalcBounds(None)
            font[c] = otRound(v), g
    return fonts, odd, features


def build(f, bold, leaning, features):
    style = " ".join(["Bold"]*bold+["Italic"]*leaning) or "Regular"
    cmap = {ord(c): name(c) for c in f if len(c)==1}
    outlines, metrics = {}, {}
    for c,(w,g) in f.items():
        outlines[name(c)] = g
        metrics[name(c)] = (w, g.xMin if g.numberOfContours else 0)
    xheight = f["x"][1].yMax
    family = "Explain Sans Skinny"
    post = "ExplainSansSkinny-" + style.replace(" ","")
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(list(outlines))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(outlines)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=960, descent=-250, lineGap=0)
    fb.setupNameTable(dict(familyName=family, styleName=style, uniqueFontIdentifier="1.000;NONE;"+post,
                           fullName=family+" "+style, psName=post, version="Version 1.000"))
    fb.setupOS2(version=4,sTypoAscender=960,sTypoDescender=-250,sTypoLineGap=0,
                usWinAscent=960,usWinDescent=250,sCapHeight=716,sxHeight=xheight,
                usWeightClass=700 if bold else 400,usWidthClass=3,
                fsSelection=128 | leaning | 32*bold | 64*(style=="Regular"),
                yStrikeoutPosition=291,yStrikeoutSize=94 if bold else 60,usMaxContext=3,
                ySubscriptXSize=650, ySubscriptYSize=650, ySubscriptYOffset=130,
                ySuperscriptXSize=650, ySuperscriptYSize=650, ySuperscriptYOffset=345,
                fsType=0,achVendID='NONE',ulCodePageRange1=0b110011111, ulCodePageRange2=0)
    fb.setupHead(macStyle=bold | 2*leaning,flags=3,created=3881260800,modified=3881260800)
    fb.font.recalcTimestamp = False
    fb.setupPost(underlinePosition=-116,underlineThickness=88 if bold else 57)
    fb.setupMaxp()
    fb.font["gasp"] = newTable("gasp")
    later = more.kerning.Later(ALL,features)
    if leaning:
        italic.finish(fb.font,name,bold,CHARS,later)
    else:
        grid.control(fb.font,bold)
        spacing.fit(fb.font,name,bold,CHARS,later)
    fb.save(FILES[style])

def make(leaning, bold):
    """One font. Both weights are drawn for it, because their points are paired."""
    fonts, odd, features = convert(leaning)
    build(fonts[bold],bold,leaning,features[bold])
    return odd


if __name__ == "__main__":
    jobs = [(leaning, bold) for leaning in (False, True) for bold in (False, True)]
    with ProcessPoolExecutor(min(4, os.cpu_count() or 1)) as pool:
        odd = list(pool.map(make, *zip(*jobs)))
    for names in odd[::2]:
        print("Outlines that do not match:", " ".join(names) or "none")
