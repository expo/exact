"""The family's box junctions on an exact grid, plus stand-alone terminal marks."""
from array import array
from math import hypot

from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

from boxes import Boxes, MARKS, TOP, BOT, rect, poly
from letters import G
from pen import assemble, from_path
from signs import MID

WIDTH = 500


class Grid(Boxes):
    # Keep these the same across weights. A row may alternate between faces.
    W, cx, cy = WIDTH, WIDTH // 2, MID
    t = {'L': 66, 'H': 138, 'D': 56}
    gap = 76

    def __init__(self, bold):
        self.xh = 552 if bold else 548
        self.bar = 97 if bold else 76

    def dashes(self, pen, n, w, flat):
        # Centre a dash over each cell boundary, including the line ends.
        r = self.t[w] // 2
        lo, hi = (0, WIDTH) if flat else (BOT, TOP)
        step = (hi-lo)/n
        half = step * (.33 if n > 2 else .36)
        for i in range(n+1):
            c = lo + i*step
            a, b = max(lo, round(c-half)), min(hi, round(c+half))
            if flat:
                rect(pen, a, MID-r, b, MID+r)
            else:
                rect(pen, self.cx-r, a, self.cx+r, b)

    def diagonal(self, pen, up):
        # Clip the slopes geometrically at all four edges. Both arms of the
        # cross must wind alike so the junction remains solid.
        height = TOP-BOT
        dx = self.t['L'] / 2 * hypot(WIDTH, height) / height
        dy = dx*height/WIDTH
        points = [(0, BOT), (0, BOT+dy), (WIDTH-dx, TOP),
                  (WIDTH, TOP), (WIDTH, TOP-dy), (dx, BOT)]
        if not up:
            points = [(WIDTH-x, y) for x, y in reversed(points)]
        poly(pen, *points)

    def draw(self, ch):
        # Remove the overshoot the wide family adds to horizontal and vertical
        # ends. The turns, quadrant divisions and double-line gaps stay put.
        path = from_path(self.glyph(ord(ch)))
        return path.map(lambda x, y: (max(0, min(WIDTH, x)), max(BOT, min(TOP, y))))


def shades(pairs):
    """Quarter cells of the family's 4 by 8 screen, exact at the outer edges."""
    width, height = WIDTH//2, (TOP-BOT)//2

    def column(name, w, intervals):
        def draw():
            pen = TTGlyphPen(None)
            for bottom, top in intervals:
                rect(pen, 0, bottom, w, top)
            return pen.glyph()
        pairs[name] = draw(), draw()

    def repeat(name):
        return assemble(pairs, *((name, x, y) for x in (0, width) for y in (BOT, BOT+height)))

    # Split the outer dots over the edges. Offset their centres from the
    # grid so the dots don't blur into horizontal stripes at 16 px.
    phase = 20
    strips = [(0, 31+phase), (94+phase, 63), (219+phase, 62),
              (344+phase, 63), (469+phase, 31-phase)]
    step = (TOP-BOT)/8
    # At 13 px the fitted line has 16 rows. Keep the dot centres off
    # the pixel boundaries there as well.
    runs = [(max(0, round((j-.25)*step)+24), min(TOP-BOT, round((j+.25)*step)+24))
            for j in range(9)]
    columns = []
    for side, rows in [('low', runs[:4]), ('high', runs[4:])]:
        y = rows[0][0]
        for w in sorted({w for x, w in strips}):
            column('ltshade.'+side+str(w), w, [(a-y, b-y) for a, b in rows])
        row = 'ltshade.'+side
        pairs[row] = assemble(pairs, *((row+str(w), x, 0) for x, w in strips))
        columns.append((row, 0, BOT+y))
    pairs['ltshade'] = assemble(pairs, *columns)

    # Corner contacts in the checkerboard are separate, simple paths.
    y = [round(i*height/8) for i in range(9)]
    for offset in (0, 1):
        for w in (62, 63):
            column(f'shade.{offset}.{w}', w, [(y[i], y[i+1]) for i in range(offset, 8, 2)])
    pairs['shade.tile'] = assemble(pairs, ('shade.0.62', 0, 0), ('shade.1.63', 62, 0),
                                   ('shade.0.63', 125, 0), ('shade.1.62', 188, 0))
    pairs['shade'] = repeat('shade.tile')

    # A reflected column winds counterclockwise and forms four counters
    # in the full-cell block. Nothing touches the boundary of the block.
    def perforated():
        pen = TTGlyphPen(pairs)
        pen.addComponent('block', (1, 0, 0, 1, 0, 0))
        for offset in (0, width):
            pen.addComponent('dkshade.tile', (-1, 0, 0, 1, offset+width, BOT+38))
            pen.addComponent('dkshade.tile', (-1, 0, 0, 1, offset+width, BOT+height+38))
        return pen.glyph(componentFlags=0)

    pairs['dkshade.tile'] = assemble(pairs, ('shade.0.62', 31+phase, 0), ('shade.0.63', 156+phase, 0))
    pairs['dkshade'] = perforated(), perforated()


def fit_edges(font, cmap):
    """Fit shared edges to the pixel grid when the renderer supports hinting."""
    font['cvt '] = newTable('cvt ')
    font['cvt '].values = array('h', [TOP, TOP - BOT])
    glyf = font['glyf']
    maxp = font['maxp']
    maxp.maxStackElements = 32
    for cp in [0x23bf, *range(0x2500, 0x25a0),
               *range(0xe0b0, 0xe0b4), *range(0x1fb00, 0x1fb3c)]:
        glyph = glyf[cmap[cp]]
        points, _, _ = glyph.getCoordinates(glyf)
        uniform = chr(cp) in '░▒▓╱╲╳┄┅┆┇┈┉┊┋╌╍╎╏'
        program = []
        for axis, low, high in ((1, BOT, TOP), (0, 0, WIDTH)):
            start = [i for i, pt in enumerate(points) if pt[axis] == low]
            end = [i for i, pt in enumerate(points) if pt[axis] == high]
            # Shared interior cuts of sextants need the same treatment as
            # their outside edges, even when only the middle band is filled.
            if 0x1fb00 <= cp < 0x1fb3c:
                end = [i for i, pt in enumerate(points) if pt[axis] != low]
            if not end and not (axis and start):
                continue
            program.append(f'SVTCA[{1-axis}]')
            spread = uniform and bool(start) and bool(end)
            for i in end[:1] if spread else end:
                program.append(f'PUSH[] {i} MDAP[1]')
            if axis:
                # Round the full line height once. Independently rounding
                # the ascent and descent can leave a one-pixel seam.
                for i in start[:1] if spread else start:
                    program.append(f'PUSH[] {i} 0 RCVT[] ROUND[00] '
                                   'PUSH[] 1 RCVT[] ROUND[00] SUB[] SCFS[]')
            if spread:
                # Distribute the dots, dashes and slopes over the fitted cell.
                program.append(f'PUSH[] {start[0]} SRP1[] PUSH[] {end[0]} SRP2[]')
                other = [i for i in range(len(points)) if i not in (start[0], end[0])]
                for k in range(0, len(other), 30):
                    group = other[k:k+30]
                    ids = ' '.join(map(str, group))
                    program.append(f'PUSH[] {ids} {len(group)} SLOOP[] IP[]')
        if program:
            glyph.program = Program()
            glyph.program.fromAssembly(program)
            length = len(glyph.program.getBytecode())
            maxp.maxSizeOfInstructions = max(maxp.maxSizeOfInstructions, length)


grids = Grid(False), Grid(True)
for code in range(0x2500, 0x25a0):
    if code not in (0x2591, 0x2592, 0x2593):
        G[chr(code)] = lambda p, c=chr(code): grids[0].draw(c)
for mark in MARKS:
    G[mark] = lambda p, c=mark: grids[p.bold].draw(c)
