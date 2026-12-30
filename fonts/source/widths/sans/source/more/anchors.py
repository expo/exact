"""Where combining marks sit on the letters of all scripts, and the features that put them there.

The marks are drawn at their height over a small letter, a capital or an ascender, so most points
lie on the baseline. Only a mark above another mark has to be raised. Points are those of the
drawing that stands up; `placed` lets them lean and brings them to whole units."""
from unicodedata import category, combining, normalize

import cyrillic
import greek
from italic import slope
from latin import bare
from .accents import (AT, CAPITAL, CEDILLA, COMMA_BELOW, DOT_BELOW, HORN, HORNED, PAIRS, SINGLE, SMALL, TAIL,
                      TALL, sized)
from .frame import edges, name, span

BELOW = DOT_BELOW, COMMA_BELOW
JOINED = [a+b for a, b in PAIRS]
OVER = {form: [sized(mark, form) for mark in (*SINGLE, *(JOINED if form != TALL else ()))] for form in (SMALL, CAPITAL, TALL)}
KINDS = {'above': [mark for marks in OVER.values() for mark in marks],
         'below': BELOW, 'cedilla': [CEDILLA], 'tail': [TAIL], 'horn': [HORN]}
MARKS = {mark for marks in KINDS.values() for mark in marks}

# Letters drawn as Latin ones have their marks in the same place.
TWINS = {c: normalize('NFD', b)[0] for c, b in {**greek.TWINS, **cyrillic.TWINS}.items()}
DOTLESS = 'dotlessj'
ORIGIN = 'origin'       # the point by which every mark hangs
SOFT = {'i': 'ı', 'і': 'ı', 'j': DOTLESS, 'ј': DOTLESS, 'į': 'ı'+TAIL, 'ị': 'ı'+DOT_BELOW}


def letter(c):
    if c == DOTLESS:
        return True
    n = ord(c) if len(c) == 1 else 0
    known = 0x41 <= n < 0x2b0 or 0x370 <= n < 0x530 or 0x1e00 <= n < 0x1f00
    return known and category(c) in ('Lu', 'Ll') and c not in 'ªº'


def root(c):
    """The letter without its marks."""
    if c == DOTLESS:
        return 'j'
    base = normalize('NFD', HORNED.get(c, c))[0]
    return TWINS.get(base, base)


def top(m, c, sides, bounds):
    """The middle of a letter under a mark."""
    base = root(c)
    if base in 'ıij':
        left, right = span(sides, 440, 480)
        return (left+right)/2
    if base in 'bhklþђћƙɓ':
        left, right = span(sides, 660, 700)
        return min(right-m.pick(37.5,61), left+m.pick(37.5,61))
    if base in 'dɗɖ':
        return m.pick(367.5,391,352.5,378)
    return m.centres.get(base, (bounds[0]+bounds[2])/2)


def aside(m, c):
    """Whether a mark below stands beside the tail of c."""
    base = root(c)
    return base in 'yƴjŋɖƒ' or base in 'fſ' and m.lean


def foot(m, c, sides, bounds):
    """The middle of what a letter stands on, or a place beside a tail."""
    base = root(c)
    if base in 'yƴ':
        return m.centres['y']+m.pick(104,134,92,122)
    if aside(m, c):
        left, right = span(sides, -200, -90)
        return left-m.pick(66,82) if base in 'ŋ' else right+m.pick(78,96)
    if base in m.centres and base not in 'rTYPFhkl' and bounds[1] > -40:
        return m.centres[base]
    if bounds[1] < -100:
        return (bounds[0]+bounds[2])/2
    left, right = span(sides, -1, 40)
    return (left+right)/2


def under(m, c, body, x):
    """How far a mark at x has to drop, to hang below what the letter has there."""
    near = 3000 if any(combining(k) in (202,220) for k in normalize('NFD', c)[1:]) else m.pick(74,88)
    low = min((part.bounds[1] for part in body.contours if part.bounds[1] < -90
               and part.bounds[0] < x+near and x-near < part.bounds[2]), default=0)
    return low+m.pick(56,52)


def seats(m):
    """The points of every letter and mark: {character: {kind of mark: (x, y)}}. Notes in
    `m.forms` which size of mark each letter takes above it."""
    f = m.f
    w, _ = f['j']
    f[DOTLESS] = w, bare(f, 'j')[1]
    found, m.forms = {}, {}
    for c in [c for c in f if letter(c)]:
        body = f[c][1]
        room = m.before(c) if len(c) == 1 else m.before('j')
        flat = body.transform(1, 0, 0, 1, -room, 0)
        bounds, sides = flat.bounds, edges(flat)
        high = bounds[3]
        marks = normalize('NFD', c)[1:] if len(c) == 1 else ''
        form, y = SMALL, 0
        if any(combining(k) == 230 for k in marks) and c not in 'ij':
            form, y = CAPITAL, high-716-27
        elif c not in 'iјjіịį' and high > 625:
            form = CAPITAL if high < 740 or c in 'ƯƠỰỢƘƳŉ' else TALL
        m.forms[c] = form
        down = foot(m, c, sides, bounds)
        at = {'above': (top(m, c, sides, bounds), y),
              'below': (down, 0 if aside(m, c) or bounds[1] > -90 else min(0, under(m, c, flat, down)))}
        if all(combining(k) == 230 for k in marks):
            rise = 180 if c.isupper() else 0
            at['cedilla'] = lowest(sides, down), 0
            at['tail'] = corner(m, sides, bounds, down), 0
            at['horn'] = span(sides, 468+rise)[1], rise
        found[c] = {kind: (x+room, y) for kind, (x, y) in at.items()}
    for mark in KINDS['above']:
        found[mark] = {'above': (AT, f[mark][1].bounds[3]-716-27)}
    for mark in BELOW:
        found[mark] = {'below': (AT, f[mark][1].bounds[1]+m.pick(40,44))}
    found[ORIGIN] = {'below': (AT, 0)}
    return found


def lowest(sides, x):
    """Where a cedilla touches the letter: below the middle, or under the last foot."""
    left, right = span(sides, -12, 12)
    return x if left <= x <= right else right


def corner(m, sides, bounds, x):
    """Where a tail leaves the letter."""
    left, right = span(sides, -1, 2)
    if right < left or bounds[1] < -5:
        return x+m.pick(16,20)
    return right-m.pick(74,112)


def placed(light, dark, grade, leaning):
    """The points of the two finished fonts. The Regular leans towards the Bold, as its outlines do."""
    out = []
    for t, half in (grade, slope.HALF[False]), (1, slope.HALF[True]):
        lean = lambda x, y: (round(x+(y-half)/slope.RISE if leaning else x), round(y))
        out.append({c: {kind: lean(*(u+(v-u)*t for u, v in zip(light[c][kind], dark[c][kind]))) for kind in kinds}
                    for c, kinds in light.items()})
    return out


def glyphs(characters):
    return ' '.join(name(c) for c in characters)


def features(points, forms):
    """`points` for one font as `placed` gives them, and the size of mark for each letter."""
    origin, _ = points[ORIGIN]['below']
    text = [f'@{kind} = [{glyphs(marks)}];' for kind, marks in (
        ('Above', KINDS['above']), ('Small', OVER[SMALL]), ('Capital', OVER[CAPITAL]), ('Lone', SINGLE), ('Tall', OVER[TALL]))]
    text += [f'markClass [{glyphs(marks)}] <anchor {origin} 0> @{kind};' for kind, marks in KINDS.items()]
    text += ['lookup capital { sub @Small by @Capital; } capital;', 'lookup tall { sub @Lone by @Tall; } tall;']
    text.append('feature ccmp {\n  lookupflag UseMarkFilteringSet @Above;\n  lookup undotted {')
    for c, parts in SOFT.items():
        text.append(f"    sub {name(c)}' @Above by {name(parts) if parts == DOTLESS else glyphs(parts)};")
    text.append('  } undotted;\n  lookup joined {')
    # Over an ascender there is no room for a pair; two marks stand one above the other.
    text.append(f"    ignore sub [{glyphs(c for c in forms if forms[c] == TALL)}] @Above' @Above';")
    text += [f"    sub {name(a)}' {name(b)}' by {sized(a+b, SMALL)};" for a, b in PAIRS]
    text.append('  } joined;\n  lookup sized {')
    text.append("    sub @Above @Small' lookup capital;")
    for form, lookup, marks in (CAPITAL, 'capital', '@Small'), (TALL, 'tall', '@Lone'):
        text.append(f"    sub [{glyphs(c for c in forms if forms[c] == form)}] {marks}' lookup {lookup};")
    text.append('  } sized;\n} ccmp;')

    def rows(command, holders, kinds):
        for c in holders:
            found = ' '.join('<anchor {} {}> mark @{}'.format(*points[c][kind], kind) for kind in kinds if kind in points[c])
            if found:
                yield f'    pos {command} {name(c)} {found};'

    text += ['feature mark {', '  lookup over {', *rows('base', forms, ('above','below')), '  } over;',
             '  lookup joining {', *rows('base', forms, ('cedilla','tail','horn')), '  } joining;', '} mark;']
    text += ['feature mkmk {', '  lookup stacked {', '    lookupflag UseMarkFilteringSet @Above;',
             *rows('mark', KINDS['above'], ('above',)), '  } stacked;',
             '  lookup hung {', f'    lookupflag UseMarkFilteringSet [{glyphs(BELOW)}];',
             *rows('mark', BELOW, ('below',)), '  } hung;', '} mkmk;']
    return text
