"""OpenType: the dotted zero, and marks that find their letter and one another.

The rules are those of Exchequer Mono; the places are this font's.
"""
from unicodedata import category, normalize

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString

import cells
import marks
from build import MID
from combining import ABOVE, NARROW, STEPS, UNDER, name as form
from marks import BELOW, HORN, OGONEK, TURNED
from pen import U

DOTLESS = {"i": "ı", "j": "dotlessj", "ị": "i.dotbelow", "į": "i.ogonek"}
LOW, HIGH = 500, 714                    # where a mark sits: on the x-height, on the capitals
SHORT = {"g": "g.short", "y": "y.short", "j": "j.short", "dotlessj": "dotlessj.short"}
LONG_TAILS = "ŋŊƴ"
STILL = "\u0305", "\u0315"              # a line over the whole cell and a comma in its corner

# The middle of the foot of letters that do not stand over the middle, in old pixels.
FOOT = {
    "ɋ": (3.46, 3.4), "β": (5., 5.), "ρ": (5., 5.), "þ": (5., 5.), "p": (5., 5.), "q": (4., 4.), "µ": (5., 5.), "g": (7.48, 7.48),
    "y": (2.55, 2.55), "ƴ": (8.2, 8.3), "j": (1.95, 1.95), "ŋ": (2.2, 2.3), "Ŋ": (2.2, 2.3), "η": (4., 4.), "ђ": (2.2, 2.3),
    "ς": (3.4, 3.4), "ζ": (3.4, 3.4), "ξ": (3.4, 3.4), "Ƒ": (5.6, 5.8), "ƒ": (6., 6.2), "ɖ": (4., 4.),
    "φ": (2.4, 2.4), "ф": (2.4, 2.4), "ψ": (2.4, 2.4), "ү": (2.4, 2.4), "ұ": (2.4, 2.4), "Џ": (2.4, 2.4), "џ": (2.4, 2.4),
    "γ": (2.4, 2.4), "ɣ": (7.8, 7.9), "χ": (4.5, 4.5),
}
FOOT.update(dict.fromkeys("ҚқҢңҲҳҶҷЦцЩщҖҗ", (4., 4.)))
CROWN = {
    "г": (4.9, 4.9), "Γ": (4.6, 4.6), "ι": (3.4, 3.3), "α": (4.2, 4.2), "ɔ": (4.4, 4.4), "Ɔ": (4.4, 4.4), "f": (5.2, 5.2),
    "ɛ": (4.7, 4.7), "Ɛ": (4.7, 4.7), "У": (4.6, 4.6), "ƴ": (3.9, 3.9), "ď": (3.9, 3.9), "Ƴ": (4., 4.), "б": (4.5, 4.5),
}


class Features:
    def __init__(self, font, names, bold):
        self.font, self.names, self.bold = font, names, bold
        self.lines = []
        # A glyph that several letters share is one base.
        seen = {}
        for key, glyph in names.items():
            if len(key) == 1 and category(key).startswith("L"):
                seen.setdefault(glyph, key)
        for key in (*DOTLESS.values(), *SHORT.values()):
            seen[names[key]] = key
        self.bases = list(seen.values())

    def add(self, line): self.lines.append(line)

    def group(self, keys): return "[" + " ".join(self.names[key] for key in keys) + "]"

    def body(self, key):
        """The letter that decides where the marks of key go."""
        if key in SHORT.values():
            return "j" if key == "dotlessj.short" else key[0]
        if key in DOTLESS.values():
            return "j" if key == "dotlessj" else "i"
        base, *rest = normalize("NFD", key)
        return normalize("NFC", base + HORN) if HORN in rest else base

    def tall(self, key):
        if key in DOTLESS.values() or key in SHORT.values():
            return False
        body = self.body(key)
        glyph = self.font["glyf"][self.names[body if body in self.names else key]]
        return body not in "ijơư" and glyph.yMax > 600

    def anchors(self, key):
        body = self.body(key)

        def place(*tables):
            x = next((t[body] for t in tables if body in t), (4.5, 4.5))[self.bold]
            return round(x * U + MID)

        height = HIGH if self.tall(key) else LOW
        foot = place(FOOT, marks.FOOT)
        if any(m in UNDER for m in normalize("NFD", key)):
            foot = 150 if foot > 250 else 470           # clear of the mark that is there
        glyph = self.font["glyf"][self.names[key]]
        ogonek = marks.OGONEKS.get(body, (6.2, 6.2))[self.bold]
        if body in "yjqpgɋ":
            ogonek = {"y": 3., "j": 4.9, "q": 4., "p": 5.4, "g": 6.17, "ɋ": 3.6}[body]
        # High strokes at the right of slashed and horned letters.
        top = height + {"Ø": 52, "Ґ": 78, "Ơ": 39, "Ư": 39}.get(body, 0)
        return {"top": (place(CROWN, marks.CROWN), top), "still": (place(), top), "bottom": (foot, 0),
                "hook": (round(ogonek * U + MID), 0), "horn": (min(482, glyph.xMax - 72), height)}

    def classes(self):
        tagged = {tag: [form(c, tag) for c in ABOVE] for tag in ("cap", "short", "side", "third", "quarter")}
        self.add("@Bases = " + self.group(self.bases) + ";")
        self.add("@Tall = " + self.group(key for key in self.bases if self.tall(key)) + ";")
        self.add("@Upper = " + self.group(ABOVE) + ";")
        self.add("@Lower = " + self.group(UNDER) + ";")
        for title, tag in (("Caps", "cap"), ("Short", "short"), ("Side", "side"), ("Third", "third"),
                           ("Quarter", "quarter")):
            self.add(f"@{title} = " + self.group(tagged[tag]) + ";")
        self.add("@Paired = " + self.group(form(c, "pair") for c in UNDER) + ";")
        self.add("@AllTop = [@Upper @Caps @Short @Side @Third @Quarter];")
        self.add("@Wide = " + self.group(NARROW) + ";")
        self.add("@Narrow = " + self.group(form(c, "narrow") for c in NARROW) + ";")
        tails = self.group([form(BELOW, "small"), form(BELOW, "tail"), form(OGONEK, "tail")])
        self.add(f"@TailMarks = {tails};")
        self.add("@AllBottom = [@Lower @Paired @Narrow @TailMarks];")
        self.add("@ShortBowls = " + self.group(["g.short", "j.short", "dotlessj.short"]) + ";")
        self.add("@LongTails = " + self.group(key for key in self.bases if self.body(key) in LONG_TAILS) + ";")
        self.add(f"@Marks = [@AllTop @AllBottom {self.names[HORN]}];")
        self.add("table GDEF { GlyphClassDef @Bases, , @Marks, ; } GDEF;")

    def decompose(self, title, group):
        """Opens an accented letter, but only when another mark on that side must join."""
        self.add(f"lookup {title} {{")
        for key in self.bases:
            if len(key) > 1:
                continue
            parts = normalize("NFD", key)
            taken = [m for m in parts[1:] if m in group]
            rest = normalize("NFC", "".join(p for p in parts if p not in group))
            if key == "ģ":
                if group is UNDER:
                    continue
                rest, taken = "g", [TURNED]
            if taken and rest in self.names:
                self.add(f"sub {self.names[key]} by " + " ".join(self.names[p] for p in [rest, *taken]) + ";")
        self.add(f"}} {title};")

    def substitutions(self):
        self.decompose("ExpandUpper", ABOVE)
        self.decompose("ExpandLower", UNDER)
        self.add("@Dotted = " + self.group(DOTLESS) + ";")
        self.add("@Bare = " + self.group(DOTLESS.values()) + ";")
        self.add("@FullTail = " + self.group(SHORT) + ";")
        self.add("@ShortTail = " + self.group(SHORT.values()) + ";")
        marked = [k for k in self.bases if self.body(k) in SHORT and k not in SHORT and len(k) == 1]
        self.add("@MarkedTail = " + self.group(marked) + ";")
        self.add(f"""
            lookup MakeSide {{ sub @Upper by @Side; }} MakeSide;
            lookup MakeShort {{ sub @Upper by @Short; }} MakeShort;
            lookup MakeThird {{ sub @Upper by @Third; }} MakeThird;
            lookup MakeQuarter {{ sub @Upper by @Quarter; }} MakeQuarter;
            lookup MakePair {{ sub @Lower by @Paired; }} MakePair;

            feature ccmp {{
                sub {self.names['█']} by {cells.FULL};
                lookup MoreAbove {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Bases' lookup ExpandUpper @Upper;
                }} MoreAbove;
                lookup MoreBelow {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Bases' lookup ExpandLower @Lower;
                }} MoreBelow;
                lookup OpenTail {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @MarkedTail' lookup ExpandUpper @Lower;
                }} OpenTail;
                lookup RemoveDot {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Dotted' @Upper by @Bare;
                }} RemoveDot;
                lookup ShortenTail {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @FullTail' @Lower by @ShortTail;
                }} ShortenTail;
                lookup StackAbove {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Upper' lookup MakeQuarter @Upper' lookup MakeQuarter
                        @Upper' lookup MakeQuarter @Upper' lookup MakeQuarter;
                    sub @Upper' lookup MakeThird @Upper' lookup MakeThird @Upper' lookup MakeThird;
                    sub @Tall @Upper' lookup MakeSide @Upper' lookup MakeSide;
                    sub @Upper' lookup MakeShort @Upper' lookup MakeShort;
                }} StackAbove;
                lookup OneAbove {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Tall @Upper' by @Caps;
                }} OneAbove;
                lookup TwoBelow {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Lower' lookup MakePair @Lower' lookup MakePair;
                }} TwoBelow;
                lookup TightTail {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @ShortTail @Wide' by @Narrow;
                    sub @ShortBowls {self.names[BELOW]}' by {self.names[form(BELOW, 'tail')]};
                    sub [j.short dotlessj.short] {self.names[OGONEK]}' by {self.names[form(OGONEK, 'tail')]};
                    sub @LongTails {self.names[BELOW]}' by {self.names[form(BELOW, 'small')]};
                }} TightTail;
            }} ccmp;

            feature zero {{ sub zero by zero.dotted; }} zero;""")

    def positions(self):
        x = round(4.5 * U + MID)
        steps = {tag.title(): round(step * U) for tag, step in STEPS.items()}
        for group, picked in (("still", STILL), ("top", [c for c in ABOVE if c not in STILL])):
            self.add("markClass " + self.group(picked) + f" <anchor {x} {LOW}> @{group};")
            self.add("markClass " + self.group(form(c, "cap") for c in picked) + f" <anchor {x} {HIGH}> @{group};")
        self.add(f"markClass @Short <anchor {x} {LOW}> @top;")
        self.add(f"markClass [@Side @Third @Quarter] <anchor {x} {HIGH}> @top;")
        self.add("markClass " + self.group(c for c in UNDER if c != OGONEK) + f" <anchor {x} 0> @bottom;")
        dots = self.group([form(BELOW, "small"), form(BELOW, "tail")])
        self.add(f"markClass [@Paired @Narrow] <anchor {x} 0> @bottom;")
        self.add(f"markClass {dots} <anchor {x} 0> @bottom;")
        hooks = self.group([OGONEK, form(OGONEK, "tail")])
        self.add(f"markClass {hooks} <anchor {x} 0> @hook;")
        self.add(f"markClass {self.names[HORN]} <anchor 482 {LOW}> @horn;")
        self.add("feature mark {")
        for key in self.bases:
            places = " ".join(f"<anchor {a} {b}> mark @{group}" for group, (a, b) in self.anchors(key).items())
            self.add(f"pos base {self.names[key]} {places};")
        self.add("} mark;")
        climb = 171                                     # from one short mark to the next
        self.add(f"""
            feature mkmk {{
                lookup Above {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    pos mark @Short <anchor {x} {LOW + climb}> mark @top;
                    pos mark @Side <anchor {x + steps['Side']} {HIGH}> mark @top;
                    pos mark @Third <anchor {x + steps['Third']} {HIGH}> mark @top;
                    pos mark @Quarter <anchor {x + steps['Quarter']} {HIGH}> mark @top;
                    pos mark @Upper <anchor {x} {LOW + climb}> mark @top;
                    pos mark @Caps <anchor {x} {HIGH + climb}> mark @top;
                }} Above;
                lookup Below {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    pos mark @Paired <anchor {x + round(4 * U)} 0> mark @bottom;
                    pos mark @Lower <anchor {x} -200> mark @bottom;
                }} Below;
            }} mkmk;""")

    def install(self):
        for script in ("DFLT", "latn", "grek", "cyrl"):
            self.add(f"languagesystem {script} dflt;")
        self.classes()
        self.substitutions()
        self.positions()
        addOpenTypeFeaturesFromString(self.font, "\n".join(self.lines))


def install(font, names, bold):
    Features(font, names, bold).install()
