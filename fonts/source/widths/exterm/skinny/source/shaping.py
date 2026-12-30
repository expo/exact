"""OpenType: the dotted zero, full blocks that join, and marks that find their letter and one another.

The rules are those of Exchequer Mono and of Exterm; the places are this font's.
"""
from unicodedata import category, normalize

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString

import accents
import cells
from accents import ABOVE, BELOW, HORN, OGONEK, STEPS, TURNED, UNDER, name as form

DOTLESS = {"i": "ı", "j": "dotlessj", "ị": "i.dotbelow", "į": "i.ogonek"}
LOW, HIGH = 500, 714                    # where a mark sits: on the x-height, on the capitals
LONG_TAILS = "gjyĳŋŊƴɣƑƒђγζξςφχψфүұЏџ"
DEEP, DEEP_DOT = -186, -118             # how much lower a mark hangs under a long tail, and the small dot
OVER_SLASH = {"Ø": 34, "ø": 34}
STILL = "\u0305", "\u0315"              # a line over the whole cell and a comma in its corner

# How far the marks of the other letters stand from the middle, as (Regular, Bold).
FOOT = {"ŋ": (-60, -60), "Ŋ": (-60, -60), "ƴ": (0, 0), "Ƒ": (60, 60), "ƒ": (70, 70), "ɖ": (-40, -40)}
FOOT.update(dict.fromkeys("βρþp\u00b5\u03bc", (56, 66)))
FOOT.update(dict.fromkeys("qη", (-56, -66)))
FOOT.update(dict.fromkeys("ҚқҢңҲҳҶҷЦцЩщҖҗ", (-30, -30)))
CROWN = {"г": (14, 14), "Γ": (10, 10), "ι": (-40, -44), "α": (-14, -14), "ɔ": (-6, -6), "Ɔ": (-6, -6), "f": (50, 50),
         "ɛ": (10, 10),
         "Ɛ": (10, 10), "У": (4, 4), "ƴ": (-40, -40), "ď": (-30, -30), "Ƴ": (-30, -30)}


class Features:
    def __init__(self, font, names, bold):
        self.font, self.names, self.bold = font, names, bold
        self.lines = []
        seen = {}                       # a glyph that several letters share is one base
        for key, glyph in names.items():
            if len(key) == 1 and category(key).startswith("L"):
                seen.setdefault(glyph, key)
        for key in ("dotlessj", "i.dotbelow", "i.ogonek"):
            seen[names[key]] = key
        self.bases = list(seen.values())

    def add(self, line):
        self.lines.append(line)

    def group(self, keys):
        return "[" + " ".join(self.names[key] for key in keys) + "]"

    def body(self, key):
        """The letter that decides where the marks of key go."""
        if key in DOTLESS.values():
            return "j" if key == "dotlessj" else "i"
        base, *rest = normalize("NFD", key)
        return normalize("NFC", base + HORN) if HORN in rest else base

    def tall(self, key):
        body = self.body(key)
        if key in DOTLESS.values() or body in "ijơư":
            return False
        return self.font["glyf"][self.names[body if body in self.names else key]].yMax > 600

    def anchors(self, key):
        body = self.body(key)

        def place(*tables):
            return 215 + next((t[body] for t in tables if body in t), (0, 0))[self.bold]

        height = (HIGH if self.tall(key) else LOW) + OVER_SLASH.get(body, 0)
        foot = place(FOOT, accents.FOOT)
        if any(m in UNDER for m in normalize("NFD", key)):
            foot = 98 if foot > 170 else 320            # clear of the mark that is there
        ogonek = accents.OGONEKS.get(body, (264, 264))[self.bold]
        edge = min(self.font["glyf"][self.names[key]].xMax, 372)
        return {"top": (place(CROWN, accents.CROWN), height), "still": (215, height),
                "bottom": (foot, DEEP if body in LONG_TAILS else 0),
                "hook": (ogonek, 0), "horn": (edge, height)}

    def classes(self):
        self.add("@Bases = " + self.group(self.bases) + ";")
        self.add("@Tall = " + self.group(key for key in self.bases if self.tall(key)) + ";")
        self.add("@Upper = " + self.group(ABOVE) + ";")
        self.add("@Lower = " + self.group(UNDER) + ";")
        for title, tag in (("Caps", "cap"), ("Short", "short"), ("Side", "side"), ("Third", "third"),
                           ("Quarter", "quarter")):
            self.add(f"@{title} = " + self.group(form(c, tag) for c in ABOVE) + ";")
        self.add("@Paired = " + self.group(form(c, "pair") for c in UNDER) + ";")
        self.add("@AllTop = [@Upper @Caps @Short @Side @Third @Quarter];")
        self.add(f"@AllBottom = [@Lower @Paired {self.names[form(BELOW, 'small')]}];")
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
        self.add(f"""
            lookup MakeSide {{ sub @Upper by @Side; }} MakeSide;
            lookup MakeShort {{ sub @Upper by @Short; }} MakeShort;
            lookup MakeThird {{ sub @Upper by @Third; }} MakeThird;
            lookup MakeQuarter {{ sub @Upper by @Quarter; }} MakeQuarter;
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
                    sub @Tall @Upper' by @Caps;
                }} OneAbove;
                lookup TwoBelow {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Lower' lookup MakePair @Lower' lookup MakePair;
                }} TwoBelow;
                lookup TightTail {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @LongTails {self.names[BELOW]}' by {self.names[form(BELOW, 'small')]};
                }} TightTail;
                lookup JoinBlocks {{
                    sub {self.names["█"]}' {self.group(cells.FULL_LEFT)} by {self.names[cells.JOINED]};
                }} JoinBlocks;
            }} ccmp;

            feature zero {{ sub zero by zero.dot; }} zero;""")

    def positions(self):
        x = 215
        steps = {tag.title(): step for tag, step in STEPS.items()}
        for group, picked in (("still", STILL), ("top", [c for c in ABOVE if c not in STILL])):
            self.add("markClass " + self.group(picked) + f" <anchor {x} {LOW}> @{group};")
            self.add("markClass " + self.group(form(c, "cap") for c in picked) + f" <anchor {x} {HIGH}> @{group};")
        self.add(f"markClass @Short <anchor {x} {LOW}> @top;")
        self.add(f"markClass [@Side @Third @Quarter] <anchor {x} {HIGH}> @top;")
        self.add("markClass " + self.group(c for c in UNDER if c != OGONEK) + f" <anchor {x} 0> @bottom;")
        self.add(f"markClass @Paired <anchor {x} 0> @bottom;")
        self.add(f"markClass {self.names[form(BELOW, 'small')]} <anchor {x} {DEEP - DEEP_DOT}> @bottom;")
        self.add(f"markClass {self.names[OGONEK]} <anchor {x} 0> @hook;")
        self.add(f"markClass {self.names[HORN]} <anchor 358 {LOW}> @horn;")
        self.add("feature mark {")
        for key in self.bases:
            places = " ".join(f"<anchor {a} {b}> mark @{group}" for group, (a, b) in self.anchors(key).items())
            self.add(f"pos base {self.names[key]} {places};")
        self.add("} mark;")
        climb = 170                                     # from one short mark to the next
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
                    pos mark @Paired <anchor {x + 206} 0> mark @bottom;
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
