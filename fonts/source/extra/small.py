"""Small figures. There is one set, drawn once at the height of an exponent; fractions and indices move it."""
from math import cos, hypot, radians, sin

from extra.european import called
from extra.outline import area, box, contour, Hole, turn
from extra.parts import CAP, O

WIDE, TALL = .62, .58            # the size of a small figure
SIDE, LEVEL = 9, 6               # and what its strokes gain on either side
RAISED, LOWERED = 296, -110      # where exponents and indices stand

FIGURES = dict(zip('0123456789', 'zero one two three four five six seven eight nine'.split()))
UPPER = dict(zip('⁰¹²³⁴⁵⁶⁷⁸⁹', FIGURES.values()))
LOWER = dict(zip('₀₁₂₃₄₅₆₇₈₉', FIGURES.values()))
FRACTIONS = {'¼': '14', '½': '12', '¾': '34', '⅓': '13', '⅔': '23', '⅛': '18', '⅜': '38', '⅝': '58', '⅞': '78'}
LETTERS = [*UPPER, *LOWER, *FRACTIONS, *'⁺⁻⁽⁾ⁿ⁄']
BAR = 330                        # how far a fraction's stroke leans from foot to head
AFTER = {'1': -92}               # from the right side of the upper figure to the foot of the stroke
BEFORE = {'4': -150}             # from the head of the stroke to the left side of the lower figure


def is_reach(n):
    return isinstance(n, float) or len(n) == 2 and max(n) < 2 and min(n) > 0


def heading(node, other, given, forward):
    """The direction in which the outline passes a node, on the side of its neighbour `other`."""
    if given is not None:
        return cos(radians(given)), sin(radians(given))
    dx, dy = (other[0] - node[0], other[1] - node[1]) if forward else (node[0] - other[0], node[1] - other[1])
    length = hypot(dx, dy)
    return dx / length, dy / length


def stout(nodes, side, level):
    """The outline with every edge moved out, by `side` across and `level` up and down."""
    points = [n for n in nodes if not is_reach(n)]
    out = -1 if area(contour(nodes)) > 0 else 1          # which way is out of the outline
    if isinstance(nodes, Hole):
        out = -out
    moved = {}
    for i, n in enumerate(points):
        a = heading(n, points[i - 1], n[2] if len(n) > 2 else None, False)
        b = heading(n, points[(i + 1) % len(points)], n[-1] if len(n) > 2 else None, True)
        (ax, ay), (bx, by) = ((-v * out * side, u * out * level) for u, v in (a, b))
        cross = a[0] * b[1] - a[1] * b[0]
        if abs(cross) < .05:
            moved[i] = n[0] + ax, n[1] + ay
        else:                                            # where the two moved edges meet
            t = ((bx - ax) * b[1] - (by - ay) * b[0]) / cross
            moved[i] = n[0] + ax + a[0] * t, n[1] + ay + a[1] * t
    result, i = type(nodes)(), 0
    for n in nodes:
        if n is points[i % len(points)]:
            result.append((*moved[i], *n[2:]))
            i += 1
        else:
            result.append(n)
    return result


def small(sheet):
    glyph, drawn = sheet.glyph, sheet.glyphs

    def reduced(nodes, y):
        res = type(nodes)()
        for n in nodes:
            res.append(n if is_reach(n) else (n[0] * WIDE, n[1] * TALL + y, *n[2:]))
        return stout(res, SIDE, LEVEL)

    for c, name in UPPER.items():
        contours, left, right = drawn[name]
        glyph(called(c), [reduced(part, RAISED + LEVEL) for part in contours], left * .7, right * .7)
    n = drawn['n'][0][0]
    glyph(called('ⁿ'), [reduced(n, RAISED + LEVEL)], 34, 32)

    middle, t = RAISED + 212, 66
    w = 296
    c, h = w / 2, t / 2
    glyph(called('⁺'), [[(0, middle - h), (0, middle + h), (c - h, middle + h), (c - h, middle + c), (c + h, middle + c), (c + h, middle + h), (w, middle + h),
                         (w, middle - h),
                         (c + h, middle - h), (c + h, middle - c), (c - h, middle - c), (c - h, middle - h)]], 30, 30)
    glyph(called('⁻'), [box(0, middle - h, w, middle + h)], 30, 30)
    paren = [(84, 772, None, 238), (.5, .55), (0, 508, 270), (.55, .5), (84, 244, 302, None), (166, 244, None, 120), (.5, .55), (92, 508, 90), (.55, .5),
            (166, 772, 60, None)]
    glyph(called('⁽'), [paren], 32, 12)
    glyph(called('⁾'), [turn(paren, 83, 508)], 12, 32)

    bar = [(0, -O), (86, -O), (86 + BAR, CAP + O), (BAR, CAP + O)]
    glyph(called('⁄'), [bar], -74, -74)

    # --------------------------------------------------------------- the same figures lower down
    raised = {name: called(c) for c, name in UPPER.items()}
    for c, name in LOWER.items():
        _, left, right = drawn[raised[name]]
        sheet.placed[called(c)] = [(raised[name], 0, LOWERED - RAISED)], left, right
        sheet.placed[name + '.dnom'] = [(raised[name], 0, -RAISED)], left, right
    for c, (over, under) in FRACTIONS.items():
        width = max(n[0] for n in drawn[raised[FIGURES[over]]][0][0] if not is_reach(n)) + SIDE
        stroke = width + AFTER.get(over, -100)
        sheet.placed[called(c)] = [(raised[FIGURES[over]], 0, 0), (called('⁄'), stroke, 0),
                                   (raised[FIGURES[under]], stroke + 86 + BAR + BEFORE.get(under, -100), -RAISED)], 26, 26


def features():
    """A fraction may also be typed, with figures on either side of its stroke."""
    names = ' '.join(FIGURES.values())
    over, under = (' '.join(each) for each in ([called(c) for c in UPPER], [n + '.dnom' for n in FIGURES.values()]))
    return f"""
feature numr {{ sub [{names}] by [{over}]; }} numr;
feature dnom {{ sub [{names}] by [{under}]; }} dnom;"""
