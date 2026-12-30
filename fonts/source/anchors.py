"""Where combining marks sit on the letters of all scripts, and the features that put them there.

The marks are drawn at their height over a small letter, a capital or an ascender, so most
points lie on the baseline. Only a mark above another mark has to be raised."""
from unicodedata import category, combining, normalize

from accents import (
    ACUTE, AT, BREVE, CAPITAL, CARON, CEDILLA, COMMA_BELOW, DOT_BELOW, DOTS, GRAVE, HAT, HOOK, HORN, MACRON, SEATS,
    SHOWN, SMALL, TAIL, TALL, TILDE, edges, middle, pair, raised, sized)
from compose import seat, seats
from drawing import art, name
from frame import FAR
from hooked import stroke

ABOVE = (*SHOWN, HOOK)
PAIRS = [(a, b) for a, second in ((HAT, ACUTE + GRAVE + HOOK + TILDE), (BREVE, ACUTE + GRAVE + HOOK + TILDE),
                                  (DOTS, MACRON + ACUTE + CARON + GRAVE)) for b in second]
JOINED = [pair(*two) for two in PAIRS]
BELOW = DOT_BELOW, COMMA_BELOW
OVER = {form: [sized(mark, form) for mark in (*ABOVE, *(JOINED if form != TALL else ()))] for form in (SMALL, CAPITAL, TALL)}
KINDS = {'above': [mark for marks in OVER.values() for mark in marks],
         'below': BELOW, 'cedilla': CEDILLA, 'tail': TAIL, 'horn': HORN}

# Letters drawn as Latin ones have their marks in the same place.
LIKE = dict(pair for pair in (
    'аa еe оo рp сc уy хx ѕs іi јj АA ЕE ОO РP СC ТT ХX ІI ЈJ НH КK МM ВB οo νv ΑA ΕE ΖZ ΗH ΙI ΝN ΟO ΤT ΥY ΡP').split())
SOFT = {'i': 'ı', 'і': 'ı', 'j': 'dotlessj', 'ј': 'dotlessj', 'į': 'ı' + TAIL, 'ị': 'ı' + DOT_BELOW}

forms = {}      # the size of mark that each letter takes above it


def letters():
    return [c for c in art if c == 'dotlessj' or len(c) == 1 and category(c) in ('Lu', 'Ll') and script(c)]


def script(c):
    n = ord(c)
    return 0x41 <= n < 0x250 or 0x250 <= n < 0x2B0 or 0x370 <= n < 0x530 or 0x1E00 <= n < 0x1F00


def bare(c):
    """The letter without its marks."""
    if c in 'ơưƠƯ':
        return dict(zip('ơưƠƯ', 'ouOU'))[c]
    base = normalize('NFD', c)[0]
    return LIKE.get(base, base)


def top(f, c, g):
    """The middle of a letter under a mark."""
    base = bare(c) if len(c) == 1 else 'j'
    if base in 'ıi' or c == 'dotlessj' or base == 'j':
        a, _, b, _ = f.above(f.below(g, 480), 440).bounds
        return (a + b) / 2
    if base in SEATS:
        return middle(f, f.up(SEATS[base]), raised(base))
    if base in 'bhklþђћƙɓ':
        return sum(stroke(f, g, 640, False)) / 2 if base != 'ђ' or not f.lean else middle(f, g)
    if base in 'dɗɖ':
        return sum(stroke(f, g, 640)) / 2
    return middle(f, g)


def foot(f, c, g):
    """The middle of what a letter stands on, or a place beside a tail."""
    a, low, b, _ = g.bounds
    take, base = f.take, bare(c) if len(c) == 1 else 'j'
    if base in 'yƴ':
        return top(f, c, g) + take((132, 164))
    if aside(f, c):
        side = edges(f, g, -150, -140) if low < -150 else edges(f, g, 0, 10)
        return side[0] - take((74, 90)) if base in 'ŋɖ' else side[1] + take((92, 106))
    if base in SEATS and base not in 'rTYPF' and low > -40:
        return middle(f, f.up(SEATS[base]), raised(base))
    if low < -100:
        return (a + b) / 2
    left, right = edges(f, g, -1, 40)
    return (left + right) / 2


def aside(f, c):
    """Whether a mark below stands beside the tail of c."""
    base = bare(c) if len(c) == 1 else 'j'
    return base in 'yƴjŋɖƒ' or base == 'f' and f.lean


def under(f, c, g, x):
    """How far a mark at x has to drop, to hang below what the letter has there."""
    near = FAR if any(combining(m) in (202, 220) for m in normalize('NFD', c)[1:]) else f.take((84, 76))
    there = [part.bounds for part in f.below(g, -70).contours]
    low = min((bottom for a, bottom, b, _ in there if a < x + near and x - near < b), default=0)
    return low + f.take((62, 58)) if low < -90 else 0


def anchor(f):
    """Note the points of every letter."""
    put_dotless(f)
    for c in letters():
        g = f.up(c)
        _, low, _, high = g.bounds
        marked = len(c) == 1 and any(combining(m) == 230 for m in normalize('NFD', c)[1:])
        x = top(f, c, g)
        plain = high < 625 or c in 'iјjіịį'
        y = 0
        if marked:
            form, y = CAPITAL, high - 716 - 27
        elif plain:
            form = ''
        else:
            form = CAPITAL if high < 740 or c in 'ƯƠỰỢƘƳŉ' else TALL
        forms[c] = form
        down = foot(f, c, g)
        points = [('above', x, y), ('below', down, 0 if aside(f, c) else under(f, c, g, down))]
        if len(c) == 1 and normalize('NFD', c) == c:
            tall = high > 640
            points += [('cedilla', *attach(f, g, down)), ('tail', *corner(f, g, down)),
                       ('horn', stroke(f, g, 648 if tall and c.isupper() else 470)[1], 178 if tall and c.isupper() else 0)]
        seat(c, *((kind, px + f.lean * py, py) for kind, px, py in points))
    for mark in KINDS['above']:
        high = f.up(mark).bounds[3] - 716 - 27
        seat(mark, ('above', AT + f.lean * high, high))
    for mark in BELOW:
        low = f.up(mark).bounds[1] + f.take((40, 44))
        seat(mark, ('below', AT + f.lean * low, low))


def put_dotless(f):
    """j without its dot. ı is there already."""
    f.add('dotlessj', art['j'][0], f.below(f.up('j'), 585))


def attach(f, g, x):
    """Where a cedilla touches the letter: below the middle, or under the last foot."""
    slab = [part.bounds for part in f.above(f.below(g, 12), -1).contours]
    if not slab or any(a - 5 <= x <= b + 5 for a, _, b, _ in slab):
        return x, 0
    a, _, b, _ = max(slab, key=lambda s: s[2])
    return (a + b) / 2, 0


def corner(f, g, x):
    """Where a tail leaves the letter."""
    slab = [part.bounds for part in f.above(f.below(g, 2), -1).contours]
    if not slab or g.bounds[1] < -5:
        return x + f.take((20, 26)), 0
    return max(b for _, _, b, _ in slab) - f.take((40, 54)), 0


def glyphs(characters):
    return ' '.join(name(c) for c in characters)


def features():
    text = [f'@{kind} = [{glyphs(marks)}];' for kind, marks in (
        ('Above', KINDS['above']), ('Small', OVER[SMALL]), ('Capital', OVER[CAPITAL]), ('Lone', ABOVE), ('Tall', OVER[TALL]))]
    text += [f'markClass [{glyphs(marks)}] <anchor {AT} 0> @{kind};' for kind, marks in KINDS.items()]
    text += ['lookup capital { sub @Small by @Capital; } capital;', 'lookup tall { sub @Lone by @Tall; } tall;']
    text.append('feature ccmp {\n  lookupflag UseMarkFilteringSet @Above;')
    text.append('  lookup undotted {')
    for c, parts in SOFT.items():
        replacement = name(parts) if parts == 'dotlessj' else glyphs(parts)
        text.append(f"    sub {name(c)}' @Above by {replacement};")
    text.append('  } undotted;')
    text.append('  lookup joined {')
    text += [f'    sub {name(a)} {name(b)} by {pair(a, b)};' for a, b in PAIRS]
    text.append('  } joined;\n  lookup sized {')
    text.append("    sub @Above @Small' lookup capital;")
    for form, lookup, marks in (CAPITAL, 'capital', '@Small'), (TALL, 'tall', '@Lone'):
        text.append(f"    sub [{glyphs(c for c in forms if forms[c] == form)}] {marks}' lookup {lookup};")
    text.append('  } sized;\n} ccmp;')

    def points(command, holders, kinds):
        for c in holders:
            found = ' '.join('<anchor {} {}> mark @{}'.format(*seats[c][kind], kind) for kind in kinds if kind in seats[c])
            if found:
                yield f'    pos {command} {name(c)} {found};'

    bases = list(forms)
    text += ['feature mark {', '  lookup over {', *points('base', bases, ('above', 'below')), '  } over;',
             '  lookup joining {', *points('base', bases, ('cedilla', 'tail', 'horn')), '  } joining;', '} mark;']
    text += ['feature mkmk {', '  lookup stacked {', '    lookupflag UseMarkFilteringSet @Above;',
             *points('mark', KINDS['above'], ('above',)), '  } stacked;',
             '  lookup hung {', f'    lookupflag UseMarkFilteringSet [{glyphs(BELOW)}];',
             *points('mark', BELOW, ('below',)), '  } hung;', '} mkmk;']
    return '\n'.join(text)
