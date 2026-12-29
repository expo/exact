"""Anchors, accent alternates, and optical pair placement within fixed cells."""
from unicodedata import category, combining, normalize

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString

from diacritics import capmark, crown, foot
from draw import oval
from parts import fit, portion


MARKS = [chr(i) for i in range(0x300, 0x329)]
ABOVE = [c for c in MARKS if combining(c) >= 230]
BELOW = [c for c in MARKS if combining(c) in (202, 220)]
HORN = '\u031b'
OGONEK = '\u0328'
DOTLESS = {'i': 'ı', 'j': 'dotlessj', 'і': 'ı', 'ј': 'dotlessj',
           'ị': 'i.dotbelow', 'į': 'i.ogonek'}


def alternate(c, tag):
    return f'mark{ord(c):04X}.{tag}'


def draw(g):
    for c in 'ịį':
        g[DOTLESS[c]] = portion(g[c], lambda x, y, r, t: t < 600)
    g['smallDotBelow'] = oval(300, -181, g.w(48, 55))
    for c in ABOVE:
        p = g[c]
        x, y, r, t = p.bounds
        if capmark(c) not in g:
            g[capmark(c)] = fit(p, x, 789, r, min(959, 789+t-y))
        # Two marks fit vertically over x-height. On caps give each its
        # own half of the available width, keeping the full rise.
        height = min(t-y, 118)
        g[alternate(c, 'short')] = fit(p, 300+(x-300)*.84, 641, 300+(r-300)*.84, 641+height)
        p = g[capmark(c)]
        x, y, r, t = p.bounds
        y = max(y, 812)
        sx = min(.74, 236/(r-x))
        g[alternate(c, 'side')] = fit(p, 161+(x-300)*sx, y, 161+(r-300)*sx, min(t, 935))
        for tag, centre, limit in (('third', 110, 144), ('quarter', 81, 113)):
            width = min(limit, r-x)
            g[alternate(c, tag)] = fit(p, centre-width/2, y, centre+width/2, min(t, 935))
    for c in BELOW:
        p = g[c]
        x, y, r, t = p.bounds
        width = min(216, r-x)
        g[alternate(c, 'pair')] = fit(p, 166-width/2, y, 166+width/2, t)


def model(c):
    if c in ('dotlessj', 'i.dotbelow', 'i.ogonek'):
        return 'j' if c == 'dotlessj' else 'i'
    parts = normalize('NFD', c)
    if HORN in parts:
        return normalize('NFC', parts[0]+HORN)
    return parts[0]


def level(g, c):
    if c in DOTLESS.values():
        return g.x
    base = model(c)
    if base in 'ƠƯ':
        return 722
    if base in 'ơư':
        return g.x
    high = g[base if base in g.names else c].bounds[3]
    if high > 751:
        return 747
    if high > 600:
        return 722
    return g.x


def anchors(g, c):
    base = model(c)
    above = crown(g, base)
    below = foot(g, base)
    if base in 'γφψүұџЏф':
        below = 130
    elif base in 'ҚқҢңҲҳҶҷЦцЩщҖҗ':
        below = 262
    elif base == 'η':
        below = 232
    elif base in 'βμρрþ':
        below = 348
    elif base in 'ςζξ':
        below = 178
    if base in 'Ґґ':
        above = 184
    right = g[c].bounds[2]
    # Below dots on already accented letters stay clear of the first mark.
    if any(m in BELOW for m in normalize('NFD', c)):
        below = 127 if below >= 235 else 452
    height = level(g, c)
    ogonek = min(571, round(right))
    if base in 'oOeEGUuCQcsa':
        ogonek = min(ogonek, 446)
    return {
        'top': (above+3, height),
        'bottom': (below+3, 0),
        'hook': (ogonek+3, 0),
        'horn': (min(486, round(right)-56)+3, height),
    }


class Features:
    def __init__(self, g):
        self.g = g
        self.fea = []
        self.bases = [c for c in g.names if len(c) == 1 and category(c).startswith('L')]
        self.bases.extend(['dotlessj', 'i.dotbelow', 'i.ogonek'])

    def add(self, line):
        self.fea.append(line)

    def group(self, keys):
        return '[' + ' '.join(self.g.names[c] for c in keys) + ']'

    def classes(self):
        self.add('@Bases = ' + self.group(self.bases) + ';')
        self.add('@Tall = ' + self.group(c for c in self.bases if level(self.g, c) == 722) + ';')
        self.add('@High = ' + self.group(c for c in self.bases if level(self.g, c) > 722) + ';')
        self.add('@Upper = ' + self.group(ABOVE) + ';')
        self.add('@Lower = ' + self.group(BELOW) + ';')
        self.add('@Short = ' + self.group(alternate(c, 'short') for c in ABOVE) + ';')
        self.add('@Side = ' + self.group(alternate(c, 'side') for c in ABOVE) + ';')
        self.add('@Caps = ' + self.group(capmark(c) for c in ABOVE) + ';')
        self.add('@Paired = ' + self.group(alternate(c, 'pair') for c in BELOW) + ';')
        self.add('@Third = ' + self.group(alternate(c, 'third') for c in ABOVE) + ';')
        self.add('@Quarter = ' + self.group(alternate(c, 'quarter') for c in ABOVE) + ';')
        self.add('@AllTop = [@Upper @Short @Side @Third @Quarter @Caps];')
        self.add('@AllBottom = [@Lower @Paired smallDotBelow];')
        self.add('@LongTails = ' + self.group(c for c in self.bases
                                             if model(c) in 'gŊŋĳɣχjј') + ';')
        self.add('@Marks = [@AllTop @AllBottom ' + self.g.names[HORN] + '];')
        self.add('table GDEF { GlyphClassDef @Bases, , @Marks, ; } GDEF;')

    def decompose(self, name, marks):
        # Only expand an existing accent when a second mark needs space.
        # Ordinary NFC text keeps its original outlines and glyph count.
        self.add(f'lookup {name} {{')
        for c in self.bases:
            parts = normalize('NFD', c)
            accents = [m for m in parts[1:] if m in marks]
            body = normalize('NFC', ''.join(p for p in parts if p not in marks))
            if c == 'ģ':
                if marks == BELOW:
                    continue
                body, accents = 'g', ['\u0312']
            if not accents or body not in self.g.names:
                continue
            output = ' '.join(self.g.names[key] for key in [body, *accents])
            self.add(f'sub {self.g.names[c]} by {output};')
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
                    sub @Upper' lookup MakeThird @Upper' lookup MakeThird @Upper' lookup MakeThird;
                    sub [@Tall @High] @Upper' lookup MakeSide @Upper' lookup MakeSide;
                    sub @Upper' lookup MakeShort @Upper' lookup MakeShort;
                } StackAbove;
                lookup OneAbove {
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Tall @Upper' by @Caps;
                    sub @High @Upper' by @Short;
                } OneAbove;
                lookup TwoBelow {
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Lower' lookup MakePair @Lower' lookup MakePair;
                } TwoBelow;
                lookup TightTail {
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @LongTails uni0323' by smallDotBelow;
                } TightTail;
            } ccmp;""")

    def marks(self):
        x = self.g.x
        self.add(f'markClass [@Upper @Short] <anchor 303 {x}> @top;')
        self.add('markClass [@Caps @Side @Third @Quarter] <anchor 303 722> @top;')
        self.add('markClass ' + self.group(c for c in BELOW if c != OGONEK)
                 + ' <anchor 303 0> @bottom;')
        self.add('markClass [@Paired smallDotBelow] <anchor 303 0> @bottom;')
        self.add(f'markClass {self.g.names[OGONEK]} <anchor 303 0> @hook;')
        self.add(f'markClass {self.g.names[HORN]} <anchor 303 {x}> @horn;')
        self.add('feature mark {')
        for c in self.bases:
            items = anchors(self.g, c)
            pos = ' '.join(f'<anchor {a} {b}> mark @{group}' for group, (a, b) in items.items())
            self.add(f'pos base {self.g.names[c]} {pos};')
        self.add('} mark;')
        self.add(f"""
            feature mkmk {{
                lookup Above {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    pos mark @Short <anchor 303 {x+198}> mark @top;
                    pos mark @Side <anchor 581 722> mark @top;
                    pos mark @Third <anchor 493 722> mark @top;
                    pos mark @Quarter <anchor 449 722> mark @top;
                    pos mark @Upper <anchor 303 {x+237}> mark @top;
                    pos mark @Caps <anchor 303 913> mark @top;
                }} Above;
                lookup Below {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    pos mark @Paired <anchor 571 0> mark @bottom;
                    pos mark @Lower <anchor 303 -219> mark @bottom;
                }} Below;
            }} mkmk;""")

    def spacing(self):
        # Share the movement between the two cells without changing either
        # advance. Keep the two scripts' open sides together in each class.
        self.add('feature kern { lookupflag IgnoreMarks;')
        def accents(group):
            # Capitals with a tonos at their side already fill the cell.
            return self.group(c for c in self.bases
                              if model(c) in group and c not in 'ΆΈΉΊΌΎΏ')

        for left, right, amount in (
            ('ΓГЃҐҒ', 'αεοσςωаеоєсэюя', self.g.w(24, 20)),
            ('ΓГЃҐҒ', 'ΑΛАΔДЛдл', self.g.w(27, 22)),
            ('ΤΥТУҮ', 'αεοσςωаеоєсэя', self.g.w(17, 10)),
            ('ΤΥТУҮ', 'ΑΛАΔДЛдл', self.g.w(19, 10)),
            ('ΡР', 'ΑΛАΔДЛдл', self.g.w(24, 18)),
            ('ΑΛАΔ', 'ΤΥТУЧҮ', self.g.w(17, 9)),
            ('τγгуў', 'αεοσωаеосэя', self.g.w(14, 8)),
            ('αεοσωаеосэя', 'τγтуч', self.g.w(11, 7)),
        ):
            self.add(f'pos {accents(left)} <{amount} 0 0 0> '
                     f'{accents(right)} <{-amount} 0 0 0>;')
        self.add('} kern;')

    def install(self):
        for script in ('DFLT', 'latn', 'grek', 'cyrl'):
            self.add(f'languagesystem {script} dflt;')
        self.classes()
        self.substitutions()
        self.marks()
        self.spacing()
        addOpenTypeFeaturesFromString(self.g.font, '\n'.join(self.fea))


def install(g):
    Features(g).install()
