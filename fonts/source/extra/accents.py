"""Accents that Vietnamese, Pinyin and Yoruba need, and the letters that carry them.

Two accents on one letter share the room between the letter and the top of the line. Those that pair
are therefore flatter than those that stand alone, and an acute, grave or hook moves beside a circumflex."""
from unicodedata import normalize

from extra.european import called
from extra.outline import box, flip, turn
from extra.parts import S, X

LETTERS = ('ƠơƯưẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợ'
           'ỤụỦủỨứỪừỬửỮữỰựỴỵỶỷỸỹǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹḾḿṢṣ')
GRAVE, ACUTE, CIRCUMFLEX, TILDE, MACRON, BREVE, DIERESIS, HOOK, CARON, HORN, DOT = map(
    chr, (0x300, 0x301, 0x302, 0x303, 0x304, 0x306, 0x308, 0x309, 0x30C, 0x31B, 0x323))

# Each letter shows its neighbours the sides of its base, but the horn has a right side of its own.
LEFT_SIDE = {c: normalize('NFD', c)[0] for c in LETTERS}
RIGHT_SIDE = {c: ('Horn' if c.isupper() else 'horn') if HORN in normalize('NFD', c) else base for c, base in LEFT_SIDE.items()}

# How far accents stand from the middle of a letter, and how far they rise for a capital.
ASIDE = dict(E=8)
LEAN = {ACUTE: 22, GRAVE: -22}
RISE = 162
# Offsets from the base for marks that share space with a tail or horn.
UNDER_TAIL = {'g': (-172, 0), 'y': (-148, -24)}
ON_HORN = {GRAVE: (2, 0), TILDE: (-36, 18), ACUTE: (-14, 0), HOOK: (-14, 0)}

SINGLE = {GRAVE: 'grave', ACUTE: 'acute', TILDE: 'tilde', CIRCUMFLEX: 'circumflex', BREVE: 'breve.mark', HOOK: 'hook.mark', CARON: 'caron.mark'}
# (first, second) accent: where each one stands beside the middle, and how far it rises.
# Keep full diagonals beside the peak. Over the cup, centre the *foot*
# of a diagonal. The two enclosed rows (tilde and dots) need flatter cuts.
SMALL_PAIRS = {
    CIRCUMFLEX + ACUTE: (('circumflex.tall', -56, 8), ('acute.tall', 156, 182)),
    CIRCUMFLEX + GRAVE: (('circumflex.tall', 56, 8), ('grave.tall', -156, 182)),
    CIRCUMFLEX + HOOK: (('circumflex.tall', -52, 8), ('hook.tall', 138, 172)),
    CIRCUMFLEX + TILDE: (('circumflex.tall', 0, 8), ('tilde.low', 8, 228)),
    BREVE + ACUTE: (('breve.tall', 0, 8), ('acute.tall', 42, 190)),
    BREVE + GRAVE: (('breve.tall', 0, 8), ('grave.tall', -42, 190)),
    BREVE + HOOK: (('breve.tall', 0, 8), ('hook.tall', 8, 182)),
    BREVE + TILDE: (('breve.tall', 0, 8), ('tilde.low', 0, 202)),
    DIERESIS + MACRON: (('dieresis', 0, 0), ('macron.mark', 0, 188)),
    DIERESIS + ACUTE: (('dieresis', 0, 0), ('acute.tall', 34, 220)),
    DIERESIS + CARON: (('dieresis', 0, 0), ('caron.tall', 0, 220)),
    DIERESIS + GRAVE: (('dieresis', 0, 0), ('grave.tall', -34, 220)),
}
CAPITAL_PAIRS = {
    CIRCUMFLEX + ACUTE: (('circumflex.tall', -74, 186), ('acute.tall', 214, 250)),
    CIRCUMFLEX + GRAVE: (('circumflex.tall', 74, 186), ('grave.tall', -214, 250)),
    CIRCUMFLEX + HOOK: (('circumflex.tall', -72, 186), ('hook.tall', 186, 234)),
    CIRCUMFLEX + TILDE: (('circumflex.low', 0, 176), ('tilde.cap', 24, 306)),
    BREVE + ACUTE: (('breve.low', 0, 170), ('acute.low', 58, 300)),
    BREVE + GRAVE: (('breve.low', 0, 170), ('grave.low', -58, 300)),
    BREVE + HOOK: (('breve.low', 0, 170), ('hook.low', 16, 284)),
    BREVE + TILDE: (('breve.low', 0, 170), ('tilde.cap', 0, 306)),
    DIERESIS + MACRON: (('dieresis.low', 0, 156), ('macron.low', 0, 300)),
    DIERESIS + ACUTE: (('dieresis.low', 0, 156), ('acute.low', 40, 300)),
    DIERESIS + CARON: (('dieresis.low', 0, 156), ('caron.low', 0, 294)),
    DIERESIS + GRAVE: (('dieresis.low', 0, 156), ('grave.low', -40, 300)),
}


def accents(sheet):
    glyph, drawn = sheet.glyph, sheet.glyphs

    def disc(cx, cy, d):
        r = d / 2
        return [(cx - r, cy, 90), .5523, (cx, cy + r, 0), .5523, (cx + r, cy, -90), .5523, (cx, cy - r, 180), .5523]

    # --------------------------------------------------------------- marks
    glyph('hook.mark', [[(0, 782, None, 14), (.5, .5), (90, 800, 0), (.62, .6), (198, 726, -90), (.62, .5), (118, 640, 236, None), (118, 602), (36, 602),
                         (36, 664, None, 78), (.5, .62), (108, 718, 90), (.6, .6), (72, 740, 180), (.5, .5), (0, 722, 197, None)]], 40, 40)
    glyph('hook.tall', [[(0, 740, None, 14), (.5, .5), (84, 756, 0), (.62, .6), (184, 694, -90), (.62, .5), (114, 632, 236, None), (114, 602), (36, 602),
                         (36, 650, None, 78), (.5, .62), (98, 688, 90), (.6, .6), (66, 704, 180), (.5, .5), (0, 688, 197, None)]], 40, 40)
    glyph('grave.tall', [flip(drawn['acute.tall'][0][0], 111)], 40, 40)
    glyph('caron.tall', [turn(drawn['circumflex.tall'][0][0], 144, 671)], 40, 40)
    low = [(0, 602), (120, 688), (212, 688), (332, 602), (230, 602), (166, 648), (102, 602)]
    glyph('circumflex.low', [low], 40, 40)
    glyph('caron.low', [turn([(0, 602), (102, 696), (198, 696), (300, 602), (208, 602),
                              (150, 654), (92, 602)], 150, 649)], 40, 40)
    low = [(0, 602), (88, 602), (202, 690), (88, 690)]
    glyph('acute.low', [low], 40, 40)
    glyph('grave.low', [flip(low, 101)], 40, 40)
    glyph('hook.low', [[(0, 694, None, 15), (.5, .5), (80, 706, 0), (.62, .6), (174, 661, -90), (.6, .5),
                        (106, 620, 232, None), (106, 602), (32, 602), (32, 636, None, 70), (.5, .62),
                        (90, 657, 90), (.6, .6), (60, 668, 180), (.5, .5), (0, 654, 195, None)]], 40, 40)
    glyph('tilde.cap', [[(0, 608), (0, 616, 90), (.6, .6), (98, 684, 0), (.5, .5), (182, 664, -17), (.5, .5),
                         (240, 650, 0), (.6, .6), (276, 678, 90, None), (348, 678), (348, 670, -90), (.6, .6),
                         (250, 602, 180), (.5, .5), (166, 622, 163), (.5, .5), (108, 636, 180), (.6, .6),
                         (72, 608, 270, None)]], 40, 40)
    glyph('tilde.low', [[(0, 612), (0, 624, 90), (.6, .6), (98, 706, 0), (.5, .5), (184, 680, -20), (.5, .5), (238, 666, 0), (.6, .6),
                         (268, 700, 90, None), (344, 700), (344, 688, -90), (.6, .6),
                         (246, 602, 180), (.5, .5), (160, 628, 160), (.5, .5), (106, 642, 180), (.6, .6), (76, 612, 270, None)]], 40, 40)
    glyph('breve.tall', [[(0, 712), (104, 712, None, -82), (.55, .55), (165, 666, 0), (.55, .55), (226, 712, 82, None),
                          (330, 712, None, -92), (.58, .58), (165, 602, 180), (.58, .58), (0, 712, 92, None)]], 40, 40)
    glyph('breve.low', [[(0, 690), (84, 690, None, -80), (.55, .55), (178, 650, 0), (.55, .55), (272, 690, 80, None),
                         (356, 690, None, -92), (.58, .58), (178, 602, 180), (.58, .58), (0, 690, 92, None)]], 40, 40)
    glyph('macron.low', [box(0, 610, 324, 690)], 40, 40)
    glyph('dieresis.low', [disc(48, 650, 96), disc(230, 650, 96)], 40, 40)
    # Close to the measure of i, with a little more air inside the V.
    glyph('caron.pinyin', [[(0, 762), (96, 762), (156, 678), (216, 762), (312, 762), (208, 602), (104, 602)]], 40, 40)
    glyph('dotbelow.mark', [disc(70, -126, 140)], 40, 40)

    # --------------------------------------------------------------- the horn grows out of the last stroke
    o, left, right = drawn['o']
    tip = [(500, 660), (592, 660), (592, 624, -90), (.62, .5), (452, 446, 200, None), (416, 476), (.4, .6), (500, 612, 90)]
    glyph(called('ơ'), o + [tip], left, right - 24, 'solids')
    o, left, right = drawn['O']
    tip = [(668, 816), (768, 816), (768, 776, -90), (.62, .5), (604, 582, 200, None), (566, 614), (.4, .6), (668, 764, 90)]
    glyph(called('Ơ'), o + [tip], left, right - 30, 'solids')
    u, left, right = drawn['u']
    tip = [(486, 672), (578, 672), (578, 636, -90), (.6, .5), (480, 470, 214, None), (430, 530), (.4, .6), (486, 626, 90)]
    glyph(called('ư'), u + [tip], left, right - 38, True)
    u, left, right = drawn['U']
    tip = [(596, 850), (694, 850), (694, 808, -90), (.6, .5), (564, 622, 214, None), (520, 700), (.4, .6), (596, 800, 90)]
    glyph(called('Ư'), u + [tip], left, right - 46, True)

    # A dot below stands where the tail of y and g would run, so there the tail is short, like that of j.
    short = [(348, -36, None, 270), (.6, .6), (286, -142, 180), (.5, .5), (244, -134, 167, None), (244, -222, None, -9), (.5, .5), (306, -230, 0), (.62, .62)]
    for c in 'yg':
        (body, *white), left, right = drawn[c]
        stem = body.index((496 - S, X - 390, 62, None))
        glyph(c + '.short', [[(496, -32, 90, None), *body[1:stem + 1], *short], *white], left, right)

    # --------------------------------------------------------------- letters
    for c in LETTERS:
        base, *found = normalize('NFD', c)
        horned = HORN in found
        if horned:
            found.remove(HORN)
            if not found:
                continue
            letter = called(normalize('NFC', base + HORN))
        else:
            letter = 'dotlessi.wide' if base == 'i' and DOT not in found else base

        capital = base.isupper()
        parts = []
        if DOT in found:
            found.remove(DOT)
            if base == 'y':
                letter = 'y.short'
            parts.append(('dotbelow.mark', *UNDER_TAIL.get(base, (0, 0))))

        if len(found) == 1:
            mark = found[0]
            name = 'caron.pinyin' if base in 'iI' and mark == CARON else SINGLE[mark]
            dx, dy = ON_HORN[mark] if horned else (ASIDE.get(base, 0), 0)
            parts.append((name, dx + LEAN.get(mark, 0), dy + RISE * capital))
        elif found:
            pair = (CAPITAL_PAIRS if capital else SMALL_PAIRS)[''.join(found)]
            parts.extend((mark, dx + ASIDE.get(base, 0), dy) for mark, dx, dy in pair)

        # Keep the accents over the original bowl of o or u, ignoring
        # the horn. Above i, use the actual position of the dotless stem.
        centre = letter if base == 'i' else base
        sheet.composed[called(c)] = letter, centre, parts
