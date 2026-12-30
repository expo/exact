"""Signs of text and arithmetic, spaces, and accents that stand alone."""
from draw import flip, hollow, shape as p, shift
from italic.capitals import recut
from .accents import ACUTE, CEDILLA, DOTS, MACRON, SMALL
from .frame import box, drawn
from .hooked import head, tail

LETTERS = '¦§¨¬\u00ad¯´¶¸\u2002\u2003\u2007\u2008\u2009\u200a\u202f‐‑―†‡′″\u2126∂∆∏∑√∞∫≈≠≤≥'

SECTION = (
    (468, p(372,684,(350,620),(314,648,272,664,228,664),(172,664,138,636,138,590),(138,538,180,510,248,472),
            (344,420,402,372,402,288),(402,220,366,168,298,134),(262,186),(312,212,332,244,332,280),
            (332,326,296,354,214,398),(120,450,68,498,68,586),(68,676,132,728,232,728),(286,728,334,712,372,684))),
    (500, p(406,680,(370,584),(334,612,290,630,244,630),(198,630,172,610,172,576),(172,538,212,514,276,480),
            (378,426,444,372,444,280),(444,202,400,146,320,110),(270,192),(320,218,340,242,340,272),
            (340,308,302,336,218,382),(112,440,56,490,56,584),(56,680,132,732,248,732),(306,732,360,714,406,680))))
PILCROW = (
    (494, p(216,716,(431,716),(431,-112),(373,-112),(373,658),(307,658),(307,-112),(249,-112),(249,316),
            (216,316),(102,316,32,396,32,516),(32,636,102,716,216,716))),
    (530, p(226,716,(479,716),(479,-116),(397,-116),(397,634),(337,634),(337,-116),(255,-116),(255,306),
            (226,306),(104,306,24,388,24,511),(24,634,104,716,226,716))))
PRODUCT = (
    (608, p(52,-112,(52,716),(556,716),(556,-112),(480,-112),(480,652),(128,652),(128,-112))),
    (644, p(42,-112,(42,716),(602,716),(602,-112),(480,-112),(480,618),(164,618),(164,-112))))
SUM = (
    (494, p(28,-112,(28,-56),(252,308),(38,658),(38,716),(454,716),(454,652),(134,652),(342,312),(124,-48),
            (468,-48),(468,-112))),
    (524, p(20,-112,(20,-26),(218,304),(30,630),(30,716),(484,716),(484,618),(184,618),(368,308),(168,-14),
            (502,-14),(502,-112))))
ROOT = (
    (506, p(12,336,(118,390),(216,126),(340,800),(500,800),(500,740),(390,740),(246,-20),(188,-20),(84,310),(34,284))),
    (540, p(6,340,(140,404),(230,188),(338,800),(530,800),(530,710),(414,710),(284,-20),(186,-20),(84,288),(36,264))))
INFINITY = (
    (680, p(340,360,(380,428,434,462,496,462),(586,462,646,396,646,299),(646,202,586,136,496,136),
            (434,136,380,170,340,238),(300,170,246,136,184,136),(94,136,34,202,34,299),(34,396,94,462,184,462),
            (246,462,300,428,340,360)),
          p(302,299,(270,364,232,403,186,403),(136,403,102,360,102,299),(102,238,136,195,186,195),
            (232,195,270,234,302,299))),
    (728, p(364,378,(406,450,464,486,532,486),(634,486,704,410,704,300),(704,190,634,114,532,114),
            (464,114,406,150,364,222),(322,150,264,114,196,114),(94,114,24,190,24,300),(24,410,94,486,196,486),
            (264,486,322,450,364,378)),
          p(308,300,(278,358,244,393,204,393),(158,393,128,354,128,300),(128,246,158,207,204,207),
            (244,207,278,242,308,300))))


def standing(m):
    """Spaces, accents that stand alone, and the strokes of text."""
    pick = m.pick
    for c, w in {'\u2002': 500, '\u2003': 1000, '\u2007': pick(466,492), '\u2009': 134, '\u202f': 134, '\u200a': 67}.items():
        m.add(c, w)
    m.add('\u2008', m.width('.'))
    for c, mark, w, x in (('´', ACUTE, pick(319,340), pick(134,162)), ('¨', DOTS, pick(332,360), pick(166,180)),
                          ('¯', MACRON, pick(322,356), pick(161,178)), ('¸', CEDILLA, pick(300,324), pick(158,167))):
        m.add(c, w, shift(m.marks[mark, SMALL], x))
    m.copy('\u00ad- ‐- ‑- ―— \u2126Ω ∆Δ')
    left, low, right, high = m.up('|').bounds
    m.add('¦', m.width('|'), box(left, low, right, 212), box(left, 372, right, high))


def dagger(m, arms):
    """Its arms widen towards their ends, as those of the asterisk do."""
    x, thin, wide, side = m.pick((180,21,35,146), (200,37,52,164))
    top, y, foot = m.pick((716,532,-100), (716,522,-104))
    if arms == 1:
        return 2*x, p(x-wide,top,(x+wide,top),(x+thin,y+thin),(x+side,y+wide),(x+side,y-wide),(x+thin,y-thin),
                      (x+wide*.92,foot),(x-wide*.92,foot),(x-thin,y-thin),(x-side,y-wide),(x-side,y+wide),(x-thin,y+thin))
    low = top+foot-y        # the second pair of arms, as far from the foot as the first from the top
    return 2*x, p(x-wide,top,(x+wide,top),(x+thin,y+thin),(x+side,y+wide),(x+side,y-wide),(x+thin,y-thin),
                  (x+thin,low+thin),(x+side,low+wide),(x+side,low-wide),(x+thin,low-thin),(x+wide,foot),(x-wide,foot),
                  (x-thin,low-thin),(x-side,low-wide),(x-side,low+wide),(x-thin,low+thin),
                  (x-thin,y-thin),(x-side,y-wide),(x-side,y+wide),(x-thin,y+thin))


def text(m):
    pick = m.pick
    w, half = pick(*SECTION)
    half = m.held(half, 9, 5)
    m.add('§', w, half, flip(half, w, 598))
    w, body = pick(*PILCROW)
    m.add('¶', w, m.held(body, 8, 4))
    w, step = pick((186,126), (214,158))
    prime = pick(p(82,716,(160,716),(92,472),(40,472)), p(80,716,(192,716),(106,444),(32,444)))
    m.add('′', w, prime)
    m.add('″', w+step, prime, shift(prime, step))
    m.f['†'], m.f['‡'] = dagger(m, 1), dagger(m, 2)


def arithmetic(m):
    pick, up, add = m.pick, m.up, m.add
    w = m.width('−')
    a, low, b, high = up('−').bounds
    t, axis = high-low, (high+low)/2
    add('¬', w, p(a,low,(a,high),(b,high),(b,axis-pick(160,176)),(b-pick(60,96),axis-pick(160,176)),(b-pick(60,96),low)))
    # Keep the rhythm of the tilde at the colour of equals.
    wave = up('~').transform(.96,0,0,pick(.76,.79),w*.02,0)
    rise = pick(90,104)
    level = axis-(wave.bounds[1]+wave.bounds[3])/2
    add('≈', w, *(shift(wave, 0, level+y) for y in (-rise,rise)))
    tilt, over, half = pick(84,84), pick(252,276), pick(29,44)
    add('≠', w, up('='), p(w/2-tilt-half,axis-over,(w/2+tilt-half,axis+over),(w/2+tilt+half,axis+over),(w/2-tilt+half,axis-over)))
    less = pick(p(41,350,(41,406),(414,576),(414,510),(114,378),(414,246),(414,180)),
                p(34,336,(34,434),(456,622),(456,514),(168,385),(456,256),(456,148)))
    foot = box(a, 0, b, t)
    add('≤', w, less, foot)
    add('≥', w, flip(less, w), foot)

    # ∂ is the six in a mirror.
    w, six = m.upright['6']
    m.f['∂'] = recut((w, flip(six, w)), *(((w-335,w-120,8),), ((w-325,w-154,8),), 11, 6), m.bold) if m.lean else (w, flip(six, w))
    for c, shapes in ('∏', PRODUCT), ('∑', SUM), ('√', ROOT):
        add(c, *pick(*shapes))
    w, body, eye = pick(*INFINITY)
    add('∞', w, hollow(body, eye, flip(eye, w)))

    # ∫ has the head of f and the tail of j.
    left, right = pick((122,197), (128,250), (92,167), (106,228))
    body = drawn([[*head(m, left), *tail(m, left, right)]])
    add('∫', body.bounds[2]+pick(16,12,66,72), body)


def signs(m):
    standing(m)
    text(m)
    arithmetic(m)
