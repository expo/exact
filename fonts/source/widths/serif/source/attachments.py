"""Default letter forms, number features and mark attachment in final coordinates."""
from unicodedata import normalize
import pathops
from outline import rect
from italicspace import groups
from spacing import substitutions
from tones import (HIGH, SIDE, HORN, LOW, BELOW, LOWER, COMMA, ATTACHED, OGONEK,
                   PLAIN, center, under)


def joins(gl, dx, lean, x, right):
    """Find ink at the baseline or the bottom of the descender. A tail
    drawn on the optical centre of x or w would float between the feet.
    """
    p = pathops.Path()
    gl.draw(p.getPen(), None)
    bottom = gl.yMin
    strip = rect(gl.xMin - 1, bottom + 3, gl.xMax + 1, bottom + 7)
    ink = pathops.op(p, strip, pathops.PathOp.INTERSECTION)
    spans = [(a, b) for a, _, b, _ in (c.bounds for c in ink.contours)]
    shift = dx + lean*(bottom - 256)

    def nearest(target):
        options = []
        for a, b in spans:
            inside = min((b - a)/2, 12)
            options.append(max(a + inside, min(target + shift, b - inside)) - shift)
        return min(options, key=lambda pos: (abs(pos - target), -pos))

    return nearest(x), nearest(right)


def features(d):
    name = d.name

    def names(seq):
        return ' '.join(name(c) for c in seq)

    lines = substitutions(name)
    lines.extend([f'@Above = [{names(HIGH)}];', f'@Below = [{names(BELOW)}];'])
    classes = [(HIGH, 'raise'), (HORN, 'horn'), (SIDE, 'side'), (LOW, 'under'),
               (COMMA + LOWER, 'lower'), (ATTACHED, 'tail'), (OGONEK, 'ogonek')]
    for chars, group in classes:
        lines.append(f'markClass [{names(chars)}] <anchor 0 0> @m_{group};')
    lines += ['feature ccmp {', 'lookup removeDot {', 'lookupflag UseMarkFilteringSet @Above;']
    for c, plain in {**PLAIN, 'і': PLAIN['i'], 'ј': PLAIN['j']}.items():
        lines.append(f"sub {name(c)}' @Above by {name(plain)};")
    lines += ['} removeDot;', '} ccmp;']

    # Convert a slash between digits before scanning left for the
    # numerator. Scan forwards again for the denominator.
    digits = '0123456789'
    numerators = names(i + '.numr' for i in digits)
    denominators = names(i + '.dnom' for i in digits)
    tabular = lines.index('feature tnum {')
    lines[tabular:tabular] = [
        f'@Digits = [{names(digits)}];',
        f'@Numer = [{numerators}];',
        f'@Denom = [{denominators}];',
        'feature frac {',
        "sub @Digits slash' @Digits by fraction.frac;",
        "rsub @Digits' fraction.frac by @Numer;",
        "rsub @Digits' @Numer by @Numer;",
        "sub fraction.frac @Digits' by @Denom;",
        "sub @Denom @Digits' by @Denom;",
        '} frac;',
    ]
    lines.append(groups(d.kern, d.pads, d.text, name))
    lines += ['feature mark {']
    for c in d.text:
        if not c[0].isalpha():
            continue
        gl = d.glyph(c)
        b = normalize('NFD', c[0])[0]
        x = under(d, c)
        w = d.raw[c]
        top, bottom = gl.yMax, gl.yMin
        if c in 'ƠơƯư':
            top = 706 if c.isupper() else 517
        elif c in 'Жж':      # the flat top of its middle stem lies right under the mark
            top += 24
        below = bottom if bottom < -30 else 0
        dotx, doty = x, below
        if b in 'ypq' and c[0] not in 'ỵ':
            doty = 0
            dotx = w * {'y': .76, 'p': .65, 'q': .33}[b] + 22*(b == 'y')
        ogonek = w * (.90 if b in 'AEIit' else .69)
        hornx, horny = d.horns.get(b, (w - d.v(100, 112), top - 78))
        dx = d.offset[c] + d.leading.get(c, 0)
        join, hook = joins(gl, dx, d.lean, x, ogonek)
        anchors = [('raise', center(d, c), top), ('horn', hornx, horny),
                   ('side', w - 53, top - 48), ('under', dotx, doty),
                   ('lower', x, below), ('tail', join, bottom), ('ogonek', hook, bottom)]
        row = [f'pos base {name(c)}']
        for group, a, y in anchors:
            px = round(dx + a + d.lean*(y - 256))
            row.append(f'<anchor {px} {y}> mark @m_{group}')
        lines.append(' '.join(row) + ';')
    lines += ['} mark;', 'feature mkmk {']
    for chars, lookup, targets in [(HIGH, 'Above', ['raise']),
                                    (BELOW, 'Below', ['under', 'lower', 'tail', 'ogonek'])]:
        lines += [f'lookup stack{lookup} {{', f'lookupflag UseMarkFilteringSet @{lookup};']
        for c in chars:
            gl = d.glyph(c)
            y = gl.yMax if chars == HIGH else gl.yMin
            point = f'<anchor {round(d.lean*y)} {y}>'
            row = ' '.join(f'{point} mark @m_{group}' for group in targets)
            lines.append(f'pos mark {name(c)} {row};')
        lines.append(f'}} stack{lookup};')
    lines.append('} mkmk;')
    return '\n'.join(lines)
