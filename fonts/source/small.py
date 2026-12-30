"""Small figures and the signs made with them: raised and lowered figures, fractions, ‰ ℠ ℗.

There is one set of small figures. Each is drawn raised, and stands lower in the others."""
from compose import compose
from drawing import art, cut, name, p
from echo import echo
from european import sides
from frame import move

RAISED = dict(zip('⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾', '0123456789+−()'))
LOWERED = dict(zip('₀₁₂₃₄₅₆₇₈₉', '⁰¹²³⁴⁵⁶⁷⁸⁹'))
FRACTIONS = {'¼': '14', '½': '12', '¾': '34', '⅓': '13', '⅔': '23', '⅛': '18', '⅜': '38', '⅝': '58', '⅞': '78'}
LETTERS = ''.join(RAISED) + ''.join(LOWERED) + ''.join(FRACTIONS) + 'ⁿ⁄‰℠℗'

RISE = 292          # of a raised figure, which then ends level with the capitals
FALL = -124         # of a lowered one
AIR = 9         # added on both sides of each
STURDY = .75, .7    # how strongly they are drawn
DENSE = .75, .47    # the 8, which has the least white


def gap(a, b):
    """The least distance between two outlines, as far as they are level with each other."""
    right, left = sides(a)[1], sides(b)[0]
    return min(left[y] - right[y] for y in right if y in left)


def disc(f):
    """The ring of ©."""
    outer, inner = sorted(f.up('©').contours, key=lambda part: part.bounds[0])[:2]
    return cut(outer, inner)


def small(f):
    take, up, add = f.take, f.up, f.add
    for c, like in RAISED.items():
        w, g = echo(f, 'marks' if like in '+−()' else 'figures', like, DENSE if like == '8' else STURDY, .62, .6)
        if like in '()':
            # Centre the enclosure on the raised figures.
            add(c, w + 2 * AIR, move(g, AIR, RISE + 57, 1, .92))
        else:
            add(c, w + 2 * AIR, move(g, AIR, RISE))
    w, g = echo(f, 'lower', 'n', STURDY, .62, .6)
    add('ⁿ', w + 2 * AIR, move(g, AIR, RISE))

    def lowered(y):
        return y * f.lean, y

    for c, like in LOWERED.items():
        compose(c, art[like][0], (like, *lowered(FALL - RISE)))
    for digit in '0123456789':
        like = '⁰¹²³⁴⁵⁶⁷⁸⁹'[int(digit)]
        compose(name(digit) + '.dnom', art[like][0], (like, *lowered(-RISE)))

    run, thick = take((286, 280)), take((68, 98))
    side = take((-52, -46))
    add('⁄', run + thick + 2 * side, p((side, 0), (side + run, 716), (side + run + thick, 716), (side + thick, 0)))

    # The parts of a fraction stand equally far from its stroke.
    clear = take((54, 46))
    stroke = up('⁄')
    for c, (over, under) in FRACTIONS.items():
        above, below = up('⁰¹²³⁴⁵⁶⁷⁸⁹'[int(over)]), up(name(under) + '.dnom')
        # The two diagonals on ⅞ run alongside each other for most of the 7.
        x = clear - gap(above, stroke) + (take((30, 32)) if over == '7' else 0)
        y = x + clear - gap(stroke, below)
        compose(c, y + art[name(under) + '.dnom'][0], ('⁰¹²³⁴⁵⁶⁷⁸⁹'[int(over)], 0, 0), ('⁄', x, 0),
                (name(under) + '.dnom', y, 0))

    # One more ring for ‰.
    percent = up('%')
    rings = [part for part in percent.contours if part.bounds[3] < 500]
    outer, inner = sorted(rings, key=lambda part: part.bounds[0])
    ring = cut(outer, inner)
    step = outer.bounds[2] - outer.bounds[0] + take((44, 34))
    add('‰', art['%'][0] + step, percent, move(ring, step))

    # ℠ has the height of ™, and the P of ℗ that of the R in ®.
    parts = [echo(f, 'upper', c, (.7, .6), .46, .44) for c in 'SM']
    x = 0
    placed = []
    for w, g in parts:
        placed.append(move(g, x, 401))
        x += w
    add('℠', x, *placed)
    w, g = echo(f, 'upper', 'P', (.55, .45), .52, .5)
    a, _, b, _ = g.bounds
    ring = disc(f)
    middle = (ring.bounds[0] + ring.bounds[2]) / 2
    add('℗', art['©'][0], ring, move(g, middle - (a + b) / 2 + take((14, 12)), 179))


def features():
    figures, raised, lowered, under = (' '.join(names) for names in (
        [name(c) for c in '0123456789'], [name(c) for c in '⁰¹²³⁴⁵⁶⁷⁸⁹'], [name(c) for c in '₀₁₂₃₄₅₆₇₈₉'],
        [name(c) + '.dnom' for c in '0123456789']))
    return f"""
        lookup raised {{ sub [{figures}] by [{raised}]; }} raised;
        feature sups {{ lookup raised; }} sups;
        feature subs {{ sub [{figures}] by [{lowered}]; }} subs;
        feature frac {{
            lookup raised;
            sub slash by {name('⁄')};
            lookup under {{ sub [{name('⁄')} {under}] [{raised}]' by [{under}]; }} under;
        }} frac;
    """
