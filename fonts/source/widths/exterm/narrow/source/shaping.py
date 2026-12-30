"""OpenType: the dotted zero, and marks that find their letter and one another.

The rules are those of Exchequer Mono; the places are this font's.
"""
from unicodedata import category, normalize

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString

import marks
import cells
from marks import ABOVE, STEPS, UNDER, CLIMB, form
from marks import HORN, OGONEK, TURNED

DOTLESS = {"i": "ı", "j": "dotlessj", "ị": "i.dotbelow", "į": "i.ogonek"}
LOW, HIGH = 500, 714
LONG_TAILS = "gjyƴɣĳŊŋђ"
NARROW = "βρþpqµηɖƒƑςζξγφψүұџЏфҚқҢңҲҳҶҷЦцЩщҖҗQχДдØø"
STILL = "\u0305", "\u0315", "\u031a"

class Features:
    def __init__(self, font, names, bold):
        self.font, self.names, self.bold = font, names, bold
        self.lines = []
        # A glyph that several letters share is one base.
        seen = {}
        for key, glyph in names.items():
            if len(key) == 1 and category(key).startswith("L"):
                seen.setdefault(glyph, key)
        for key in ("dotlessj", "i.dotbelow", "i.ogonek"):
            seen[names[key]] = key
        self.bases = list(seen.values())

    def add(self, line): self.lines.append(line)

    def group(self, keys): return "[" + " ".join(self.names[key] for key in keys) + "]"

    def body(self, key):
        """The letter that decides where the marks of key go."""
        if key in DOTLESS.values():
            return "j" if key == "dotlessj" else "i"
        base, *rest = normalize("NFD", key)
        if HORN in rest:
            return normalize("NFC", base + HORN)
        return {"у": "y", "ј": "j", "і": "i"}.get(base, base)

    def tall(self, key):
        if key in DOTLESS.values():
            return False
        body = self.body(key)
        glyph = self.font["glyf"][self.names[body if body in self.names else key]]
        return body not in "ijơư" and glyph.yMax > 600

    def anchors(self, key):
        body = self.body(key)
        height = HIGH if self.tall(key) else LOW
        foot = marks.FOOT.get(body, 250)
        # A high accent above the intact letter clears the original overshoot.
        # Side-by-side stacks have an anchor of their own on the cell centre.
        x = max(191, min(309, marks.CROWN.get(body, 250)))
        ogonek = marks.OGONEKS.get(body, 320)
        right = self.font["glyf"][self.names[key]].xMax
        # Two marks fit into the same opening beside the descender of p.
        if body in NARROW:
            pair_start = foot-52
        elif body in LONG_TAILS:
            pair_start = foot
        else:
            pair_start = 146
        return {"top": (x, height), "still": (250, height), "row": (250, height),
                "bottom": (foot, 0), "tail": (pair_start, 0), "hook": (ogonek, 0), "pair": (250, 0),
                "horn": (min(350, right-51), height)}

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
        self.add("@VeryHigh = " + self.group(form(c, "high") for c in STILL) + ";")
        self.add("@HighMarks = " + self.group(STILL) + ";")
        self.add("@AllTop = [@Upper @Caps @Short @Side @Third @Quarter @VeryHigh];")
        self.add("@Tucked = " + self.group(form(c, "tail") for c in UNDER) + ";")
        self.add("@Narrow = " + self.group(form(c, "narrow") for c in UNDER) + ";")
        self.add("@LeftFoot = " + self.group(form(c, "left") for c in UNDER) + ";")
        self.add("@AllBottom = [@Lower @Paired @Tucked @Narrow @LeftFoot];")
        self.add("@SideFeet = " + self.group(k for k in self.bases if self.body(k) in NARROW) + ";")
        self.add("@LongTails = " + self.group(key for key in self.bases if self.body(key) in LONG_TAILS) + ";")
        self.add(f"@Marks = [@AllTop @AllBottom {self.names[HORN]}];")
        self.add("table GDEF { GlyphClassDef @Bases, , @Marks, ; } GDEF;")

    def decompose(self, title, group):
        """Opens an accented letter, but only when another mark on that side must join."""
        self.add(f"lookup {title} {{")
        for key in self.bases:
            parts = normalize("NFD", key)
            taken = [m for m in parts[1:] if m in group]
            rest = normalize("NFC", "".join(p for p in parts if p not in group))
            if key == "ỵ" and group is UNDER:
                # Leave the dot on the left, with the right corner free.
                continue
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
        self.block_joins()
        self.add(f"""
            lookup MakeSide {{ sub @Upper by @Side; }} MakeSide;
            lookup MakeShort {{ sub @Upper by @Short; }} MakeShort;
            lookup MakeThird {{ sub @Upper by @Third; }} MakeThird;
            lookup MakeQuarter {{ sub @Upper by @Quarter; }} MakeQuarter;
            lookup MakeLeft {{ sub @Lower by @LeftFoot; }} MakeLeft;
            lookup MakeRight {{ sub @Lower by @Tucked; }} MakeRight;
            lookup MakePair {{ sub @Lower by @Paired; }} MakePair;

            feature ccmp {{
                lookup MoreAbove {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Bases' lookup ExpandUpper @Upper;
                }} MoreAbove;
                lookup MoreBelow {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Bases' lookup ExpandLower @Lower;
                }} MoreBelow;
                lookup RemoveDot {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Dotted' @Upper by @Bare;
                }} RemoveDot;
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
                    sub {self.names['Ґ']} @HighMarks' by @VeryHigh;
                    sub @Tall @Upper' by @Caps;
                }} OneAbove;
                lookup TightTail {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @LongTails @Lower' lookup MakeLeft @Lower' lookup MakeRight;
                    sub @LongTails @Lower' by @Tucked;
                    sub @SideFeet @Lower' lookup MakeRight @Lower' lookup MakeRight;
                    sub @SideFeet @Lower' by @Narrow;
                }} TightTail;
                lookup GroupBelow {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Lower' lookup MakeRight @Lower' lookup MakeRight @Lower' lookup MakeRight
                        @Lower' lookup MakeRight;
                    sub @Lower' lookup MakeRight @Lower' lookup MakeRight @Lower' lookup MakeRight;
                    sub @Lower' lookup MakePair @Lower' lookup MakePair;
                }} GroupBelow;
            }} ccmp;

            feature zero {{ sub zero by zero.dot; }} zero;""")

    def block_joins(self):
        """The right edge needs extra ink only between consecutive cells."""
        edges = cells.edge_masks()
        groups = {}
        for ch, (left, right) in edges.items():
            if right:
                groups.setdefault(right, []).append(ch)
        substitutions = []
        for i, (edge, forms) in enumerate(groups.items()):
            follows = [c for c, (start, end) in edges.items() if start & edge]
            self.add(f"@Blocks{i} = " + self.group(follows) + ";")
            self.add(f"@Right{i} = " + self.group(forms) + ";")
            self.add(f"@Join{i} = " + self.group(cells.connected(c) for c in forms) + ";")
            substitutions.append(f"sub @Right{i}' @Blocks{i} by @Join{i};")
        self.add("feature ccmp { lookup JoinBlocks {")
        self.lines.extend(substitutions)
        self.add("} JoinBlocks; } ccmp;")

    def positions(self):
        x = 250
        steps = {tag.title(): step for tag, step in STEPS.items()}
        for group, picked in (("still", STILL), ("top", [c for c in ABOVE if c not in STILL])):
            self.add("markClass " + self.group(picked) + f" <anchor {x} {LOW}> @{group};")
            self.add("markClass " + self.group(form(c, "cap") for c in picked) + f" <anchor {x} {HIGH}> @{group};")
        self.add(f"markClass @VeryHigh <anchor {x} {HIGH}> @still;")
        self.add(f"markClass @Short <anchor {x} {LOW}> @top;")
        self.add(f"markClass [@Side @Third @Quarter] <anchor {x} {HIGH}> @row;")
        self.add("markClass " + self.group(c for c in UNDER if c != OGONEK) + f" <anchor {x} 0> @bottom;")
        self.add(f"markClass @Narrow <anchor {x} 0> @bottom;")
        self.add(f"markClass @Tucked <anchor {x} 0> @tail;")
        self.add(f"markClass [@Paired @LeftFoot] <anchor {x} 0> @pair;")
        self.add(f"markClass {self.names[OGONEK]} <anchor {x} 0> @hook;")
        self.add(f"markClass {self.names[HORN]} <anchor 350 {LOW}> @horn;")
        self.add("feature mark {")
        for key in self.bases:
            places = " ".join(f"<anchor {a} {b}> mark @{group}" for group, (a, b) in self.anchors(key).items())
            self.add(f"pos base {self.names[key]} {places};")
        self.add("} mark;")
        climb = CLIMB
        self.add(f"""
            feature mkmk {{
                lookup Above {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    pos mark @Short <anchor {x} {LOW + climb}> mark @top;
                    pos mark @Side <anchor {x + steps['Side']} {HIGH}> mark @row;
                    pos mark @Third <anchor {x + steps['Third']} {HIGH}> mark @row;
                    pos mark @Quarter <anchor {x + steps['Quarter']} {HIGH}> mark @row;
                    pos mark @Upper <anchor {x} {LOW + climb}> mark @top;
                    pos mark @Caps <anchor {x} {HIGH + climb}> mark @top;
                }} Above;
                lookup Below {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    pos mark @LeftFoot <anchor 459 0> mark @tail;
                    pos mark @Tucked <anchor {x + 104} 0> mark @tail;
                    pos mark @Paired <anchor {x + 248} 0> mark @pair;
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
