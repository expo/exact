"""Pair spacing. Letters are grouped by the side they show their neighbour; values were set by eye."""

from extra import accents, african, cyrillic, greek, turkic
from extra.european import alike, called, LEFT_SIDE, RIGHT_SIDE

# the right-hand side of the first letter
LEFT = {
    "A": "A Aacute Agrave Acircumflex Adieresis Atilde Aring",
    "B": "B", "C": "C Ccedilla", "D": "D O Q Oacute Ograve Ocircumflex Odieresis Otilde Oslash", "E": "E Eacute Ecircumflex Edieresis Egrave AE OE",
    "F": "F", "G": "G", "K": "K", "L": "L", "P": "P", "R": "R", "S": "S", "T": "T", "U": "U Uacute Ugrave Ucircumflex Udieresis J", "V": "V W", "Y": "Y Ydieresis", "X": "X", "Z": "Z",
    "o": "o b p oacute ograve ocircumflex odieresis otilde oslash", "e": "e eacute egrave ecircumflex edieresis ae oe", "c": "c ccedilla",
    "r": "r", "f": "f", "t": "t", "v": "v w", "k": "k", "x": "x", "s": "s germandbls", "l": "l",
    "dot": "period comma ellipsis", "quote": "quoteright quotedblright", "quoteleft": "quoteleft quotedblleft", "tick": "quotesingle quotedbl",
    "dash": "hyphen endash emdash", "slash": "slash", "paren": "parenleft bracketleft braceleft", "tail": "g j q y ydieresis", "h": "h m n",
    "seven": "seven", "four": "four", "one": "one", "base": "quotesinglbase quotedblbase", "turned": "exclamdown questiondown",
    "gamma": "gamma", "soft": "soft",     # Г, and the round foot of Ь
    "horn": "horn", "Horn": "Horn",       # ơ ư and Ơ Ư, whose horn stands above the next letter
    "angle": "guilsinglleft guillemotleft guilsinglright guillemotright",
}
# the left-hand side of the second letter
RIGHT = {
    "A": "A Aacute Agrave Acircumflex Adieresis Atilde Aring AE",
    "O": "O C G Q Oacute Ograve Ocircumflex Odieresis Otilde Oslash Ccedilla OE", "S": "S", "T": "T", "V": "V W", "Y": "Y Ydieresis", "X": "X", "Z": "Z", "J": "J",
    "o": "o c d e g q oacute ograve ocircumflex odieresis otilde oslash ccedilla eacute egrave ecircumflex edieresis oe",
    "a": "a aacute agrave acircumflex adieresis atilde aring ae", "n": "n m r p dotlessi", "u": "u y uacute ugrave ucircumflex udieresis ydieresis", "s": "s",
    "t": "t", "f": "f", "v": "v w", "x": "x", "z": "z", "i": "i", "j": "j",
    "dot": "period comma ellipsis", "quote": "quoteright quotedblright", "quoteleft": "quoteleft quotedblleft", "tick": "quotesingle quotedbl",
    "dash": "hyphen endash emdash", "slash": "slash", "paren": "parenright bracketright braceright", "colon": "colon semicolon",
    "one": "one", "four": "four", "seven": "seven", "angle": "guilsinglleft guillemotleft guilsinglright guillemotright",
}
PAIRS = {
    "h": dict(T=-40, V=-16, Y=-32, quote=-18, tick=-14, v=-4),
    "A": dict(T=-52, V=-36, Y=-46, O=-14, v=-16, t=-10, f=-6, quote=-60, tick=-56, quoteleft=-56, dash=-8, u=-4, o=-6, J=6),
    "B": dict(T=-10, V=-10, Y=-16, X=-10, A=-4),
    "C": dict(dash=-22, O=-10, A=2),
    "D": dict(A=-16, T=-18, V=-14, Y=-24, X=-24, Z=-14, J=-8, dot=-18, slash=-20),
    "E": dict(O=-6, v=-8, o=-6),
    "F": dict(A=-46, dot=-84, o=-22, a=-26, u=-14, n=-12, s=-18, J=-40, slash=-40, v=-8, z=-18, x=-12, i=-2, dash=-14),
    "K": dict(O=-22, o=-20, v=-22, u=-10, dash=-30, a=-6, s=-6, t=-12),
    "L": dict(T=-56, V=-46, Y=-56, O=-16, v=-34, quote=-90, tick=-84, quoteleft=-84, dash=-20, t=-14, u=-6, o=-8),
    "P": dict(A=-46, dot=-96, o=-14, a=-14, s=-8, J=-40, slash=-44, dash=-14, X=-8, Y=-4),
    "R": dict(O=-8, T=-14, V=-12, Y=-20, o=-10, v=-4, dash=-8, u=-4),
    "S": dict(v=-6, V=-6, Y=-10, T=-6),
    "T": dict(angle=-34, A=-52, o=-66, a=-62, s=-58, n=-44, u=-44, v=-42, z=-48, x=-42, dot=-72, dash=-56, O=-14, J=-46, slash=-50, colon=-24, i=-6, f=-18, t=-14),
    "U": dict(A=-8, dot=-8),
    "V": dict(angle=-18, A=-36, o=-30, a=-30, s=-24, n=-14, u=-14, dot=-70, dash=-26, O=-12, J=-30, slash=-40, v=-4, colon=-8, z=-10, i=0),
    "X": dict(O=-22, o=-18, v=-18, dash=-28, u=-8),
    "Y": dict(angle=-34, A=-46, o=-56, a=-54, s=-46, n=-34, u=-32, v=-22, z=-28, x=-24, dot=-78, dash=-54, O=-24, J=-42, slash=-50, colon=-24, i=0, f=-12, t=-10),
    "gamma": dict(angle=-28, A=-52, o=-44, a=-42, s=-40, n=-26, u=-26, v=-24, z=-30, x=-26, dot=-90, dash=-40, J=-46, slash=-44, O=-10),
    "soft": dict(T=-46, V=-32, Y=-42, quote=-50, tick=-46, quoteleft=-46, X=-18, v=-8, x=-10, dot=-8),
    "Z": dict(O=-12, o=-10, dash=-20, v=-10),
    "o": dict(v=-8, x=-14, z=-6, T=-66, V=-30, Y=-56, X=-20, quote=-22, tick=-20, dot=-6, paren=-8, f=-2, slash=-10, A=-6),
    "e": dict(v=-8, x=-10, T=-62, V=-28, Y=-52, X=-12, quote=-18, tick=-14, z=-2),
    "c": dict(o=-6, T=-52, V=-18, Y=-38, dash=-14, quote=-6),
    "r": dict(o=-10, a=-14, dot=-60, dash=-24, s=-4, T=-34, V=-8, Y=-20, A=-34, slash=-26, t=6, v=8, f=6, quote=6, u=0),
    "f": dict(o=-10, a=-10, dot=-34, dash=-16, s=-4, A=-26, slash=-16, quote=26, tick=30, quoteleft=22, T=14, V=30, Y=26, paren=22, i=8, j=8),
    "t": dict(o=-8, dash=-14, T=-34, V=-14, Y=-28, quote=-8, v=-2),
    "v": dict(o=-8, a=-8, dot=-48, dash=-12, A=-20, T=-42, V=-4, Y=-22, s=-4, slash=-20, X=-18, Z=-8),
    "k": dict(o=-16, dash=-24, T=-40, a=-4, s=-4, Y=-22, V=-6, u=-4),
    "x": dict(o=-14, dash=-20, T=-42, Y=-24, a=-4, s=-4),
    "s": dict(v=-4, T=-56, V=-22, Y=-44, x=-4, quote=-10),
    "l": dict(o=-6, v=-8, t=-4, quote=-14, tick=-12, T=-10, Y=-12, dash=-10),
    "dot": dict(quote=-70, tick=-60, quoteleft=-60, T=-72, V=-70, Y=-78, v=-48, O=-16, one=-6, seven=-24, t=-10, o=-6),
    "base": dict(T=-72, V=-70, Y=-78, v=-48, O=-16, t=-10, o=-6, j=44),
    "turned": dict(T=-30, V=-24, Y=-34, j=44),
    "horn": dict(i=32, j=32, o=-20, a=-20, n=-14, u=-14, s=-14, v=-8, x=-10, z=-10, t=-6, f=-4, dot=-40, colon=-16, dash=-22, slash=-8, quote=8, tick=8),
    "Horn": dict(O=-20, A=-30, S=-14, T=-8, V=-8, Y=-10, X=-14, J=-20, o=-12, a=-12, n=-8, u=-8, s=-8, dot=-36, dash=-16, slash=-10),
    "angle": dict(T=-34, V=-18, Y=-34, A=-6),
    "quote": dict(s=-34, o=-30, a=-26, A=-60, dot=-70, dash=-40, t=0, v=0),
    "quoteleft": dict(A=-56, o=-20, a=-16, s=-14, J=-40),
    "tick": dict(A=-56, dot=-60, o=-20, a=-16, s=-10, J=-40),
    "dash": dict(T=-56, V=-26, Y=-54, A=-8, v=-12, x=-20, X=-28, Z=-10, z=-6, J=-30, one=-20, seven=-34),
    "slash": dict(A=-40, o=-26, a=-24, s=-20, slash=-60, four=-30, n=-8, u=-8, O=-20),
    "paren": dict(O=-14, o=-10, J=10, j=62),
    "tail": dict(j=48, T=-30, Y=-12),
    "seven": dict(dot=-76, four=-30, slash=-46, dash=-34, colon=-16, A=-40),
    "four": dict(one=-12, seven=-14),
}


def groups(order):
    """The letters of every group, for the first letter of a pair and for the second."""
    have = set(order)

    def likes(names, sides, side):
        others = [called(c) for script in (cyrillic, greek, accents, african, turkic) for c, d in getattr(script, side).items() if d in names]
        return names + alike(names, sides) + others

    return [{k: [g for g in likes(v.split(), sides, side) if g in have] for k, v in of.items()}
            for of, sides, side in ((LEFT, RIGHT_SIDE, 'RIGHT_SIDE'), (RIGHT, LEFT_SIDE, 'LEFT_SIDE'))]


def pairs(order):
    left, right = groups(order)
    return {(x, y): v for a, row in PAIRS.items() for b, v in row.items() for x in left[a] for y in right[b]}


def features(order, own):
    """`own` holds the pairs that differ from their groups."""
    out = []
    for side, found in zip("LR", groups(order)):
        for k, v in found.items():
            out.append(f"@{side}_{k} = [{' '.join(v)}];")
    out.append("feature kern {\n  lookup pairs {\n    lookupflag IgnoreMarks;")
    out += [f"    pos {a} {b} {v};" for (a, b), v in own.items()]
    for a, row in PAIRS.items():
        for b, v in row.items():
            if v: out.append(f"    pos @L_{a} @R_{b} {v};")
    out.append("  } pairs;\n} kern;")
    tn = [n for n in order if n.endswith(".tnum")]
    out.append("feature tnum {\n" + "\n".join(f"  sub {n[:-5]} by {n};" for n in tn) + "\n} tnum;")
    figs = "zero one two three four five six seven eight nine".split()
    out.append(f"@FIGS = [{' '.join(figs + [n + '.tnum' for n in figs])}];")
    out.append("feature calt { sub @FIGS colon' @FIGS by colon.num; } calt;   # the time is told at mid-height")
    return "languagesystem DFLT dflt;\nlanguagesystem latn dflt;\n" + "\n".join(out)
