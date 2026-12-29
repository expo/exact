"""ccmp, mark, mkmk and kern: the rules of the upright, with the anchors slanted."""
from unicodedata import category, combining, normalize

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString

from draw import SLOPE
from marks import capital, crown, foot
from parts import bounds, fit, pick

MARKS = [chr(i) for i in range(0x300, 0x329)]
ABOVE = [c for c in MARKS if combining(c) >= 230]
BELOW = [c for c in MARKS if combining(c) in (202, 220)]
HORN = '\u031b'
OGONEK = '\u0328'
DOTLESS = {'i': 'ı', 'j': 'dotlessj', 'і': 'ı', 'ј': 'dotlessj',
           'ị': 'i.dotbelow', 'į': 'i.ogonek'}
XHEIGHT = (548, 552)


def alternate(c, tag):
    return f'mark{ord(c):04X}.{tag}'


def fitted(mark, box):
    """Fit a mark to box(x, y, X, Y), which gets its size in one weight."""
    return fit(mark, box(*bounds(mark, 0)), box(*bounds(mark, 1)))


def draw(g):
    """The smaller sizes of the marks, for letters which carry more than one."""
    for c in 'ịį':
        g[DOTLESS[c]] = pick(g[c], lambda x, y, r, t: t < 600)
    for c in ABOVE:
        if capital(c) not in g:
            g[capital(c)] = fitted(g[c], lambda x, y, r, t: (x, 789, r, min(959, 789 + t - y)))
        # Two marks fit vertically over x-height. On capitals give each its
        # own half of the available width, keeping the full rise.
        g[alternate(c, 'short')] = fitted(g[c], lambda x, y, r, t: (
            300 + (x - 300) * .84, 641, 300 + (r - 300) * .84, 641 + min(t - y, 118)))

        def side(x, y, r, t):
            sx = min(.74, 236 / (r - x))
            return 161 + (x - 300) * sx, max(y, 812), 161 + (r - 300) * sx, min(t, 935)
        g[alternate(c, 'side')] = fitted(g[capital(c)], side)
        for tag, centre, limit in (('third', 110, 144), ('quarter', 81, 113)):
            g[alternate(c, tag)] = fitted(g[capital(c)], lambda x, y, r, t: (
                centre - min(limit, r - x) / 2, max(y, 812), centre + min(limit, r - x) / 2, min(t, 935)))
    for c in BELOW:
        g[alternate(c, 'pair')] = fitted(g[c], lambda x, y, r, t: (
            166 - min(216, r - x) / 2, y, 166 + min(216, r - x) / 2, t))


def model(c):
    if c in ('dotlessj', 'i.dotbelow', 'i.ogonek'):
        return 'j' if c == 'dotlessj' else 'i'
    parts = normalize('NFD', c)
    if HORN in parts:
        return normalize('NFC', parts[0] + HORN)
    return parts[0]


class Features:
    def __init__(self, g, names, w):
        self.g, self.names, self.w = g, names, w
        self.fea = []
        self.bases = [c for c in names if len(c) == 1 and category(c).startswith('L')]
        self.bases.extend(['dotlessj', 'i.dotbelow', 'i.ogonek'])

    def add(self, line):
        self.fea.append(line)

    def group(self, keys):
        return '[' + ' '.join(self.names[c] for c in keys) + ']'

    def anchor(self, x, y):
        """An anchor drawn upright, where the slant takes it."""
        return f'<anchor {round(x + 3 + SLOPE * (y - 300))} {y}>'

    def level(self, c):
        base = model(c)
        if c in DOTLESS.values() or base in 'ơư':
            return XHEIGHT[self.w]
        if base in 'ƠƯ':
            return 722
        high = bounds(self.g[base if base in self.g else c], self.w)[3]
        return 747 if high > 751 else 722 if high > 600 else XHEIGHT[self.w]

    def anchors(self, c):
        base = model(c)
        above, below = crown(base)[self.w], foot(base)[self.w]
        if base in 'γφψүұЏф':
            below = 130
        elif base == 'џ':
            below = 112
        elif base in 'ҚқҢңҲҳҶҷЦцЩщҖҗ':
            below = 262
        elif base == 'η':
            below = 232
        elif base in 'βμρþ':
            below = 348
        elif base in 'ςζξ':
            below = 178
        if base in 'Ґґ':
            above = 184
        right = bounds(self.g[c], self.w)[2]
        # Below dots on already accented letters stay clear of the first mark.
        if any(m in BELOW for m in normalize('NFD', c)):
            below = 127 if below >= 235 else 452
        height = self.level(c)
        ogonek = min(571, round(right))
        if base in 'oOeEGUCQcs':
            ogonek = min(ogonek, 446)
        return {'top': (above, height), 'bottom': (below, 0), 'hook': (ogonek, 0),
                'horn': (min(486, round(right) - 56), height)}

    def classes(self):
        for name, keys in (
                ('Bases', self.bases),
                ('Tall', [c for c in self.bases if self.level(c) == 722]),
                ('High', [c for c in self.bases if self.level(c) > 722]),
                ('Upper', ABOVE), ('Lower', BELOW), ('Caps', [capital(c) for c in ABOVE]),
                ('Paired', [alternate(c, 'pair') for c in BELOW]),
                *((tag.title(), [alternate(c, tag) for c in ABOVE])
                  for tag in ('short', 'side', 'third', 'quarter')),
                ('LongTails', [c for c in self.bases if model(c) in 'fgyуŊŋĳɣχjјƒſ'])):
            self.add(f'@{name} = {self.group(keys)};')
        self.add('@AllTop = [@Upper @Short @Side @Third @Quarter @Caps];')
        self.add('@AllBottom = [@Lower @Paired smallDotBelow];')
        self.add(f'@Marks = [@AllTop @AllBottom {self.names[HORN]}];')
        self.add('table GDEF { GlyphClassDef @Bases, , @Marks, ; } GDEF;')

    def decompose(self, name, marks):
        """Take an accented letter apart only when a second mark needs the space."""
        self.add(f'lookup {name} {{')
        for c in self.bases:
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
        self.add(f"""
            lookup MakeSide {{ sub @Upper by @Side; }} MakeSide;
            lookup MakeShort {{ sub @Upper by @Short; }} MakeShort;
            lookup MakeQuarter {{ sub @Upper by @Quarter; }} MakeQuarter;
            lookup MakeThird {{ sub @Upper by @Third; }} MakeThird;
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
                    sub [@Tall @High] @Upper' lookup MakeSide @Upper' lookup MakeSide;
                    sub @Upper' lookup MakeShort @Upper' lookup MakeShort;
                }} StackAbove;
                lookup OneAbove {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    sub @Tall @Upper' by @Caps;
                    sub @High @Upper' by @Short;
                }} OneAbove;
                lookup TwoBelow {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @Lower' lookup MakePair @Lower' lookup MakePair;
                }} TwoBelow;
                lookup TightTail {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    sub @LongTails {self.names[chr(0x323)]}' by smallDotBelow;
                }} TightTail;
            }} ccmp;""")

    def marks(self):
        x, at = XHEIGHT[self.w], self.anchor
        self.add(f'markClass [@Upper @Short] {at(300, x)} @top;')
        self.add(f'markClass [@Caps @Side @Third @Quarter] {at(300, 722)} @top;')
        self.add(f'markClass {self.group(c for c in BELOW if c != OGONEK)} {at(300, 0)} @bottom;')
        self.add(f'markClass [@Paired smallDotBelow] {at(300, 0)} @bottom;')
        self.add(f'markClass {self.names[OGONEK]} {at(300, 0)} @hook;')
        self.add(f'markClass {self.names[HORN]} {at(300, x)} @horn;')
        self.add('feature mark {')
        for c in self.bases:
            spots = ' '.join(f'{at(*spot)} mark @{name}' for name, spot in self.anchors(c).items())
            self.add(f'pos base {self.names[c]} {spots};')
        self.add('} mark;')
        self.add(f"""
            feature mkmk {{
                lookup Above {{
                    lookupflag UseMarkFilteringSet @AllTop;
                    pos mark @Short {at(300, x + 198)} mark @top;
                    pos mark @Side {at(578, 722)} mark @top;
                    pos mark @Third {at(490, 722)} mark @top;
                    pos mark @Quarter {at(446, 722)} mark @top;
                    pos mark @Upper {at(300, x + 237)} mark @top;
                    pos mark @Caps {at(300, 913)} mark @top;
                }} Above;
                lookup Below {{
                    lookupflag UseMarkFilteringSet @AllBottom;
                    pos mark @Paired {at(568, 0)} mark @bottom;
                    pos mark @Lower {at(300, -219)} mark @bottom;
                }} Below;
            }} mkmk;""")

    def spacing(self):
        """Move open sides towards each other within their cells."""
        self.add('feature kern { lookupflag IgnoreMarks;')

        def accents(group):
            # Capitals with a tonos at their side already fill the cell.
            return self.group(c for c in self.bases if model(c) in group and c not in 'ΆΈΉΊΌΎΏ')

        for left, right, amounts in (
                ('ΓГЃҐҒ', 'αεοσςωаеоєсэюя', (24, 20)),
                ('ΓГЃҐҒ', 'ΑΛАΔДЛдл', (27, 22)),
                ('ΤΥТУҮ', 'αεοσςωаеоєсэя', (17, 10)),
                ('ΤΥТУҮ', 'ΑΛАΔДЛдл', (19, 10)),
                ('ΡР', 'ΑΛАΔДЛдл', (24, 18)),
                ('ΑΛАΔ', 'ΤΥТУЧҮ', (17, 9)),
                ('τγгуў', 'αεοσωаеосэя', (14, 8)),
                ('αεοσωаеосэя', 'τγтуч', (11, 7))):
            amount = amounts[self.w]
            self.add(f'pos {accents(left)} <{amount} 0 0 0> {accents(right)} <{-amount} 0 0 0>;')
        self.add('} kern;')

    def install(self, font):
        for script in ('DFLT', 'latn', 'grek', 'cyrl'):
            self.add(f'languagesystem {script} dflt;')
        self.classes()
        self.substitutions()
        self.marks()
        self.spacing()
        addOpenTypeFeaturesFromString(font, '\n'.join(self.fea))
