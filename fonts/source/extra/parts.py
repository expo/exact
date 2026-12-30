"""Shared measures and strokes. Every stroke comes down strong and goes up light."""
X, CAP, ASC, DESC, O = 530, 716, 772, -216, 12
S = 148                  # lowercase stem
SC = 160                 # capital stem
H = 82                   # light horizontal, lowercase
HC = 96                  # light horizontal, capitals and figures
NOTCH, ROOT = 390, 180   # where an upstroke's back and belly leave the stem


class Sheet:
    """Every glyph drawn so far. Later drawings may reuse earlier ones."""
    def __init__(self):
        self.glyphs = {}     # name -> (contours, left bearing, right bearing)
        self.union = {}      # glyphs whose parts overlap: True merges all, "solids" leaves the whites alone
        self.accented = {}   # name -> (base, mark, x shift, y shift)
        self.composed = {}   # name -> (base, the letter whose middle the marks stand over, [(mark, x shift, y shift)])
        self.overlaid = {}   # combining mark -> (mark, where its ink begins)
        self.placed = {}     # name -> ([(part, where its ink begins, y shift)], left bearing, right bearing)

    def glyph(self, name, contours, l, r, union=False):
        self.glyphs[name] = contours, l, r
        if union:
            self.union[name] = union


def up(s):               # the back of an upstroke, leaving a stem edge at s
    return [(s, NOTCH, None, 62), (.7, .5)]


def belly(s):            # and its underside, arriving at the stem from the right
    return [(.74, .5), (s, ROOT, 253.5, None)]


def cut(x, s=S, y=ASC):  # an ascender starts as the pen lands: rising to the right, as on t
    return [(x, y - 40, None, 27), (.5, .5), (x + s, y + 6, 9, None)]


def cut_back(x, s=S, y=ASC):  # the same, drawn from right to left
    return [(x + s, y + 6, None, 189), (.5, .5), (x, y - 40, 207, None)]
