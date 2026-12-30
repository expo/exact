"""Cyrillic for the Slavic languages. The pen is the same: uprights are heavy, and what joins them is light."""
from extra.european import called
from extra.outline import box, flip, Hole, shift
from extra.parts import CAP, cut, DESC, H, HC, O, S, SC, X

# Letters with the shape of one that is already drawn.
SAME = {ord(c): called(d) for c, d in zip('АВЕЅІЈКМНОРСТХЁЀЇаеоросхуѕіјёѐїћ', 'ABESIJKMHOPCTXËÈÏaeopocxysijëèïħ')}

LETTERS = 'ЂЃЄЉЊЋЌЍЎЏБГДЖЗИЙЛПУФЦЧШЩЪЫЬЭЮЯбвгджзийклмнптфцчшщъыьэюяђѓєљњќѝўџҐґ№₴₽'


def shown(groups):
    """{'n': 'вг'} gives в and г the side of n."""
    return {c: like for like, letters in groups.items() for c in letters}


# The Latin letter whose left side, or right side, each one shows to its neighbours.
LEFT_SIDE = shown(dict(n='вгґѓийѝкќмнњпцшщыьюџ', u='чў', o='бєф', s='зэ', a='я', x='жлљ', z='тъд', T='ЪЂЋ', O='ЄФ', S='ЗЭ', X='Ж', V='УЎ', J='ЛЉД'))
RIGHT_SIDE = shown(dict(h='ийѝлмнпчшыяџ', g='ђў', o='бюьъљњфэ', s='вз', c='є', r='гѓт', k='жкќ', K='ЖЌ', B='З', O='ЭЮФ', C='Є', V='УЎ', gamma='ГЃ', soft='БЬЪЉЊ'))


def arms(x, k, top, high, low):
    """The arm and leg of k, beside a stem that ends at x, k times as wide. high and low are where they leave the stem."""
    return [(x, high), *[(x + a * k, y) for a, y in top], (x, low)]


def cyrillic(sheet):
    drawn = sheet.glyphs

    def glyph(c, contours, left, right, union=False):
        sheet.glyph(called(c), contours, left, right, union)

    def land(x, s=SC):
        return cut(x, s, CAP + 2)

    # --------------------------------------------------------------- small letters built on stems
    w = 492
    glyph('н', [[(0, 0), (0, X), (S, X), (S, 312), (w - S, 312), (w - S, X), (w, X), (w, 0), (w - S, 0), (w - S, 230), (S, 230), (S, 0)]], 52, 52)
    glyph('п', [[(0, 0), (0, X), (w, X), (w, 0), (w - S, 0), (w - S, X - H), (S, X - H), (S, 0)]], 52, 52)
    glyph('и', [[(0, 0), (0, X), (S, X), (S, 178), (w + 14 - S, X), (w + 14, X), (w + 14, 0), (w + 14 - S, 0), (w + 14 - S, 352), (S, 0)]], 52, 52)
    glyph('г', [[(0, 0), (0, X), (366, X), (366, X - H), (S, X - H), (S, 0)]], 52, 10)
    glyph('ґ', [[(0, 0), (0, X), (276, X), (276, X + 112), (366, X + 112), (366, X - H), (S, X - H), (S, 0)]], 52, 10)
    glyph('т', [[(0, X), (434, X), (434, X - H), (217 + S / 2, X - H), (217 + S / 2, 0), (217 - S / 2, 0), (217 - S / 2, X - H), (0, X - H)]], 14, 14)
    glyph('м', [[(0, 0), (0, X), (172, X), (326, 192), (476, X), (648, X), (648, 0), (648 - S, 0), (648 - S, 352), (362, 0), (284, 0), (108, 350), (108, 0)]], 52, 52)

    def tail(x, wide=100, bar=H, deep=-136):     # the foot of ц щ д: it hangs from the bar
        return [(x, bar), (x, deep), (x - wide, deep), (x - wide, 0)]

    pitch = 322
    glyph('ц', [[(0, 0), (0, X), (S, X), (S, H), (w - S, H), (w - S, X), (w, X), (w, H), *tail(w + 72)]], 52, 18)
    glyph('ш', [[(0, 0), (0, X), (S, X), (S, H), (pitch, H), (pitch, X), (pitch + S, X), (pitch + S, H), (2 * pitch, H), (2 * pitch, X), (2 * pitch + S, X), (2 * pitch + S, 0)]], 52, 52)
    glyph('щ', [[(0, 0), (0, X), (S, X), (S, H), (pitch, H), (pitch, X), (pitch + S, X), (pitch + S, H), (2 * pitch, H), (2 * pitch, X), (2 * pitch + S, X), (2 * pitch + S, H), *tail(2 * pitch + S + 72)]], 52, 18)
    m = w / 2
    glyph('џ', [[(0, 0), (0, X), (S, X), (S, H), (w - S, H), (w - S, X), (w, X), (w, 0), (m + 52, 0), (m + 52, -136), (m - 52, -136), (m - 52, 0)]], 52, 52)
    v = 480
    glyph('ч', [[(0, X), (S, X), (S, 356, -90), (.62, .6), (246, 262, 0), (.5, .5), (v - S, 286, 20, None), (v - S, X), (v, X), (v, 0), (v - S, 0), (v - S, 198, None, 199), (.5, .5),
                 (206, 170, 180), (.62, .62), (0, 346, 90)]], 47, 52)

    # the left leg of л and д is an upstroke, so it is light
    def leg(x, r, top=X, bar=H, s=S, t=98):
        return [(0, -6), (0, bar + 6, None, 8), (.6, .5), (x, top - 130, 88, None), (x, top), (r, top), (r, 0), (r - s, 0), (r - s, top - bar), (x + t, top - bar),
                (x + t, top - 190, None, -91), (.62, .62), (30, -10, 180, None)]
    glyph('л', [leg(116, 500)], 10, 52)
    glyph('д', [[(0, -136), (0, H), (52, H), (.4, .5), (132, X), (476, X), (476, H), (546, H), (546, -136), (446, -136), (446, 0), (100, 0), (100, -136)],
                Hole([(158, H), (226, X - H), (476 - S, X - H), (476 - S, H)])], 12, 14)

    # --------------------------------------------------------------- arms
    kay = [(198, X), (314, X), (160, 342), (362, 0), (202, 0), (74, 239)]
    glyph('к', [[(0, 0), (0, X), (S, X), *arms(S, 1, kay, 280, 150), (S, 0)]], 52, 7)
    a, s = .92, 136
    right = arms(s / 2, a, kay, 272, 158)
    glyph('ж', [[(-s / 2, 0), *[(-x, y) for x, y in reversed(right)], (-s / 2, X), (s / 2, X), *right, (s / 2, 0)]], 7, 7)

    # --------------------------------------------------------------- bowls
    def soft(x, r):      # the bowl of ь, on a stem whose left side is x
        return ([(x + S, 330), (x + 232, 330, 0), (.61, .61), (x + r, 166, -90), (.61, .61), (x + 228, 0, 180)],
                Hole([(x + S, 76), (x + S, 254), (x + 222, 254, 0), (.6, .6), (x + r - 150, 166, -90), (.6, .6), (x + 218, 76, 180)]))

    body, white = soft(0, 456)
    glyph('ь', [[(0, 0), (0, X), (S, X), *body], white], 52, 32)
    body, white = soft(112, 456)
    glyph('ъ', [[(0, X), (112 + S, X), *body, (112, 0), (112, X - H), (0, X - H)], white], 14, 32)
    body, white = soft(0, 430)
    glyph('ы', [[(0, 0), (0, X), (S, X), *body], white, box(496, 0, 496 + S, X)], 52, 52)
    body, white = soft(w - S, 440)
    glyph('њ', [[(0, 0), (0, X), (S, X), (S, 330), (w - S, 330), (w - S, X), (w, X), *body, (w - S, 0), (w - S, 248), (S, 248), (S, 0)], white], 52, 32)
    lj = leg(110, 470)
    body, white = soft(470 - S, 440)
    i = lj.index((470, X))
    glyph('љ', [lj[:i + 1] + body + lj[i + 2:], white], 10, 32)
    glyph('в', [[(0, 0), (0, X), (246, X, 0), (.6, .6), (446, 396, -90), (.62, .58), (360, 284, 206, -20), (.58, .62), (478, 150, -90), (.6, .6), (250, 0, 180)],
                Hole([(S, 308, None, 2), (.64, .64), (298, 382, 90), (.6, .6), (232, X - 74, 180), (S, X - 74)]),
                Hole([(S, 72), (S, 240), (242, 240, 0), (.6, .6), (326, 156, -90), (.6, .6), (240, 72, 180)])], 52, 28)
    glyph('з', [[(14, 504, None, 16), (.5, .5), (210, X + O, 0), (.6, .6), (420, 398, -90), (.6, .5), (336, 284, 208, -20), (.5, .6), (448, 148, -90), (.6, .6),
                 (200, -O, 180), (.5, .5), (0, 24, 164, None), (0, 116, None, -20), (.5, .5), (172, 66, 0), (.6, .6), (298, 154, 90), (.6, .6), (188, 236, 180), (104, 236), (104, 308),
                 (180, 308, 0), (.6, .6), (272, 388, 90), (.6, .6), (184, 464, 180), (.5, .5), (14, 412, 201, None)]], 24, 32)
    glyph('я', [[(470, 0), (470, X), (224, X, 180), (.61, .61), (12, 356, 270), (.6, .6), (142, 204, -24, None), (0, 0), (168, 0), (292, 184), (470 - S, 184), (470 - S, 0)],
                Hole([(470 - S, 258), (246, 258, 180), (.61, .61), (160, 358, 90), (.61, .61), (250, X - 76, 0), (470 - S, X - 76)])], 10, 52)

    # --------------------------------------------------------------- round
    c = drawn['c'][0][0]
    glyph('є', [c, box(100, 228, 348, 304)], 36, 22, True)
    glyph('э', [flip(c, 219), box(438 - 348, 228, 338, 304)], 22, 36, True)

    def ring(x, r, top, low, s, t):    # o, r wide
        q = top / 2
        return ([(x, q - 4, 90), (.61, .61), (x + r / 2 + 4, top + O, 0), (.61, .61), (x + r, q + 4, -90), (.61, .61), (x + r / 2 - 4, -O, 180), (.61, .61)],
                Hole([(x + s, q - 4, 270), (.63, .61), (x + r / 2 - 4, t, 0), (.61, .63), (x + r - s, q + 4, 90), (.63, .61), (x + r / 2 + 4, top - t, 180), (.61, .63)]))

    o, white = ring(222, 482, X, 0, S, 68)
    glyph('ю', [box(0, 0, S, X), box(S - 10, 228, 222 + 40, 310), o, white], 52, 36, 'solids')
    glyph('б', [[(0, 296, 90), (.62, .62), (262, 676, 8), (.5, .5), (454, 768, 58, None), (454, 654, None, 236), (.5, .5), (286, 580, 187), (.6, .5), (146, 452, 250, None),
                 (.5, .5), (290, 506, 0), (.61, .61), (512, 254, -90), (.61, .61), (258, -O, 180), (.61, .61)],
                Hole([(S + 4, 236, 270), (.62, .61), (258, 68, 0), (.61, .62), (512 - S - 4, 248, 90), (.62, .61), (264, 424, 180), (.61, .62)])], 36, 34)
    # one stem, and half a round on either side of it
    glyph('ф', [[(0, 262, 90), (.61, .61), (276, X, 0), (308, X), *cut(308, 136), (444, X), (476, X, 0), (.61, .61), (752, 268, -90), (.61, .61), (476, 0, 180), (444, 0), (444, DESC), (308, DESC), (308, 0), (276, 0, 180), (.61, .61)],
                Hole([(S, 262, 270), (.61, .61), (270, 76, 0), (308, 76), (308, X - 76), (270, X - 76, 180), (.61, .61)]),
                Hole([(752 - S, 268, 90), (.61, .61), (482, X - 76, 180), (444, X - 76), (444, 76), (482, 76, 0), (.61, .61)])], 36, 36)

    # --------------------------------------------------------------- capitals built on stems
    W = 566
    glyph('П', [[(0, 0), (0, CAP), (W, CAP), (W, 0), (W - SC, 0), (W - SC, CAP - HC), (SC, CAP - HC), (SC, 0)]], 60, 60)
    glyph('И', [[(0, 0), (0, CAP), (SC, CAP), (SC, 222), (594 - SC, CAP), (594, CAP), (594, 0), (594 - SC, 0), (594 - SC, 494), (SC, 0)]], 60, 60)
    glyph('Г', [[(0, 0), (0, CAP), (430, CAP), (430, CAP - HC), (SC, CAP - HC), (SC, 0)]], 60, 14)
    glyph('Ґ', [[(0, 0), (0, CAP), (324, CAP), (324, CAP + 128), (430, CAP + 128), (430, CAP - HC), (SC, CAP - HC), (SC, 0)]], 60, 14)
    P = 354
    side = [(0, 0), *land(0), (SC, HC)]
    row = side + [(P, HC), *land(P), (P + SC, HC), (2 * P, HC), *land(2 * P)]
    glyph('Ц', [side + [(W - SC, HC), *land(W - SC), (W, HC), *tail(W + 80, 112, HC, -160)]], 60, 18)
    glyph('Ш', [row + [(2 * P + SC, 0)]], 60, 60)
    glyph('Щ', [row + [(2 * P + SC, HC)] + tail(2 * P + SC + 80, 112, HC, -160)], 60, 18)
    m = W / 2
    glyph('Џ', [side + [(W - SC, HC), *land(W - SC), (W, 0), (m + 58, 0), (m + 58, -160), (m - 58, -160), (m - 58, 0)]], 60, 60)
    V = 556
    glyph('Ч', [[*land(0), (SC, 464, -90), (.62, .6), (280, 350, 0), (.5, .5), (V - SC, 382, 20, None), *land(V - SC), (V, 0), (V - SC, 0), (V - SC, 282, None, 199), (.5, .5),
                 (238, 246, 180), (.62, .62), (0, 452, 90)]], 56, 60)
    glyph('Л', [leg(142, 592, CAP, HC, SC, 116)], 10, 60)
    glyph('Д', [[(0, -160), (0, HC), (60, HC), (168, CAP), (576, CAP), (576, HC), (656, HC), (656, -160), (544, -160), (544, 0), (112, 0), (112, -160)],
                Hole([(182, HC), (276, CAP - HC), (576 - SC, CAP - HC), (576 - SC, HC)])], 14, 16)

    K = [(280, CAP), (412, CAP), (190, 454), (456, 0), (280, 0), (88, 332)]
    a, s = .9, 148
    right = arms(s / 2, a, K, 372, 238)
    glyph('Ж', [[(-s / 2, 0), *[(-x, y) for x, y in reversed(right)], (-s / 2, CAP), (s / 2, CAP), *right, (s / 2, 0)]], 9, 9)

    # --------------------------------------------------------------- capitals with bowls
    def Soft(x, r, t=436):
        return ([(x + SC, t), (x + 284, t, 0), (.61, .61), (x + r, t / 2, -90), (.61, .61), (x + 278, 0, 180)],
                Hole([(x + SC, 90), (x + SC, t - 90), (x + 274, t - 90, 0), (.6, .6), (x + r - 164, t / 2, -90), (.6, .6), (x + 268, 90, 180)]))

    body, white = Soft(0, 552)
    glyph('Б', [[(0, 0), (0, CAP), (494, CAP), (494, CAP - HC), (SC, CAP - HC), *body], white], 60, 30)
    glyph('Ь', [[(0, 0), *land(0), *body], white], 60, 30)
    body, white = Soft(140, 552)
    glyph('Ъ', [[(0, CAP), (140 + SC, CAP), *body, (140, 0), (140, CAP - HC), (0, CAP - HC)], white], 16, 30)
    body, white = Soft(0, 522)
    glyph('Ы', [[(0, 0), *land(0), *body], white, [(588, 0), *land(588), (588 + SC, 0)]], 60, 60)
    body, white = Soft(W - 16 - SC, 536, 418)
    glyph('Њ', [[(0, 0), *land(0), (SC, 418), (W - 16 - SC, 418), *land(W - 16 - SC), *body, (W - 16 - SC, 0), (W - 16 - SC, 322), (SC, 322), (SC, 0)], white], 60, 30)
    lj = leg(136, 556, CAP, HC, SC, 114)
    body, white = Soft(556 - SC, 536, 418)
    i = lj.index((556, CAP))
    glyph('Љ', [lj[:i + 1] + body + lj[i + 2:], white], 10, 30)
    glyph('З', drawn['three'][0], 24, 32)
    glyph('Я', [flip(part, 303) for part in drawn['R'][0]], 12, 60)

    # --------------------------------------------------------------- round capitals
    C = drawn['C'][0][0]
    glyph('Є', [C, box(110, 312, 470, 404)], 39, 20, True)
    glyph('Э', [flip(C, 298), box(126, 312, 486, 404)], 20, 39, True)
    o, white = ring(240, 624, CAP, 0, SC, 80)
    glyph('Ю', [[(0, 0), *land(0), (SC, 0)], box(SC - 10, 312, 240 + 40, 408), o, white], 60, 39, 'solids')
    top, low = 634, 82
    glyph('Ф', [[(0, 354, 90), (.61, .61), (300, top, 0), (330, top), *cut(330, 152, CAP + 2), (482, top), (512, top, 0), (.61, .61), (812, 362, -90), (.61, .61), (512, low, 180), (482, low), (482, 0), (330, 0), (330, low), (300, low, 180), (.61, .61)],
                Hole([(SC, 354, 270), (.61, .61), (294, low + 88, 0), (330, low + 88), (330, top - 88), (294, top - 88, 180), (.61, .61)]),
                Hole([(812 - SC, 362, 90), (.61, .61), (518, top - 88, 180), (482, top - 88), (482, low + 88), (518, low + 88, 0), (.61, .61)])], 38, 38)
    glyph('У', [[(0, CAP), (184, CAP), (340, 330), (472, CAP), (590, CAP), (394, 186, -110), (.62, .6), (178, -O, 180), (.5, .5), (58, 6, 166, None), (58, 112, None, -14), (.5, .5),
                 (152, 92, 0), (.6, .55), (262, 180, 66, None)]], 4, 2)

    # --------------------------------------------------------------- Serbian: T and h share a stem
    hook = drawn['j'][0][0]

    def tshe(r):
        x = 136
        return [(0, CAP), (506, CAP), (506, CAP - HC), (x + SC, CAP - HC), (x + SC, 398, None, 30), (.6, .5), (x + SC + 150, 446, 0), (.64, .63), (r, 270, -90), (r, 0), (r - SC, 0),
                (r - SC, 250, 90), (.64, .64), (x + SC + 92, 352, 180), (.5, .6), (x + SC, 312, 212, None), (x + SC, 0), (x, 0), (x, CAP - HC), (0, CAP - HC)]

    glyph('Ћ', [tshe(632)], 16, 52)
    r = 632
    glyph('Ђ', [tshe(r), [(r - SC, 60), (r, 60), (r, -20, -90), (.62, .62), (r - 220, -216, 180), (.5, .5), (r - 298, -206, 171, None), (r - 298, -114, None, -13), (.5, .5), (r - 238, -126, 0), (.6, .62), (r - SC, -10, 90)]], 16, 52, True)
    glyph('ђ', drawn[called('ħ')][0] + [shift([(S, 40), *hook[1:-1], (0, 40)], 496 - S)], drawn[called('ħ')][1], 47, True)

    # --------------------------------------------------------------- marks above
    for c, base, mark, dx, dy in (('й', 'и', 'breve.mark', 0, 0), ('ѝ', 'и', 'grave', -22, 0), ('ў', 'y', 'breve.mark', 0, 0), ('ѓ', 'г', 'acute', 30, 0), ('ќ', 'к', 'acute', 30, 0),
                                  ('Й', 'И', 'breve.mark', 0, 162), ('Ѝ', 'И', 'grave', -22, 162), ('Ў', 'У', 'breve.mark', 0, 162), ('Ѓ', 'Г', 'acute', 34, 162), ('Ќ', 'K', 'acute', 30, 162)):
        sheet.accented[called(c)] = called(base), mark, dx, dy

    # --------------------------------------------------------------- signs
    N = drawn['N'][0][0]
    o = [shift([(x * .56, y * .56, *t) if len((x, y, *t)) > 2 else (x, y) for x, y, *t in part], 650, 296) for part in drawn['o'][0]]
    glyph('№', [N, o[0], Hole(o[1]), box(660, 156, 930, 232)], 60, 30)
    glyph('₽', [*drawn['P'][0], box(-82, 226, SC + 20, 316), box(-82, 84, 330, 166)], 22, 22, 'solids')
    glyph('₴', [flip(drawn['S'][0][0], 270), box(-34, 404, 574, 468), box(-34, 244, 574, 308)], 24, 24, True)
