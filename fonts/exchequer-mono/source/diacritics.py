"""Letter accents and free marks. Retain the two sizes of the original set."""
import unicodedata

from draw import cut, ease, join, mirror, move, outline, oval, poly, rect, turn
from parts import fit, portion
import stacks


# Crown positions in drawing coordinates. Fractional displacements in the
# outlines are rounded once, before the accents are attached.
def crown(g, c):
    w = g.w
    centres = {
        'A': w(302, 300), 'a': w(298, 300), 'B': 278, 'b': 300,
        'C': w(329, 334), 'c': w(333, 336), 'D': w(281, 286),
        'E': w(304, 308), 'e': w(309, 313), 'F': 306, 'f': 353,
        'G': w(321, 324), 'g': w(305, 300), 'i': w(316, 317),
        'ı': w(316, 317), 'J': w(310, 308), 'j': w(370, 368), 'L': 201,
        'l': 242, 'n': 308, 'O': w(310, 311), 'o': w(313, 315),
        'P': 282, 'R': w(286, 288), 'r': w(327, 334), 'S': 306,
        's': w(307, 308), 't': 260, 'Y': w(304, 300), 'y': w(308, 304),
        'α': 275, 'ι': w(213, 204), 'υ': 278, 'τ': 270, 'Γ': 254,
        'г': 254, 'Ơ': 241, 'ơ': 243, 'Ư': 232, 'ư': 234,
        'Ɔ': 254, 'ɔ': 257, 'ɛ': 288, 'ɖ': 280, 'dotlessj': w(370, 368),
    }
    models = dict(zip('АВСЕГІЈОРЅУаеіјорсуΟΕΑΙο', 'ABCEΓIJOPSYaeijopcyOEAIo'))
    return centres.get(models.get(c, c), 300)


def foot(g, base):
    # On y the dot rides to the right of the falling stroke.
    return {'y': g.w(456, 476), 'у': g.w(456, 476), 'ƴ': g.w(456, 476),
            'j': 509, 'ј': 509, 'ŋ': 85, 'Ŋ': 92, 'ђ': 144, 'ĳ': 72,
            'Ƒ': 416, 'ƒ': 455, 'ɣ': 546, 'χ': 300,
            'dotlessj': 509, 'Y': 300, 'O': 290, 'o': 286, 'I': 300, 'i': 309,
            'a': 286, 'e': 320, 'c': 333, 'C': 340, 'U': 294, 'u': 294,
            't': 354, 'l': 376, 'p': 346, 'q': 244, 'g': 548, 'r': 205,
            'Ơ': 278, 'ơ': 274, 'Ư': 272, 'ư': 274}.get(base, 300)


def capmark(c):
    return f'cap{ord(c):04X}'


def accents(g):
    w = g.w
    for index, lower, upper in (
        (0, 'ù', 'Ù'), (1, 'ú', 'Ú'), (2, 'û', 'Û'), (3, 'ũ', 'Ũ'),
        (4, 'ū', 'Ū'), (6, 'ŭ', 'Ŭ'), (7, 'ż', 'Ż'), (8, 'ü', 'Ü'),
        (10, 'ů', 'Ů'), (11, 'ű', 'Ű'), (12, 'ž', 'Ž'),
    ):
        mark = chr(0x300+index)
        g[mark] = portion(g[lower], lambda x, y, r, t: y > 600)
        g[capmark(mark)] = portion(g[upper], lambda x, y, r, t: y > 750)

    g['\u0309'] = outline(w("""
        M262 627 L262 646 C262 703 350 699 350 748
        C350 771 329 783 296 783 C265 783 237 774 210 755
        L180 807 C213 831 255 845 301 845 C381 845 431 810 431 754
        C431 677 329 677 329 641 L329 627 Z""", """
        M246 627 L246 646 C246 706 342 709 342 749
        C342 769 323 780 291 780 C259 780 228 769 199 750
        L161 817 C198 843 250 860 305 860 C394 860 451 824 451 759
        C451 675 342 678 342 642 L342 627 Z"""))
    g[capmark('\u0309')] = fit(g['\u0309'], w(172, 154), 786, w(432, 454), 958)
    # Beside a horn the tilde is a little shorter and further to the left.
    for name, tilde in (('tilde.horn', '\u0303'), ('capTilde.horn', capmark('\u0303'))):
        x, y, r, t = g[tilde].bounds
        g[name] = fit(g[tilde], x+w(6, 8), y, r-w(38, 42), t)
    g['\u0323'] = oval(300, -139, w(64, 79), w(65, 80))
    g['\u0326'] = move(portion(g['ș'], lambda x, y, r, t: t < 0), w(4, -2), 0)
    g['\u0327'] = join(g['¸'], rect(w(268, 257), -14, w(322, 337), 22))
    g['\u0328'] = move(cut(g['Ą'], rect(-50, 0, 650, 750)), w(-274, -282), 0)
    g['\u031b'] = outline(w("""
        M202 520 C320 521 358 573 311 666 L391 694
        C452 547 384 450 202 447 Z""", """
        M186 510 C313 514 345 574 293 662 L394 697
        C462 548 391 415 186 411 Z"""))
    g['dotlessj'] = portion(g['j'], lambda x, y, r, t: t < 600)


def other_marks(g):
    w = g.w
    # A single width for the bars in the short, below-base signs.
    t = w(59, 77)
    g['\u0305'] = rect(-3, 680, 603, 680+t)
    g['\u030d'] = rect(300-t/2, 627, 300+t/2, 836)
    g['\u030e'] = join(move(g['\u030d'], -85, 0), move(g['\u030d'], 85, 0))
    g['\u030f'] = mirror(g['\u030b'])
    g['\u0310'] = join(fit(g['\u0306'], 75, 625, 525, 770), oval(300, 825, w(54, 65)))
    g['\u0311'] = turn(g['\u0306'], y=721)
    g['\u0313'] = move(g['\u0326'], 0, 879)
    g['\u0312'] = turn(g['\u0313'], y=723)
    g['\u0314'] = mirror(g['\u0313'])
    g['\u0315'] = move(g['\u0313'], 173, 0)
    g['\u031a'] = join(rect(336, 743, 526, 743+t), rect(526-t, 625, 526, 760))
    g['\u0316'] = fit(g['\u0300'], 158, -234, 411, -61)
    g['\u0317'] = mirror(g['\u0316'])
    g['\u0318'] = join(rect(162, -151-t/2, 397, -151+t/2), rect(375-t, -244, 397, -58))
    g['\u0319'] = mirror(g['\u0318'])
    ring = cut(oval(300, -148, 107, 98), oval(300, -148, 107-t, 98-t))
    g['\u031c'] = cut(move(ring, 52, 0), rect(358, -250, 550, -32))
    g['\u031d'] = join(rect(166, -238, 434, -238+t), rect(300-t/2, -216, 300+t/2, -60))
    g['\u031e'] = turn(g['\u031d'], y=-149)
    g['\u0320'] = rect(166, -148-t/2, 434, -148+t/2)
    g['\u031f'] = join(g['\u0320'], rect(300-t/2, -246, 300+t/2, -50))
    g['\u0321'] = outline(f"""
        M{300-t} 17 L300 17 L300 -84
        C300 -148 331 -181 383 -181 L383 -243
        C297 -243 {300-t} -189 {300-t} -113 Z""")
    g['\u0322'] = mirror(g['\u0321'])
    g['\u0324'] = move(g['\u0308'], 0, -864)
    g['\u0325'] = ring


def tonos(g):
    w = g.w
    width = w(42, 60)
    g['΄'] = poly(300-width, 630, 318, w(824, 830), w(426, 458), w(824, 830), 300+width, 630)
    # A capital makes room for its tonos on the left, level with the caps.
    # Give the letter's middle half the movement and keep its stems whole.
    side = g['capTonos'] = poly(w(0, -2), w(582, 574), w(24, 16), 746,
                                w(114, 122), 746, w(66, 78), w(582, 574))
    room = {
        'Ε': w(((180, 76), (456, 26)), ((212, 100), (472, 34))),
        'Η': w(((165, 86), (435, 40)), ((194, 104), (406, 36))),
        'Ι': w(((88, 76), (252, 52), (348, 52), (512, 40)),
               ((70, 88), (227, 56), (373, 56), (530, 44))),
        'Ο': w(((132, 64), (468, 14)), ((166, 72), (434, 10))),
        'Υ': w(((128, 126), (254, 72), (346, 72), (476, 24)),
               ((162, 144), (240, 72), (360, 72), (442, 6))),
        'Ω': w(((168, 62), (432, 12)), ((190, 70), (410, 10))),
    }
    g.compose('Ά', 'Α', ('capTonos', w(34, 22), 0))
    for c, base in zip('ΈΉΊΌΎΏ', 'ΕΗΙΟΥΩ'):
        shift = w(14, 6) if base in 'ΟΩ' else 0
        g[c] = join(ease(g[base], *room[base]), move(side, shift, 0))
    for c, base in zip('άέήίόύώ', 'αεηιουω'):
        g.compose(c, base, ('΄', crown(g, base)-300, 0))
    # Between the dots of a dialytika the tonos stands higher and slimmer.
    r = w(50, 61)
    g['΅'] = join(oval(112, 700, r), oval(488, 700, r),
                  poly(w(240, 232), 668, w(296, 290), 884, w(384, 398), 884, w(312, 324), 668))
    for c, base in zip('ΐΰ', 'ιυ'):
        g.compose(c, base, ('΅', -43 if c == 'ΐ' else -10, 0))
    g.compose('ϊ', 'ι', ('\u0308', -67, 0))


def draw(g):
    accents(g)
    other_marks(g)
    tonos(g)
    stacks.draw(g)
    letters = ('ǍǎǏǐǑǒǓǔǸǹḾḿṢṣΪΫϋЀЁЃЇЌЍЎЙйѐёѓїќѝўӢӣӮӯ'
               + ''.join(chr(i) for i in range(0x1ea0, 0x1efa)))
    for ch in letters:
        if ch in g.old:
            continue
        base, *marks = unicodedata.normalize('NFD', ch)
        if '\u031b' in marks:
            base = unicodedata.normalize('NFC', base+'\u031b')
            marks.remove('\u031b')
        parts = []
        if '\u0323' in marks:
            parts.append(('\u0323', foot(g, base)-300, 0))
            marks.remove('\u0323')
        if marks:
            mark = marks[0]
            if len(marks) == 2:
                mark = stacks.stack_name(*marks, base.isupper())
            elif base.isupper():
                mark = capmark(mark)
            if marks[0] == '\u0303' and base in 'ƠơƯư':
                mark = 'capTilde.horn' if base.isupper() else 'tilde.horn'
            parts.append((mark, crown(g, base)-300, 0))
            if base in 'iі':
                base = 'ı'
        g.compose(ch, base, *parts)
