"""OpenType mark attachment and contextual accents for the Skinny designs."""
from unicodedata import category, normalize

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString

from tones import ABOVE, BELOW, DOTLESS, HORN, OGONEK, alternate, capmark, crown, foot
import spacing


def model(c):
    if c in ('dotlessj', 'i.dotbelow', 'i.ogonek'):
        return 'j' if c == 'dotlessj' else 'i'
    parts = normalize('NFD', c)
    if HORN in parts:
        return normalize('NFC', parts[0]+HORN)
    return parts[0]


# When a descender crosses the interval between two lower accents, the
# second one attaches independently to the base. A positive y shift fits
# it inside a returning curve. The other pairs chain by mark-to-mark.
TAIL_PAIRS = {
    c: ((first, 0), (last, rise))
    for group, first, last, rise in (
        ('g', 452, 208, 132), ('jј', 422, 142, 132), ('ĳ', 50, 216, 132),
        ('Ŋŋ', 68, 233, 132), ('ɣ', 452, 48, 0), ('χ', 250, 246, 87),
        ('γφψүұџЏф', 102, 398, 0), ('ƴyу', 355, 451, 0),
        ('µμpβρрþ', 270, 378, 0), ('qηɖ', 111, 223, 0),
        ('Ƒƒ', 308, 413, 0), ('ζξς', 76, 181, 0), ('ђ', 60, 161, 0),
        ('Дд', 193, 307, 0), ('Q', 101, 212, 0),
        ('ҚқҢңҲҳҶҷЦцЩщҖҗ', 135, 279, 0),
    )
    for c in group
}


class Features:
    def __init__(self, font, cmap, p):
        self.p = p
        self.glyf = font['glyf']
        self.names = {chr(cp): label for cp, label in cmap.items()}
        self.names.update({name: name for name in font.getGlyphOrder() if len(name) > 1})
        self.bases = [c for c in self.names if len(c) == 1 and category(c)[0] == 'L']
        self.bases.extend(['dotlessj', 'i.dotbelow', 'i.ogonek', *'0123456789'])
        self.fea = [f'languagesystem {s} dflt;' for s in ('DFLT', 'latn', 'grek', 'cyrl')]

    def level(self, c):
        base = model(c)
        if c in DOTLESS.values() or base in 'ơưґ':
            return self.p.X
        if base in 'ƠƯҐ':
            return 722
        high = self.glyf[self.names.get(base, self.names[c])].yMax
        if high > 751:
            return 747
        return 722 if high > 600 else self.p.X

    def anchors(self, c):
        p = self.p
        base, height = model(c), self.level(c)
        top, bottom = crown(base), foot(p, base)
        if base in 'γφψүұџЏф':
            bottom = 103
        elif base in 'ҚқҢңҲҳҶҷЦцЩщҖҗ':
            bottom = 211
        elif base in 'βμµρрþp':
            bottom = 312
        elif base in 'ςζξ':
            bottom = 132
        elif base in 'Qɖqη':
            bottom = 185
        elif base == 'ђ':
            bottom = 108
        low, mate = TAIL_PAIRS.get(base, ((154, 0), (443, 0)))
        right = self.glyf[self.names[c]].xMax
        ogonek = min(478, right)
        if base in 'oOeEGUuCQcsa':
            ogonek = min(ogonek, 372)
        return {
            'top': (max(186, top), height),
            'wide': (min(281, max(219, top)), height),
            'row': (250, height),
            'beside': (185, height),
            'bottom': (bottom, 0),
            'pair': (250, 0),
            'low': low, 'mate': mate,
            'hook': (ogonek, 0),
            'horn': (min(388, right-59), height),
        }

    def add(self, line):
        self.fea.append(line)

    def group(self, keys):
        return '[' + ' '.join(self.names[c] for c in keys) + ']'

    def classes(self):
        self.add('@Bases = ' + self.group(self.bases) + ';')
        self.add('@Tall = ' + self.group(c for c in self.bases if self.level(c) == 722) + ';')
        self.add('@High = ' + self.group(c for c in self.bases if self.level(c) > 722) + ';')
        self.add('@Upper = ' + self.group(ABOVE) + ';')
        self.add('@Lower = ' + self.group(BELOW) + ';')
        self.add('@Short = ' + self.group(alternate(c, 'short') for c in ABOVE) + ';')
        self.add('@Side = ' + self.group(alternate(c, 'side') for c in ABOVE) + ';')
        self.add('@Caps = ' + self.group(capmark(c) for c in ABOVE) + ';')
        self.add('@Paired = ' + self.group(alternate(c, 'pair') for c in BELOW) + ';')
        self.add('@Third = ' + self.group(alternate(c, 'third') for c in ABOVE) + ';')
        self.add('@Quarter = ' + self.group(alternate(c, 'quarter') for c in ABOVE) + ';')
        self.add('@Beside = ' + self.group(alternate(c, 'horn') for c in ABOVE) + ';')
        self.add('@Tail = ' + self.group(alternate(c, 'tail') for c in BELOW) + ';')
        self.add('@Stem = ' + self.group(alternate(c, 'stem') for c in BELOW) + ';')
        self.add('@Low = ' + self.group(alternate(c, 'small') for c in BELOW) + ';')
        self.add('@Inset = ' + self.group(alternate(c, 'inset') for c in BELOW) + ';')
        self.add('@Mate = ' + self.group(alternate(c, 'mate') for c in BELOW) + ';')
        self.add('@AllTop = [@Upper @Short @Side @Third @Quarter @Caps @Beside];')
        self.add('@UpperOrHorn = [@AllTop uni031B];')
        self.add('@AllBottom = [@Lower @Paired @Tail @Stem @Low @Mate @Inset];')
        for name, models in (('LongTails', 'gŊŋĳɣχjј'), ('Horns', 'ƠơƯưҐґ'),
                             ('Narrow', 'γφψүұџЏфyуƴ'), ('Tails', TAIL_PAIRS),
                             ('Descenders', 'µμpβηρрþqƑƒɖζξςђДдQ')):
            group = self.group(c for c in self.bases if model(c) in models)
            self.add(f'@{name} = {group};')
        self.add('@Marks = [@AllTop @AllBottom ' + self.names[HORN] + '];')
        self.add('table GDEF { GlyphClassDef @Bases, , @Marks, ; } GDEF;')

    def decompose(self, name, marks):
        # Only expand an existing accent when a second mark needs space.
        # Ordinary NFC text keeps its original outlines and glyph count.
        self.add(f'lookup {name} {{')
        for c in self.bases:
            if len(c) != 1:
                continue
            parts = normalize('NFD', c)
            accents = [m for m in parts[1:] if m in marks]
            body = normalize('NFC', ''.join(p for p in parts if p not in marks))
            if c == 'ģ':
                if marks == BELOW:
                    continue
                body, accents = 'g', ['\u0312']
            if not accents or body not in self.names:
                continue
            output = ' '.join(self.names[key] for key in [body, *accents])
            self.add(f'sub {self.names[c]} by {output};')
        self.add(f'}} {name};')

    def substitutions(self):
        self.decompose('ExpandUpper', ABOVE)
        self.decompose('ExpandLower', BELOW)
        self.add(f'@Dotted = {self.group(DOTLESS)};')
        self.add(f'@Bare = {self.group(DOTLESS.values())};')
        self.add("""
            lookup MakeSide { sub @Upper by @Side; } MakeSide;
            lookup MakeShort { sub @Upper by @Short; } MakeShort;
            lookup MakeQuarter { sub @Upper by @Quarter; } MakeQuarter;
            lookup MakeThird { sub @Upper by @Third; } MakeThird;
            lookup MakeInset { sub @Lower by @Inset; } MakeInset;
            lookup MakeMate { sub @Lower by @Mate; } MakeMate;
            lookup MakeLow { sub @Lower by @Low; } MakeLow;
            lookup MakePair { sub @Lower by @Paired; } MakePair;

            feature ccmp {
                lookup MoreAbove {
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Bases' lookup ExpandUpper @Upper;
                } MoreAbove;
                lookup MoreBelow {
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Bases' lookup ExpandLower @Lower;
                } MoreBelow;
                lookup RemoveDot {
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Dotted' @Upper by @Bare;
                } RemoveDot;
                lookup StackAbove {
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Upper' lookup MakeQuarter @Upper' lookup MakeQuarter
                        @Upper' lookup MakeQuarter @Upper' lookup MakeQuarter;
                    sub @Horns @Upper' lookup MakeQuarter @Upper' lookup MakeQuarter
                        @Upper' lookup MakeQuarter;
                    sub @Upper' lookup MakeThird @Upper' lookup MakeThird @Upper' lookup MakeThird;
                    sub @Horns @Upper' lookup MakeThird @Upper' lookup MakeThird;
                    sub [@Tall @High] @Upper' lookup MakeSide @Upper' lookup MakeSide;
                    sub @Upper' lookup MakeShort @Upper' lookup MakeShort;
                } StackAbove;
                lookup BesideHorn {
                    lookupflag UseMarkFilteringSet @UpperOrHorn;
                    sub uni031B @Upper' by @Beside;
                } BesideHorn;
                lookup OneAbove {
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Horns @Upper' by @Beside;
                    sub @Tall @Upper' by @Caps;
                    sub @High @Upper' by @Short;
                } OneAbove;
                lookup StackBelow {
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Lower' lookup MakeLow @Lower' lookup MakeLow @Lower' lookup MakeLow;
                    sub @LongTails @Lower' lookup MakeLow @Lower' lookup MakeInset;
                    sub @Tails @Lower' lookup MakeLow @Lower' lookup MakeMate;
                    sub @Lower' lookup MakePair @Lower' lookup MakePair;
                } StackBelow;
                lookup TightTail {
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @LongTails @Lower' by @Low;
                    sub @Narrow @Lower' by @Stem;
                    sub @Descenders @Lower' by @Tail;
                } TightTail;
            } ccmp;""")

    def marks(self):
        x = self.p.X
        # A long rule centres on the cell. An acute follows the narrower
        # part of L or j. Give the very wide combinations their own limits.
        wide = set('\u0302\u0303\u0304\u0306\u0308\u030b\u030c\u030f\u0310\u0311\u0315\u031a')
        for cap, level in ((False, x), (True, 722)):
            for name, marks in [('row', ['\u0305']), ('wide', sorted(wide)),
                                ('top', [c for c in ABOVE if c not in wide and c != '\u0305'])]:
                group = self.group(capmark(c) if cap else c for c in marks)
                self.add(f'markClass {group} <anchor 250 {level}> @{name};')
        self.add(f'markClass @Short <anchor 250 {x}> @wide;')
        self.add('markClass [@Side @Third @Quarter] <anchor 250 722> @row;')
        self.add('markClass @Beside <anchor 250 722> @beside;')
        self.add('markClass ' + self.group(c for c in BELOW if c != OGONEK)
                 + ' <anchor 250 0> @bottom;')
        self.add('markClass [@Tail @Stem] <anchor 250 0> @bottom;')
        self.add('markClass @Paired <anchor 250 0> @pair;')
        self.add('markClass [@Mate @Inset] <anchor 250 0> @mate;')
        self.add('markClass @Low <anchor 250 0> @low;')
        self.add(f'markClass {self.names[OGONEK]} <anchor 250 0> @hook;')
        self.add(f'markClass {self.names[HORN]} <anchor 250 {x}> @horn;')
        self.add('feature mark {')
        for c in self.bases:
            items = self.anchors(c)
            pos = ' '.join(f'<anchor {a} {b}> mark @{group}' for group, (a, b) in items.items())
            self.add(f'pos base {self.names[c]} {pos};')
        self.add('} mark;')
        self.add(f"""
            feature mkmk {{
                lookup Above {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    pos mark @Short <anchor 250 {x+194}> mark @wide;
                    pos mark @Side <anchor 476 722> mark @row;
                    pos mark @Third <anchor 407 722> mark @row;
                    pos mark @Quarter <anchor 370 722> mark @row;
                    pos mark @Upper <anchor 250 {x+237}> mark @top;
                    pos mark @Caps <anchor 250 913> mark @top;
                }} Above;
                lookup Below {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    pos mark @Paired <anchor 470 0> mark @pair;
                    pos mark @Low <anchor 346 0> mark @low;
                    pos mark @Lower <anchor 250 -219> mark @bottom;
                }} Below;
            }} mkmk;""")


def install(font, cmap, outlines, p):
    features = Features(font, cmap, p)
    features.classes()
    features.substitutions()
    features.marks()
    features.add(spacing.feature(cmap, outlines, p.bold))
    font.cfg['fontTools.otlLib.optimize.gpos:COMPRESSION_LEVEL'] = 0
    addOpenTypeFeaturesFromString(font, '\n'.join(features.fea))
