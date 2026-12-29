"""Build Explain Sans: python3 build.py replaces the fonts in ../explain-sans.

`regular` and `bold` are drawn, and so are `italic` and `bold_italic`. The other weights are
blended from each pair. Each pair also makes one variable font, which holds all its weights."""
import math
import sys
from copy import deepcopy
from datetime import datetime, timezone
from importlib import import_module
from pathlib import Path

from fontTools.cu2qu.cu2qu import curve_to_quadratic
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.misc.bezierTools import splitCubicAtT, solveQuadratic
from fontTools.misc.timeTools import timestampSinceEpoch
from fontTools.otlLib.optimize.gpos import COMPRESSION_LEVEL
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables.otBase import USE_HARFBUZZ_REPACKER
from fontTools.ttLib.tables.ttProgram import Program
from fontTools.ttLib import TTFont, newTable

import anchors
import small
from compose import parts, references, released
from drawing import art, blend, box, cut, name, put, record, replay
from kerning import grouped, kern, rules
from variable import combine, quadratics
from wide import wide

OUT = Path(__file__).resolve().parent.parent
LICENSE = dict(
    copyright='Copyright 2026 The Explain Sans Project Authors (https://github.com/expo/exact)',
    licenseDescription='This Font Software is licensed under the SIL Open Font License, '
                       'Version 1.1. This license is available with a FAQ at: '
                       'https://openfontlicense.org',
    licenseInfoURL='https://openfontlicense.org',
)
WEIGHTS = {'Regular': 400, 'Medium': 500, 'SemiBold': 600, 'Bold': 700}
# The italics lean one unit across for SLOPE up, about a line that is upright at half the x-height.
SLOPE = 6
# Bold goes this far along the way from the `regular` drawing to the `bold` one, so that a
# bold word stands out in text of 15 pixels.
REACH = 1.3


def turns(curve):
    """Where a cubic has an interior x or y turning point."""
    times = set()
    for a, b, c, d in zip(*curve):
        for t in solveQuadratic(-a+3*b-3*c+d, 2*(a-2*b+c), b-a):
            if .00001 < t < .99999:
                times.add(t)
    return sorted(times)


def extrema(curve):
    """Split a cubic at its turning points before fitting quadratics."""
    times = turns(curve)
    return splitCubicAtT(*curve, *times) if times else [curve]


def rounded(xy):
    return tuple(round(z) for z in xy)


def to_tt(drawing):
    pen = TTGlyphPen(None)
    for op, pts in drawing.segments:
        if op == 'moveTo':
            pen.moveTo(rounded(pts[0]))
        elif op == 'lineTo':
            if rounded(pts[0]) != rounded(last):
                pen.lineTo(rounded(pts[0]))
        elif op == 'curveTo':
            for cubic in extrema((last, *pts)):
                chain = curve_to_quadratic(cubic, .53)
                if rounded(chain[0]) != rounded(chain[-1]):
                    pen.qCurveTo(*map(rounded, chain[1:]))
        elif op == 'qCurveTo':
            pen.qCurveTo(*map(rounded, pts))
        elif op == 'closePath':
            pen.closePath()
        else:
            raise ValueError(op)
        if pts:
            last = pts[-1]
    return pen.glyph()


def layout(pairs):
    digits = [name(c) for c in '0123456789']
    tabular = [g + '.tab' for g in digits]
    return f"""
        languagesystem DFLT dflt;
        languagesystem latn dflt;
        @Proportional = [{' '.join(digits)}];
        @Tabular = [{' '.join(tabular)}];
        @Figures = [@Proportional @Tabular];
        feature tnum {{
            sub @Proportional by @Tabular;
        }} tnum;
        feature calt {{
            sub @Figures colon' @Figures by colon.time;
        }} calt;
        {anchors.features()}
        {small.features()}
        {kerning(pairs)}
    """


def draw(master):
    for part in ('lower', 'upper', 'figures', 'marks', 'latin', 'symbols'):
        getattr(import_module(f'{master}.{part}'), part)()
    wide(*{'regular': (0, 0), 'bold': (1, 0), 'italic': (0, 1 / 6), 'bold_italic': (1.3, 1 / 6)}[master])


def regular():
    put('.notdef', 560, cut(box(70,0,490,716), box(138,68,422,648)))
    put(' ', 260)
    put('\u00a0', 260)
    draw('regular')


def bold():
    put('.notdef', 580, cut(box(60,0,520,716), box(164,104,416,612)))
    put(' ', 256)
    put('\u00a0', 256)
    draw('bold')


def italic():
    put('.notdef', 560, cut(box(70,0,490,716), box(138,68,422,648)))
    put(' ', 260)
    put('\u00a0', 260)
    draw('italic')


def bold_italic():
    put('.notdef', 586, cut(box(57,0,529,716), box(172,115,414,601)))
    put(' ', 255)
    put('\u00a0', 255)
    draw('bold_italic')


def read(master):
    """The numbers of a master: its drawing calls, kerning, and font-wide measures."""
    with record() as calls:
        master()
        pairs = kern(import_module(f'{master.__name__}.spacing').pairs)
    measures = {
        'regular': dict(x_height=530, strike=(65, 288), underline=(-118, 62)),
        'bold': dict(x_height=540, strike=(100, 310), underline=(-120, 96)),
        'italic': dict(x_height=530, strike=(65, 288), underline=(-118, 62)),
        'bold_italic': dict(x_height=543, strike=(110, 317), underline=(-121, 106)),
    }[master.__name__]
    return calls, pairs, measures


def between(a, b, t):
    """The numbers a fraction t of the way from master a to master b."""
    if len(a[0]) != len(b[0]):
        raise ValueError(f'{len(a[0])} drawing calls in one master and {len(b[0])} in the other')
    calls = [blend(x, y, t) for x, y in zip(a[0], b[0])]
    pairs = [(first, second, round(blend(x, y, t))) for first, second, x, y in grouped(a[1], b[1])]
    return calls, pairs, {k: blend(a[2][k], b[2][k], t) for k in a[2]}


def kerning(pairs):
    return '\n'.join(['feature kern {', 'lookupflag IgnoreMarks;', rules(pairs), '} kern;'])


def family_names(style):
    """Older menus hold only Regular, Italic, Bold and Bold Italic in a family, so the other
    weights form families of their own there."""
    if style in ('Regular', 'Italic', 'Bold', 'Bold Italic'):
        return dict(familyName='Explain Sans', styleName=style)
    weight, _, slope = style.partition(' ')
    return dict(familyName=f'Explain Sans {weight}', styleName=slope or 'Regular',
                typographicFamily='Explain Sans', typographicSubfamily=style)


def build(style, numbers, weight, master, glyphs=None, additions=None):
    """One font. `glyphs` holds its outlines if they were made to vary with another weight."""
    varies = glyphs is not None
    calls, pairs, measures = numbers
    with replay(calls):
        master()
    leans = master is italic
    lean = lambda y: round((y - measures['x_height'] / 2) / SLOPE) if leans else 0
    file_name = f'ExplainSans-{style.replace(" ", "")}'

    fb = FontBuilder(1000, isTTF=True)
    metrics = {name(c): w for c, (w, _) in art.items()}
    if not varies:
        glyphs = {name(c): to_tt(g) for c, (_, g) in art.items() if c not in parts}
    composites = references()
    if additions:
        simple, aliases = additions
        glyphs.update(simple)
        for source, alternate in aliases.items():
            metrics[alternate] = metrics[source]
        for glyph in composites.values():
            for part in glyph.components:
                part.glyphName = aliases.get(part.glyphName, part.glyphName)
    glyphs = {**glyphs, **composites}
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap({ord(c): name(c) for c in art if len(c) == 1})
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({n: (w, getattr(glyphs[n], 'xMin', 0)) for n, w in metrics.items()})
    fb.setupHorizontalHeader(ascent=960, descent=-250, lineGap=0, caretSlopeRise=SLOPE if leans else 1,
                             caretSlopeRun=int(leans), caretOffset=lean(0))
    fb.setupNameTable(dict(
        **LICENSE, **family_names(style),
        fullName=f'Explain Sans {style}', psName=file_name,
        uniqueFontIdentifier=f'1.000;NONE;{file_name}', version='Version 1.000'
    ))
    fb.setupOS2(
        version=4, fsType=0, achVendID='NONE',
        fsSelection=0x80 | leans | 0x20 * (weight == 700) | 0x40 * (style == 'Regular'),
        usWeightClass=weight, usWidthClass=5, sxHeight=round(measures['x_height']), sCapHeight=716,
        sTypoAscender=960, sTypoDescender=-250, sTypoLineGap=0,
        usWinAscent=960, usWinDescent=250, usMaxContext=3,
        yStrikeoutSize=round(measures['strike'][0]), yStrikeoutPosition=round(measures['strike'][1]),
        ySubscriptXSize=650, ySubscriptYSize=650, ySubscriptYOffset=130,
        ySuperscriptXSize=650, ySuperscriptYSize=650, ySuperscriptYOffset=345,
        ySubscriptXOffset=lean(130) if leans else 0, ySuperscriptXOffset=lean(612) if leans else 0,
        ulCodePageRange1=1
    )
    fb.setupPost(italicAngle=-round(math.degrees(math.atan(1 / SLOPE)), 2) if leans else 0,
                 underlinePosition=round(measures['underline'][0]), underlineThickness=round(measures['underline'][1]))
    fb.setupMaxp()
    fb.font['head'].macStyle = (weight == 700) | 2 * leans
    fb.font['gasp'] = newTable('gasp')
    fb.font['gasp'].gaspRange = {65535: 10}
    # FreeType replaces the spacing of small text with its own automatic hinting
    # unless a font has a control program longer than 7 bytes. This one does nothing.
    fb.font['prep'] = newTable('prep')
    fb.font['prep'].program = Program()
    fb.font['prep'].program.fromBytecode(bytes([0xB0, 0, 0x21] * 6))
    # `combine` packs the kerning classes of a variable font.
    fb.font.cfg[COMPRESSION_LEVEL] = 0 if varies else 9
    # A pair without kerning is left out, except where it has some at another weight of the font.
    addOpenTypeFeaturesFromString(fb.font, layout([pair for pair in pairs if pair[-1] or varies]))

    # Builds of a version are identical: they use the release date, and pack tables the same
    # way whether or not HarfBuzz is installed.
    fb.font.cfg[USE_HARFBUZZ_REPACKER] = False
    fb.font.recalcTimestamp = False
    stamp = timestampSinceEpoch(datetime(2026, 12, 27, tzinfo=timezone.utc).timestamp())
    fb.font['head'].created = fb.font['head'].modified = stamp
    return fb.font


def write(font, stem):
    ttf = OUT / f'explain-sans/ExplainSans-{stem}.ttf'
    font.save(ttf)
    print(f'{ttf.name}  {ttf.stat().st_size:,} bytes')


def outlines(numbers, master):
    with replay(numbers[0]):
        master()
    return {c: g for c, (_, g) in art.items() if c not in parts}


def static_additions(alike, aliases, t):
    """Use the same points for the additions as in the variable font.

    The released static outlines were fitted separately in each style. When
    a composite needs a paired version of one, keep it as a private component.
    """
    original = {name(c) for c in released}
    simple = {}
    for n, (light, bold) in alike.items():
        if n in original and n not in aliases:
            continue
        g = deepcopy(light)
        if g.numberOfContours:
            assert g.endPtsOfContours == bold.endPtsOfContours and g.flags == bold.flags, n
            for i, (a, b) in enumerate(zip(light.coordinates, bold.coordinates)):
                g.coordinates[i] = rounded(blend(a, b, t))
        simple[aliases.get(n, n)] = g
    return simple, aliases


def write_family(light, bold, reach, master):
    """Every weight as a font of its own, then all of them as one variable font."""
    slope = ' Italic' if master is italic else ''
    styles = {(word + slope).removeprefix('Regular ').strip(): weight for word, weight in WEIGHTS.items()}
    numbers = {weight: between(light, bold, reach * (weight - 400) / 300) for weight in styles.values()}
    ends = min(styles, key=styles.get), max(styles, key=styles.get)
    a, b = (outlines(numbers[styles[style]], master) for style in ends)
    alike = {name(c): quadratics(c, a[c], b[c], turns) for c in a}
    bases = {part for placed in parts.values() for part, _, _ in placed if part in released}
    aliases = {name(c): name(c) + '.paired' for c in sorted(bases)}
    for style, weight in styles.items():
        additions = static_additions(alike, aliases, (weight - 400) / 300)
        write(build(style, numbers[weight], weight, master, additions=additions), style.replace(' ', ''))

    fonts = [build(style, numbers[styles[style]], styles[style], master, {n: pair[i] for n, pair in alike.items()})
             for i, style in enumerate(ends)]
    write(combine(*fonts, styles, master is italic), 'Variable' + slope.strip())


def main():
    write_family(read(regular), read(bold), REACH, regular)
    write_family(read(italic), read(bold_italic), 1, italic)


if __name__ == '__main__':
    main()
