"""Kerning for the letters added last: Vietnamese, Pinyin, African and Turkic ones. Most join the class of the approved letter whose side
they show; horns and hooks have rows of their own. Then the build opens the pairs in which a mark, a horn or a hook comes too near."""
from math import ceil, inf
from re import findall
from unicodedata import category, name, normalize

from sides import edges
import accents, african, turkic

# the right side of the first letter
LEFT = {
    "A": "ẠẢẤẦẨẪẬẮẰẲẴẶǍ", "B": "Ɓ", "D": "ỌỎỐỒỔỖỘǑƊƆӨ", "E": "ẸẺẼẾỀỂỄỆƐ", "F": "Ƒ", "J": "ỤỦǓǕǗǙǛƲ", "S": "Ṣ", "V": "ƔӮ", "Y": "ỴỶỸҰ",
    "gamma": "Ғ", "ge": "ғ", "aa": "ạảấầẩẫậắằẳẵặǎụủǔǖǘǚǜỉịǐ", "b": "ẹẻẽếềểễệọỏốồổỗộǒɓɔөʋ", "f": "ƒ", "h": "ǹḿŉӣ", "k": "ƙ", "s": "ṣ", "v": "ɣүұ",
    "y": [*"ỵỷỹӯ", "y.short", "g.short"],
    "horn": "ơờớởỡợưừứửữự", "Horn": "ƠỜỚỞỠỢƯỪỨỬỮỰ", "crook": "ſɗƴ", "Crook": "ƘƳ", "foot": "қҳҗ", "Foot": "ҚҲҖ", "Shha": "Һ",
}
# the left side of the second letter
RIGHT = {
    "A": "ẠẢẤẦẨẪẬẮẰẲẴẶǍ", "C": "ỌỎỐỒỔỖỘǑƠỜỚỞỠỢӨ", "S": "ṢƆƐ", "V": "ƔӮ", "X": "ҖҲ", "Y": "ỴỶỸƳҰ",
    "a": "ạảấầẩẫậắằẳẵặǎ", "c": [*"ẹẻẽếềểễệọỏốồổỗộǒơờớởỡợɖɗө", "g.short"], "f": "ƒ", "h": "ɓƙſ", "ii": "ỉịǐ", "m": "ǹḿңқӣ", "s": "ṣɔ",
    "u": [*"ụủǔǖǘǚǜưừứửữựỵỷỹƴʋӯҷ", "y.short"], "v": "ɣүұ", "x": "ҳҗ",
}
PAIRS = """
horn : ii32 j32 c-14 a-15 m-10 u-10 s-10 v-6 x-8 z-8 t-4 f-3 dot-30 colon-12 dash-16 slash-6 quoter6 quotel4 quote6
Horn : C-15 A-22 S-10 T-6 V-6 Y-8 X-10 J-15 c-9 a-9 m-6 u-6 s-6 dot-28 dash-12 slash-8
crook : a-16 c-16 s-10 m-6 u-6 z-6 h38 ii26 t10 f10 dot-34 dash-16 quoter20 quotel18 quote22 close16 slash-10
Crook : a-8 c-10 C-4 u-4 dash-8
foot : c-8 a-2 dash-14 T-30 te-6
Foot : C-10 c-8 dash-16 v-8 te-8
Shha : T-28 V-10 Y-22 te-10 quoter-20 quote-18
"""
WANT, STEP, REACH = 22, 6, 3                     
SIGNS = ".,:;!?'\"“”’()[]-/"
# the accented letters that words of the new languages use besides the new ones
COMPANIONS = "àáâãèéêìíòóôõùúýăĩũđÀÁÂÃÈÉÊÌÍÒÓÔÕÙÚÝĂĨŨĐāēīōūŋńĀĒĪŌŪŊŃ"
LETTERS = accents.LETTERS + african.LETTERS + turkic.LETTERS


def join(kern):
    """Grow the classes and pairs of kern.py."""
    for old, new in (kern.LEFT, LEFT), (kern.RIGHT, RIGHT):
        for k, v in new.items():
            old[k] = [*old.get(k, ""), *v]
    kern.PAIRS = kern.PAIRS.rstrip("\n") + PAIRS


def script(c):
    return name(c, "").split()[0] if category(c)[0] == "L" else ""


def meet(a, b):
    """Whether two characters stand side by side in words."""
    if not script(a) or not script(b):
        return True
    return script(a) == script(b) and not (a.islower() and b.isupper()) and a != "Q"


def kerning(kern):
    """The value of any pair, from its own entry or from its classes."""
    left, right = ({c: k for k, v in table.items() for c in v} for table in (kern.LEFT, kern.RIGHT))
    value = {}
    for line in kern.PAIRS.strip().split("\n"):
        a, row = line.split(" : ")
        value |= {(a.strip(), k): int(v) for k, v in findall(r"([A-Za-z]+)(-?\d+)", row)}
    exceptions = kern.EXTRA_PAIRS.copy()
    return lambda a, b: exceptions.get((a, b), value.get((left.get(a), right.get(b)), 0))


def opened(G, kern, name, alike):
    """Feature code that moves the new letters apart from their neighbours, as far as their bases stand."""
    known = SIGNS + COMPANIONS + LETTERS
    others = [c for c in G if len(c) == 1 and (c in known or c.isascii() and c.isalpha() or script(c) == "CYRILLIC")]
    shared = {d: c for c, d in alike.items() if script(c) == "CYRILLIC"}      # A is also А, and stands beside Cyrillic letters
    kerned, reach = kerning(kern), range(-REACH, REACH + 1)
    right, left = {}, {}
    for c in others:
        near, right[c] = edges(G[c][1])
        left[c] = {y: min(near.get(y + d, inf) for d in reach) for y in range(min(near) - REACH, max(near) + REACH + 1)}

    def distance(a, b):
        rows = right[a].keys() & left[b].keys()
        return G[a][0] + kerned(a, b) + min((left[b][y] - right[a][y] for y in rows), default=inf)

    def plain(c):
        b = normalize("NFD", c)[0]
        return b if b in right else c

    def beside(a, b):
        return any(meet(x, y) for x in (a, shared.get(a, a)) for y in (b, shared.get(b, b)))

    need = {}
    for a in others:
        for b in others:
            if (a in LETTERS or b in LETTERS) and beside(a, b):
                x, y = plain(a), plain(b)
                goal = WANT if x in LETTERS or y in LETTERS else min(WANT, distance(x, y))
                # A downward return needs daylight beside a stem or tittle.
                if a in "ƴɗƙƘƳ" and b.isalpha():
                    goal = 64
                lack = goal - distance(a, b)
                if STEP / 2 < lack < inf:
                    need[a, b] = STEP * ceil(lack / STEP)

    return corrections(need, name, "room")


def approved_pairs(approved, original, kern, name):
    """Keep the original pair values in Latin, even for letters added
    to classes later (Ý, Ú, etc.). Shared glyphs like Ï and ï still
    need the extra room for Ї and ї in Cyrillic text.
    """
    current = kerning(kern)
    letters = sorted(c for c in approved if len(c) == 1)
    need = {}
    for a in letters:
        for b in letters:
            delta = original(a, b) - current(a, b)
            if delta:
                need[a, b] = delta
    return corrections(need, name, "approved", latin=True)


def corrections(need, name, lookup, latin=False):
    """Group equal rows and columns into a separate kerning lookup."""
    def groups(each, row):
        """The letters whose rows are the same."""
        found = {}
        for c in each:
            found.setdefault(row(c), []).append(c)
        return list(found.values())

    firsts, seconds = (list(dict.fromkeys(pair[i] for pair in need)) for i in (0, 1))
    rows = groups(firsts, lambda a: tuple(need.get((a, b), 0) for b in seconds))
    columns = groups(seconds, lambda b: tuple(need.get((a, b), 0) for a in firsts))
    names = lambda each: "[" + " ".join(name(c) for c in each) + "]"
    code = ["feature kern {"]
    if latin:
        code.append("  script latn;")
    code += [f"  lookup {lookup} {{", "    lookupflag IgnoreMarks;"]
    for row in rows:
        for column in columns:
            value = need.get((row[0], column[0]))
            if value:
                code.append(f"    pos {names(row)} {names(column)} {value};")
    code += [f"  }} {lookup};", "} kern;"]
    return "\n".join(code)
