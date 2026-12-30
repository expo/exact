"""Vietnamese, Pinyin and Yoruba: their marks, the horn, and the letters that carry them.

Two marks on one letter share the room between the letter and the top of the line. They are flatter than
those that stand alone, and an acute, a grave or a hook moves beside the circumflex, as in the wide Extra."""
from unicodedata import normalize

import pathops
from pen import A, C, H, V, draw, mirror, turn
from glyphs import S, X
from latin import MID, UP
from shared import disc, put, raw, shift

LETTERS = ("ƠơƯưẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợ"
           "ỤụỦủỨứỪừỬửỮữỰựỴỵỶỷỸỹǍǎǏǐǑǒǓǔǕǖǗǘǙǚǛǜǸǹḾḿṢṣ")
GRAVE, ACUTE, CIRCUMFLEX, TILDE, MACRON, BREVE, DIERESIS, HOOK, CARON, HORN, DOT = map(
    chr, (0x300, 0x301, 0x302, 0x303, 0x304, 0x306, 0x308, 0x309, 0x30C, 0x31B, 0x323))

OVER = MID | dict(m=351, M=333.5)                    # where a mark stands over each letter
# Offsets from the base for marks that share space with a tail or horn.
UNDER_TAIL = {"g": (-117, 0), "y": (-98, -20)}
ON_HORN = {GRAVE: (12, 0), TILDE: (-32, 18), ACUTE: (-12, 0), HOOK: (-12, 0)}
SINGLE = {GRAVE: "grave", ACUTE: "acute", TILDE: "tilde", CIRCUMFLEX: "circumflex", BREVE: "breve", HOOK: "hook",
          CARON: "caron", MACRON: "macron"}

# first and second mark: which form, how far beside the middle, how far up
# Beside a peak, keep a full diagonal. Above a cup its foot goes
# over the hollow. Reserve the flattest shapes for the stacked marks.
SMALL_PAIRS = {
    CIRCUMFLEX + ACUTE: (("circumflex.tall", -46, 8), ("acute.tall", 104, 182)),
    CIRCUMFLEX + GRAVE: (("circumflex.tall", 46, 8), ("grave.tall", -104, 182)),
    CIRCUMFLEX + HOOK: (("circumflex.tall", -46, 8), ("hook.tall", 114, 178)),
    CIRCUMFLEX + TILDE: (("circumflex.tall", 0, 8), ("tilde.low", 8, 226)),
    BREVE + ACUTE: (("breve.tall", 0, 8), ("acute.tall", 12, 188)),
    BREVE + GRAVE: (("breve.tall", 0, 8), ("grave.tall", -12, 188)),
    BREVE + HOOK: (("breve.tall", 0, 8), ("hook.tall", 12, 184)),
    BREVE + TILDE: (("breve.tall", 0, 8), ("tilde.low", 0, 202)),
    DIERESIS + MACRON: (("dieresis", 0, 0), ("macron", 0, 170)),
    DIERESIS + ACUTE: (("dieresis", 0, 0), ("acute.tall", 10, 206)),
    DIERESIS + CARON: (("dieresis", 0, 0), ("caron.tall", 0, 206)),
    DIERESIS + GRAVE: (("dieresis", 0, 0), ("grave.tall", -10, 206)),
}
CAPITAL_PAIRS = {
    CIRCUMFLEX + ACUTE: (("circumflex.tall", -64, 184), ("acute.tall", 154, 252)),
    CIRCUMFLEX + GRAVE: (("circumflex.tall", 64, 184), ("grave.tall", -154, 252)),
    CIRCUMFLEX + HOOK: (("circumflex.tall", -64, 184), ("hook.tall", 162, 234)),
    CIRCUMFLEX + TILDE: (("circumflex.low", 0, 176), ("tilde.cap", 18, 306)),
    BREVE + ACUTE: (("breve.low", 0, 170), ("acute.low", 24, 300)),
    BREVE + GRAVE: (("breve.low", 0, 170), ("grave.low", -24, 300)),
    BREVE + HOOK: (("breve.low", 0, 170), ("hook.low", 16, 284)),
    BREVE + TILDE: (("breve.low", 0, 170), ("tilde.cap", 0, 306)),
    DIERESIS + MACRON: (("dieresis.low", 0, 160), ("macron", 0, 268)),
    DIERESIS + ACUTE: (("dieresis.low", 0, 160), ("acute.low", 16, 300)),
    DIERESIS + CARON: (("dieresis.low", 0, 160), ("caron.low", 0, 294)),
    DIERESIS + GRAVE: (("dieresis.low", 0, 160), ("grave.low", -16, 300)),
}


def bounds(contours):
    """The ink box of a drawing: left, bottom, right, top."""
    path = pathops.Path()
    for c in contours:
        draw(path.getPen(), c)
    return path.bounds


def middle(contours):
    x0, _, x1, _ = bounds(contours)
    return (x0 + x1) / 2


def marks(M):
    """Over x = 0, on the x-height, beside those in latin.marks()."""
    # the hook: a question mark without its dot, whose bowl swings back into a short stem
    M["hook"] = [[(-80, 782), A(-8, 800, None, 0, .5, .5), H(82, 730, .62, .60), C(82, 690, 40, 672, 20, 641), (20, 604), (-52, 604),
                  (-52, 660), C(-52, 692, 6, 678, 6, 716), V(-24, 742, .60, .60), A(-80, 727, 180, None, .5, .5)]]
    M["hook.tall"] = [[(-75, 742), A(-8, 756, None, 0, .5, .5), H(76, 696, .62, .60), C(76, 662, 36, 657, 18, 631), (18, 604), (-51, 604),
                       (-51, 643), C(-51, 669, 2, 657, 2, 686), V(-24, 707, .60, .60), A(-75, 693, 180, None, .5, .5)]]
    M["hook.low"] = [[(-72, 694), A(-8, 706, None, 0, .5, .5), H(72, 663, .62, .60), C(72, 635, 30, 633, 16, 619),
                      (16, 602), (-48, 602), (-48, 633), C(-48, 652, 2, 642, 2, 658), V(-22, 670, .6, .6),
                      A(-72, 656, 180, None, .5, .5)]]
    M["grave.tall"] = [mirror(M["acute.tall"][0], 0)]
    M["caron.tall"] = [turn(M["circumflex.tall"][0], 0, 671)]
    M["circumflex.low"] = [[(-133, 602), (-38, 688), (38, 688), (133, 602), (52, 602), (0, 648), (-52, 602)]]
    M["caron.low"] = [[(-122, 696), (-48, 696), (0, 644), (48, 696), (122, 696), (38, 602), (-38, 602)]]
    M["acute.low"] = [[(-60, 602), (10, 690), (94, 690), (12, 602)]]
    M["grave.low"] = [mirror(M["acute.low"][0], 0)]
    M["tilde.cap"] = [[(-138, 608), (-138, 616), V(-68, 684, .58, .58), C(-24, 684, 20, 650, 50, 650),
                       H(78, 678, .6, .6), (138, 678), (138, 670), V(68, 602, .58, .58), C(24, 602, -20, 636, -50, 636),
                       H(-78, 608, .6, .6)]]
    M["tilde.low"] = [[(-134, 612), (-134, 626), V(-66, 706, .56, .56), C(-22, 706, 24, 668, 52, 668), H(72, 700, .56, .56), (134, 700),
                       (134, 686), V(66, 602, .56, .56), C(22, 602, -24, 640, -52, 640), H(-72, 612, .56, .56)]]
    M["breve.tall"] = [[(-127, 712), (-46, 712), A(0, 664, 278, 0, .55, .55), A(46, 712, 0, 82, .55, .55), (127, 712),
                        A(0, 604, 268, 180, .58, .58), A(-127, 712, 180, 92, .58, .58)]]
    M["breve.low"] = [[(-146, 690), (-77, 690), A(0, 650, 280, 0, .55, .55), A(77, 690, 0, 80, .55, .55),
                       (146, 690), A(0, 602, 268, 180, .58, .58), A(-146, 690, 180, 92, .58, .58)]]
    M["dieresis.low"] = [disc(-74, 646, 44), disc(74, 646, 44)]
    M["caron.pinyin"] = [[(-122, 762), (-46, 762), (0, 678), (46, 762), (122, 762), (40, 604), (-40, 604)]]
    M["dotbelow"] = [disc(0, -124, 59)]


def horns(G):
    """The horn grows out of the last stroke. On o it leaves the shoulder, on u the head of the stem."""
    def horned(c, w, tip):
        _, cs = raw(G, normalize("NFD", c)[0])
        put(G, c, w, cs + [tip])

    horned("ơ", 480, [(396, 660), (472, 660), (472, 626), A(352, 446, 270, 200, .62, .5), (326, 484), A(396, 616, 42, 90, .5, .62)])
    horned("Ơ", 631, [(540, 816), (622, 816), (622, 778), A(490, 580, 270, 202, .62, .5), (460, 620), A(540, 768, 42, 90, .5, .62)])
    horned("ư", 488, [(403, 672), (479, 672), (479, 638), A(398, 468, 270, 218, .60, .5), (376, 530), A(403, 628, 36, 90, .55, .62)])
    horned("Ư", 584, [(494, 850), (574, 850), (574, 810), A(472, 620, 270, 216, .60, .5), (446, 704), A(494, 804, 36, 90, .55, .62)])


def short_tails(G):
    """Where a dot stands below y and g their tail is short, like that of j."""
    for c in "yg":
        w, (body, *white) = raw(G, c)
        r = body[0][0]
        if c == "y":
            # End the return early to centre the dot beneath the left half of y.
            tail = [(r, X), (r, -42), V(r - 132, -230, .56, .56), A(r - 160, -226, 180, None, .5, .5),
                    (r - 160, -142), A(r - 150, -143, None, 0, .5, .5), H(r - S, -34, .60, .56)]
        else:
            tail = [(r, X), (r, -36), V(r - 142, -230, .56, .56), A(r - 212, -219, 180, None, .5, .5),
                    (r - 212, -134), A(r - 158, -145, None, 0, .5, .5), H(r - S, -33, .60, .56)]
        put(G, c + ".short", w, [tail + body[7:], *white])


def add(G, M):
    marks(M)
    horns(G)
    short_tails(G)
    for c in LETTERS:
        b, *found = normalize("NFD", c)
        capital = b.isupper()
        x = OVER[b]
        w, cs = raw(G, b)
        under = middle(cs)
        parts = []
        horned = HORN in found
        if horned:
            found.remove(HORN)
            if not found:
                continue
            w, cs = raw(G, normalize("NFC", b + HORN))

        if DOT in found:
            found.remove(DOT)
            if b == "y":
                w, cs = raw(G, "y.short")
            dx, dy = UNDER_TAIL.get(b, (0, 0))
            parts.append(("dotbelow", under + dx, dy))
        elif b == "i":
            w, cs = raw(G, "ı")

        if len(found) == 1:
            mark = found[0]
            m = SINGLE[mark]
            if b in "iI" and mark == CARON:
                m = "caron.pinyin"
                if b == "i":                         # room for the mark, as on î
                    cs = [shift(k, 113 - x) for k in cs]
                    w, x = 226, 113
            dx, dy = ON_HORN[mark] if horned else (0, 0)
            parts.append((m, x + dx, UP * capital + dy))
        elif found:
            parts += [(m, x + dx, dy) for m, dx, dy in (CAPITAL_PAIRS if capital else SMALL_PAIRS)["".join(found)]]
        put(G, c, w, cs + [shift(k, dx, dy) for m, dx, dy in parts for k in M[m]])
