"""Kerning for the added letters. Most show a neighbour the side of an approved letter and join its class in kern.py;
new shapes have rows and columns of their own."""
import math, re

# the right side of the first letter
LEFT = {
    "A": "ĀĂĄ" "ΔΛΆ", "B": "ẞБЗ", "C": "ĆĈĊČЄ", "D": "ĎĐÐÞŌŎŐƏ" "ЮФЭ" "ΘΌ", "E": "ĒĔĖĘĚ" "ΣΞΈ", "J": "ÚÙÛŨŪŬŮŰŲĴĲ", "K": "ĶЖЌ", "L": "ĹĻŁ", "R": "ŔŖŘ", "S": "ŚŜŞŠȘ",
    "T": "ŢŤŦȚ", "V": "ŴẀẂẄУЎ", "Y": "ÝŶŸỲΎ", "Z": "ŹŻŽ",
    "b": "ōŏőþðəēĕėęě" "бэюф" "βδθρωόώ", "c": "ćĉċčє" "εέζξς", "h": "ńņňŋĥħ" "ийѝлмнпчшыяџ" "ηήμπυύϋΰψ", "k": "ķжкќ" "λ", "l": "ĺļłţŧț" "αάιίϊΐ", "r": "ŕŗř", "s": "śŝşšșвз",
    "v": "ŵẁẃẅγ", "x": "χ", "y": "ýĝğġģĵŷỳĳўђ", "aa": "āăąũūŭůűųĩīĭį", "z": "źżž",
    "gamma": "ГЃ", "soft": "ЬЪЉЊ", "ge": "гѓ", "te": "т", "low": "ьъљњ", "sigma": "σ", "tau": "τ", "tick": "ďľť",
    "base": "‚„", "turned": "¡¿", "angle": "‹›«»",
}
# the left side of the second letter
RIGHT = {
    "A": "ĀĂĄ" "ΔΛ", "C": "ĆĈĊČĜĞĠĢŌŎŐƏ" "ЄФ" "ΘΩ", "J": "ĴЛДЉ", "T": "ŢŤŦȚ", "V": "ŴẀẂẄУЎ", "X": "Ж", "Y": "ÝŶŸỲ", "Z": "ŹŻŽ", "S": "ŚŜŞŠȘЗЭ",
    "a": "āăą", "c": "ćĉċčďđēĕėęěĝğġģōŏőðə" "бєф" "αάδζθρςσόωώ", "t": "ţťŧț", "h": "ĥķĺļľŀłþ", "m": "ńņňŋŕŗř" "вгґѓийѝкќнмњпцшщыьюџ" "βηήιίμ", "ii": "ĩīĭįĳϊΐ", "j": "ĵ",
    "s": "śŝşšș" "зэ" "εέξ", "u": "ýũūŭůűųŷỳ" "чў" "υύϋΰψ", "v": "ŵẁẃẅγ", "x": "ж" "λχ", "z": "źżžя",
    "el": "лљд", "te": "тъτπ", "flag": "ЪЋЂ", "angle": "‹›«»",
}
PAIRS = """
A : te-6 flag-24
B : el-4 te-4 flag-6
C : angle-10
D : el-8 te-4 flag-9
E : te-4
F : el-14 te-12 angle-8
J : el-4
K : te-10 angle-16
L : te-14 flag-28 angle-12
P : el-14 te-3 angle-8
R : te-6 flag-6
S : te-3
T : el-40 te-34 angle-26
V : el-24 te-8 angle-14
X : te-10 angle-15
Y : el-36 te-18 angle-26
Z : te-6 angle-11
gamma : A-40 C-9 J-34 a-30 c-32 el-32 m-18 s-28 u-18 v-16 x-18 z-22 te-20 dot-64 colon-10 dash-30 angle-22 slash-34
soft : T-36 V-24 X-14 Y-32 flag-24 v-6 x-8 te-14 u-6 dot-6 quoter-38 quotel-36 quote-34
b : te-5 el-5
c : te-3
h : te-3
k : te-6 el3 angle-12
l : te-5
r : el-12 te10 angle-10
s : te-4
v : el-10 te6 angle-6
x : te-6 el3 angle-10
y : j62
tick : a-20 c-20 s-20 m-6 u-6 v-4 z-8 dot-40 dash-16
ge : a-10 c-12 el-16 m5 u5 v8 x5 te12 s-5 A-30 J-28 dot-48 dash-22 angle-14 slash-22 quoter5
te : a-10 c-10 el-12 m4 u4 v8 x4 te12 s-4 A-20 J-18 dot-36 dash-18 angle-12 slash-16 quoter4
low : te-17 u-8 v-8 x-9 z-4 s-2 T-50 V-26 Y-44 flag-40 dot-4 quoter-34 quotel-32 quote-30 close-6 slash-8
sigma : a-6 c-6 el-6 m4 u4 v8 x4 te12 s-3 dot-14 dash-14 quoter4
tau : c-4 a-4 te12 v5 x3 dash-8 dot-4
dot : te-10 flag-38
dash : el-10 te-12 flag-30
quoter : el-22
quotel : el-14
quote : el-14
open : el-4
slash : el-16
base : C-12 T-54 V-52 Y-58 c-5 t-8 v-36 te-10 flag-38 j34
turned : T-22 V-18 Y-26 v-6 j34
angle : A-4 T-26 V-14 Y-26 X-10 v-4 te-8 flag-18 el-4
"""
# pairs that differ from their classes
OWN = {("ï", "ï"): 30, ("Ï", "Ï"): 82, ("У", "ï"): 12, ("Г", "ï"): 14}      # Ukrainian її, ЇЇ, Уї, Гї

BESIDE = ".,:;!?'\"“”‘’()[]{}/-–—«»‹›„‚*&¡¿"            # signs that stand against a letter
ROW = 10                                             # height of the slices in which two letters are compared


def edges(contours):
    """The leftmost and rightmost ink of a letter in every slice of its height, a slice above and below included."""
    left, right = {}, {}
    for c in contours:
        x0, y0 = c[0]
        for s in c[1:] + [c[0]]:
            if isinstance(s, tuple): pts = [s]
            else:
                p, q, r = s.cubic(x0, y0)
                pts = [tuple((1 - t) ** 3 * a + 3 * t * (1 - t) ** 2 * b + 3 * t * t * (1 - t) * d + t ** 3 * e for a, b, d, e in zip((x0, y0), p, q, r)) for t in (k / 8 for k in range(1, 9))]
            for x1, y1 in pts:
                n = int(abs(y1 - y0) // ROW) + 1
                for k in range(n + 1):
                    x, i = x0 + (x1 - x0) * k / n, round((y0 + (y1 - y0) * k / n) / ROW)
                    for j in (i - 1, i, i + 1): left[j] = min(left.get(j, x), x)
                    right[i] = max(right.get(i, x), x)
                x0, y0 = x1, y1
    return left, right


def clear(G, kern, approved, scripts, least=13, want=22):
    """Where a mark, a tail or a foot would still touch the next letter, open that pair until `want` units lie between them."""
    group = lambda table: {c: k for k, v in table.items() for c in v}
    L, R = group(kern.LEFT), group(kern.RIGHT); value = {}
    for ln in kern.PAIRS.strip().split("\n"):
        a, r = ln.split(" : ")
        for k, v in re.findall(r"([A-Za-z]+)(-?\d+)", r): value[a.strip(), k] = int(v)
    E = {c: edges(G[c][1]) for s in scripts for c in s + BESIDE}; own = {}
    for i, script in enumerate(scripts):
        for a in script + BESIDE:
            for b in script + BESIDE:
                if (a, b) in kern.EXTRA_PAIRS or (a, b) in own or a in BESIDE and b in BESIDE or a.islower() and b.isupper(): continue
                if i == 0 and a in approved and b in approved: continue
                (_, ra), (lb, _) = E[a], E[b]; rows = ra.keys() & lb.keys()
                if not rows: continue
                v = value.get((L.get(a), R.get(b)), 0); gap = G[a][0] + v + min(lb[j] - ra[j] for j in rows)
                if gap < least: own[a, b] = v + math.ceil(want - gap)
    kern.EXTRA_PAIRS = own | kern.EXTRA_PAIRS


def join(kern):
    """Grow the approved classes and pairs in kern.py."""
    for old, new in (kern.LEFT, LEFT), (kern.RIGHT, RIGHT):
        for k, v in new.items(): old[k] = old.get(k, "") + v
    kern.PAIRS = kern.PAIRS.rstrip("\n") + PAIRS
    kern.EXTRA_PAIRS = OWN | kern.EXTRA_PAIRS
