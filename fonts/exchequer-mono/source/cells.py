"""A common grid for Braille, sextants and status-line separators."""
import unicodedata

from draw import cut, join, mirror, move, outline, oval, poly, rect
from boxes import TOP, BOT


def braille(g):
    # The pitch of two dots across is 303. Four down is within half a
    # unit of that, including the interval between successive lines.
    dot = chr(0x2801)
    g[chr(0x2800)] = None
    g[dot] = oval(149, 809, 92)
    for bits in range(2, 256):
        c = chr(0x2800 + bits)
        left, right = bits & 0x47, bits & 0xb8
        if right:
            column = (right & 0x38) >> 3 | (right & 0x80) >> 1
            parts = [chr(0x2800 + left)] if left else []
            parts.append((chr(0x2800 + column), 303, 0))
        else:
            parts = [(dot, 0, y) for mask, y in
                     ((1, 0), (2, -303), (4, -605), (64, -908)) if left & mask]
        g.compose(c, *parts)


def sextants(g):
    edges = [round(TOP - i * (TOP-BOT) / 3) for i in range(4)]
    for cp in range(0x1fb00, 0x1fb3c):
        parts = []
        for digit in unicodedata.name(chr(cp)).split('-')[1]:
            row, column = divmod(int(digit)-1, 2)
            x = 303*column - 3
            parts.append(rect(x, edges[row+1], x+303, edges[row]))
        g[chr(cp)] = join(*parts)


def status(g):
    middle = (TOP+BOT)//2
    solid = poly(-3, TOP, 603, middle, -3, BOT)
    edge = poly(-3, TOP, 101, TOP, 603, middle, 101, BOT, -3, BOT, 499, middle)
    for i, path in enumerate((solid, edge, mirror(solid), mirror(edge))):
        g[chr(0xe0b0+i)] = path

    w = g.w
    s, t = w(80, 108), w(71, 94)
    r = w(104, 114)
    ring = cut(oval(0, 0, r), oval(0, 0, r-w(60, 78)))
    g['\ue0a0'] = join(move(ring, 166, 59), move(ring, 166, 651), move(ring, 444, 558),
                       rect(166-s/2, 144, 166+s/2, 564),
                       outline(f"""
                           M170 211 L170 {211+t} C344 {211+t} {444-s/2} 342 {444-s/2} 473
                           L{444+s/2} 473 C{444+s/2} 290 370 211 170 211 Z"""))
    g['\ue0a1'] = join(poly(68, 722, 68+s, 722, 68+s, 349+t, 320, 349+t, 320, 349, 68, 349),
                       poly(*w((243, 0, 243, 383, 321, 383, 467, 116, 467, 383, 537, 383,
                                537, 0, 459, 0, 313, 266, 313, 0),
                               (218, 0, 218, 390, 321, 390, 456, 149, 456, 390, 548, 390,
                                548, 0, 446, 0, 311, 241, 311, 0))))
    lock = outline(w("""
        M137 384 L137 541 C137 666 201 735 300 735
        C399 735 463 666 463 541 L463 384 L384 384 L384 536
        C384 614 355 660 300 660 C245 660 216 614 216 536 L216 384 Z""", """
        M119 384 L119 541 C119 666 189 736 300 736
        C411 736 481 666 481 541 L481 384 L372 384 L372 536
        C372 604 349 638 300 638 C251 638 228 604 228 536 L228 384 Z"""))
    width = w(40, 48)
    hole = join(oval(300, 268, w(74, 86)), rect(300-width, 97, 300+width, 236))
    g['\ue0a2'] = cut(join(lock, rect(w(76, 52), 0, w(524, 548), 428)), hole)


def draw(g):
    braille(g)
    sextants(g)
    status(g)


def fit_edges(g):
    """Round the line height once so two runs of sextants share an edge."""
    from array import array
    from fontTools.ttLib import newTable
    from fontTools.ttLib.tables.ttProgram import Program

    font = g.font
    cvt = font['cvt '] = newTable('cvt ')
    cvt.values = array('h', (TOP, TOP-BOT))
    maxp = font['maxp']
    maxp.maxStackElements = 8
    for cp in (*range(0xe0b0, 0xe0b4), *range(0x1fb00, 0x1fb3c)):
        glyph = font['glyf'][g.names[chr(cp)]]
        program = ['SVTCA[0]']
        for i, (x, y) in enumerate(glyph.coordinates):
            if y == BOT:
                program.append(f'PUSH[] {i} 0 RCVT[] ROUND[00] PUSH[] 1 RCVT[] ROUND[00] SUB[] SCFS[]')
            elif y != (TOP+BOT)//2:
                program.append(f'PUSH[] {i} MDAP[1]')
        program.append('SVTCA[1]')
        for i, (x, y) in enumerate(glyph.coordinates):
            if x in (0, 303, 606):
                program.append(f'PUSH[] {i} MDAP[1]')
        glyph.program = Program()
        glyph.program.fromAssembly(program)
        length = len(glyph.program.getBytecode())
        maxp.maxSizeOfInstructions = max(maxp.maxSizeOfInstructions, length)
