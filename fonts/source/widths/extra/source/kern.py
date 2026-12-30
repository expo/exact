"""Kerning by classes, and the tabular figures."""

LEFT = {   # what the right side of the first letter looks like
    "A": "AÁÀÂÄÃÅ", "B": "B", "C": "CÇ", "D": "DOÓÖØQ", "E": "EÉÈÊËÆŒ", "F": "F", "J": "JU" + "Ü", "K": "K", "L": "L", "P": "P", "R": "R", "S": "S",
    "T": "T", "V": "VW", "X": "X", "Y": "Y", "Z": "Z", "b": "bpoóòôöõøœeéèêëæ", "c": "cç", "f": "f", "h": "hmnñ", "k": "k", "l": "lt", "r": "r", "s": "s",
    "v": "vw", "x": "x", "y": "gjqy" + "ÿ", "aa": "aáàâäãåu" + "úùûü" + "di" + "íìîï", "z": "z", "ss": "ß",
    "dot": ".,…", "dash": "-–—", "quoter": "’”", "quotel": "‘“", "quote": "'\"", "open": "([{", "slash": "/", "seven": "7", "four": "4",
}
RIGHT = {  # what the left side of the second letter looks like
    "A": "AÁÀÂÄÃÅÆ", "C": "CÇGOÓÖØQŒ", "J": "J", "T": "T", "V": "VW", "X": "X", "Y": "Y", "Z": "Z", "S": "S", "a": "aáàâäãåæ", "c": "cçdeéèêëgoóòôöõøœq",
    "f": "f", "t": "t", "h": "bhkl", "m": "mnñpr", "ii": "iíìîï", "j": "j", "s": "s", "u": "uúùûüyÿ", "v": "vw", "x": "x", "z": "z",
    "dot": ".,…", "colon": ":;", "dash": "-–—", "quoter": "’”", "quotel": "‘“", "quote": "'\"", "close": ")]}", "slash": "/", "one": "1", "four": "4", "seven": "7",
}
PAIRS = """
A  : A6 X6 C-10 T-42 V-30 Y-38 c-5 f-4 t-7 u-3 v-13 dash-6 quoter-44 quotel-42 quote-42 J5
B  : A-3 T-8 V-8 X-8 Y-12
C  : C-7 dash-16 A2
D  : A-13 J-6 T-15 V-11 X-18 Y-19 Z-10 dot-14 slash-16
E  : C-5 c-5 v-6
F  : A-36 J-30 a-20 c-17 m-9 s-14 u-10 v-6 x-9 z-13 dot-62 dash-10 slash-30
J  : A-6 dot-6
K  : A5 X6 C-17 a-5 c-15 s-4 t-9 u-7 v-17 dash-22
L  : C-12 T-44 V-36 Y-44 c-6 t-10 u-4 v-26 dash-15 quoter-66 quotel-62 quote-62
P  : A-36 J-30 X-6 Y-3 a-10 c-11 s-6 dot-70 dash-10 slash-34
R  : C-6 T-11 V-9 Y-15 c-7 u-3 v-3 dash-6
S  : T-5 V-5 Y-8 v-4
T  : A-42 C-11 J-36 a-46 c-49 f-14 ii-4 m-33 s-43 t-11 u-33 v-32 x-32 z-36 dot-54 colon-18 dash-42 slash-38
V  : V12 X10 Y12 A-30 C-9 J-24 a-23 c-23 m-11 s-18 u-11 v-3 z-8 dot-52 colon-6 dash-20 slash-30
X  : A5 V10 X8 Y11 C-17 c-14 u-6 v-14 dash-21
Y  : V12 X10 Y12 A-38 C-18 J-32 a-41 c-43 f-9 m-26 s-35 t-8 u-24 v-17 x-18 z-21 dot-58 colon-18 dash-40 slash-38
Z  : C-9 c-8 v-8 dash-15
b  : A-5 T-50 V-23 X-15 Y-42 v-6 x-10 z-4 dot-4 quoter-16 quote-15 close-6 slash-8
c  : T-40 V-14 Y-29 c-4 dash-10 quoter-4
f  : A-20 T19 V30 Y28 a-10 c-10 h7 ii13 j13 s-5 dot-30 dash-15 quoter28 quotel26 quote31 close25 slash-14
h  : T-31 V-12 Y-24 v-3 quoter-14 quote-11
k  : T-31 V-5 Y-17 v4 x4 a-3 c-12 s-3 u-3 dash-18
l  : T-14 V-7 Y-14 c-5 t-3 v-4 dash-8 quoter-9 quote-7
r  : A-26 T-26 V-6 Y-15 a-10 c-8 s-3 f4 t4 h3 m6 ii5 u3 v8 x5 dot-44 dash-18 quoter5 slash-20
s  : T-42 V-17 Y-34 v-3 x-3 quoter-8
v  : A-15 T-32 V-3 X-14 Y-17 Z-6 v8 x8 a-8 c-8 s-3 dot-36 dash-9 slash-15
x  : T-32 Y-18 v8 x6 a-4 c-12 s-3 dash-15
y  : T-23 Y-9
aa : T-24 Y-9
z  : T-30 Y-14 c-4
ss : T-14 V-8 Y-14 v-3 quoter-10
dot : C-12 T-54 V-52 Y-58 c-5 t-8 v-36 one-5 seven-18 quoter-52 quotel-45 quote-45
dash : A-6 J-22 T-42 V-20 X-21 Y-40 Z-8 v-9 x-15 z-5 one-15 seven-26
quoter : A-45 a-20 c-23 s-26 dot-52 dash-30
quotel : A-42 J-30 a-12 c-15 s-11
quote : A-42 J-30 a-12 c-15 s-8 dot-45
open : C-11 J8 c-8 j88
slash : A-30 C-15 a-18 c-20 m-6 s-15 u-6 four-22 slash-34
seven : A-30 four-23 dot-56 colon-12 dash-26 slash-34
four : one-9 seven-10
"""
EXTRA_PAIRS = {("g", "j"): 62, ("y", "j"): 62, ("j", "j"): 62, ("q", "j"): 66, ("F", "ï"): 6, ("T", "ï"): 10, ("T", "î"): 8, ("V", "ï"): 10, ("Y", "ï"): 14, ("f", "ï"): 30, ("f", "î"): 24, ("f", "ì"): 20}


def features(G, name):
    import re
    cls = lambda s: "[" + " ".join(name(c) for c in s if c in G) + (" colon.num" if ":" in s else "") + "]"
    out = ["languagesystem DFLT dflt; languagesystem latn dflt;"]
    ds = "zero one two three four five six seven eight nine".split()
    out.append("feature tnum {\n" + "\n".join(f"  sub {d} by {d}.tnum;" for d in ds) + "\n} tnum;")
    allf = " ".join(ds + [d + ".tnum" for d in ds])
    out.append(f"feature calt {{\n  sub [{allf}] colon' [{allf}] by colon.num;\n}} calt;")
    out.append("feature kern {\n  lookupflag IgnoreMarks;")
    out += [f"  enum pos {name(a)} {name(b)} {v};" for (a, b), v in EXTRA_PAIRS.items() if a in G and b in G]
    out += [f"  @L_{k} = {cls(v)};" for k, v in LEFT.items()] + [f"  @R_{k} = {cls(v)};" for k, v in RIGHT.items()]
    for ln in PAIRS.strip().split("\n"):
        a, r = ln.split(" : ")
        for k, v in re.findall(r"([A-Za-z]+)(-?\d+)", r):
            assert k in RIGHT, k
            out.append(f"  pos @L_{a.strip()} @R_{k} {v};")
    return "\n".join(out + ["} kern;"])
