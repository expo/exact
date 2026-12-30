"""Draw Exchequer Mono Skinny: python3 source/build.py writes font.ttf and bold.ttf beside source/."""
from copy import copy
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True

from fontTools import agl
from fontTools.fontBuilder import FontBuilder
from fontTools.ttLib import newTable
from fontTools.ttLib.tables._g_l_y_f import Glyph
from fontTools.ttLib.tables.ttProgram import Program

import pen
import letters
import capitals, signs, accents  # Register the rest of the drawings in letters.G.

import extended, latin, small, operators, terminal, greek, cyrillic
import additions, cells, languages, tones, indices, money, symbols, positioning

FAMILY = "Exchequer Mono Skinny"
VERSION = "1.300"


def draw():
    weights = letters.Weight(False), letters.Weight(True)
    nd = pen.Shape().box(60, 0, 440, 722) + pen.Shape().poly(116, 56, 384, 56, 384, 666, 116, 666)
    pairs = {".notdef": pen.glyph_pair(nd, nd), "space": (Glyph(), Glyph())}
    cmap = {32: "space", 0xA0: "space"}
    for c, func in sorted(letters.G.items()):
        if len(c) != 1:  # Drawing components such as dotlessi
            continue
        name = agl.UV2AGL.get(ord(c), f"uni{ord(c):04X}")
        cmap[ord(c)] = name
        try:
            pairs[name] = pen.glyph_pair(*(func(p) for p in weights))
        except Exception as exc:
            raise ValueError(f"Could not pair outlines for {c}") from exc
    terminal.shades(pairs)
    pairs['perthousand'] = small.build_permille(pairs, weights)
    for c in '░▒▓‰':
        cmap[ord(c)] = agl.UV2AGL[ord(c)]
    for cp in (0x2002, 0x2003, 0x2007, 0x2008, 0x2009, 0x200a, 0x202f):
        cmap[cp] = cmap[32]
    for cp in (0xad, 0x2010, 0x2011):
        cmap[cp] = cmap[45]
    additions.append(pairs, cmap, (languages, tones, indices, money, symbols, cells))
    # Both sets of bearings are needed to group matching pair adjustments.
    for index in (0, 1):
        glyphs = {n: pair[index] for n, pair in pairs.items()}
        for glyph in glyphs.values():
            glyph.recalcBounds(glyphs)
    return pairs, cmap


def build(bold, path, pairs, cmap):
    p = letters.Weight(bold)
    glyphs = {name: pair[bold] for name, pair in pairs.items()}
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap(cmap)
    # Include the sextants on both full-repertoire platforms as in Mono.
    tables = fb.font['cmap']
    if tables.getcmap(0, 4) is None:
        full = copy(tables.getcmap(3, 10))
        full.platformID, full.platEncID = 0, 4
        tables.tables.append(full)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({g: (p.W, getattr(outline, "xMin", 0)) for g, outline in glyphs.items()})
    fb.setupHorizontalHeader(ascent=960, descent=-250, lineGap=0)

    sub = "Bold" if bold else "Regular"
    ps = f"{FAMILY.replace(' ', '')}-{sub}"
    fb.setupNameTable(dict(
        copyright="Copyright 2026 The Exchequer Mono Project Authors (https://github.com/expo/exact)",
        familyName=FAMILY, styleName=sub, uniqueFontIdentifier=f"{VERSION};{ps}",
        fullName=FAMILY + (" Bold" if bold else ""), psName=ps, version=f"Version {VERSION}",
        licenseDescription="This Font Software is licensed under the SIL Open Font License, Version 1.1.",
        licenseInfoURL="https://openfontlicense.org",
    ))
    fb.setupOS2(
        version=4, sTypoAscender=960, sTypoDescender=-250, sTypoLineGap=0,
        usWinAscent=960, usWinDescent=250, sxHeight=p.X, sCapHeight=p.C,
        usWeightClass=p.w(400, 700), usWidthClass=3, xAvgCharWidth=p.W,
        fsSelection=p.w(0x40, 0x20) | 0x80, fsType=0, achVendID="NONE",
        ySubscriptXSize=650, ySubscriptYSize=650, ySubscriptYOffset=150,
        ySuperscriptXSize=650, ySuperscriptYSize=650, ySuperscriptYOffset=350,
        yStrikeoutSize=p.w(64, 96), yStrikeoutPosition=p.w(290, 306),
    )
    o = fb.font["OS/2"]
    o.panose.bFamilyType = 2
    o.panose.bSerifStyle = 11
    o.panose.bWeight = p.w(5, 8)
    o.panose.bProportion = 9
    o.recalcUnicodeRanges(fb.font)
    o.recalcCodePageRanges(fb.font)
    fb.setupPost(isFixedPitch=1, underlinePosition=-95, underlineThickness=p.w(70, 100))

    head = fb.font["head"]
    head.macStyle = int(bold)
    head.created = head.modified = 3881260800
    head.fontRevision = float(VERSION)
    fb.font.recalcTimestamp = False

    # Keep the original unhinted letters and smooth drop-out control.
    # Only grid characters get instructions to fit their shared edges.
    gasp = fb.font["gasp"] = newTable("gasp")
    gasp.version = 1
    gasp.gaspRange = {0xFFFF: 15}
    prep = fb.font["prep"] = newTable("prep")
    prep.program = Program()
    prep.program.fromAssembly(["PUSHW[]", "511", "SCANCTRL[]", "PUSHB[]", "4", "SCANTYPE[]",
                               "PUSHB[]", "0", "POP[]"])
    terminal.fit_edges(fb.font, cmap)
    positioning.install(fb.font, cmap, pairs, p)
    fb.save(path)


if __name__ == "__main__":
    pairs, cmap = draw()
    for bold, filename in ((False, "font.ttf"), (True, "bold.ttf")):
        build(bold, ROOT / filename, pairs, cmap)
        print(filename, len(cmap), "characters")
