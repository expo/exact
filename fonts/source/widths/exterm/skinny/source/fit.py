"""Light Y instructions. Keep the fractional advance and natural X positions."""
import array
import unicodedata
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

def program(source):
    p=Program()
    p.fromAssembly(source)
    return p

def zones(size, bold):
    # 26.6 pixel values. Share the basic heights in both weights.
    cap=round(size*.714)*64
    x=((size+1)//2)*64
    if size==19: x=9*64
    desc=-round(.205*size*2)*32
    bar=max(52,round(size*64*(.083 if bold else .06)))
    dot=round(max(1.36,size*(.133 if bold else .114))*64)
    def beam(at):
        center=round(at*size-.5)*64+32
        return center-bar//2,center+bar//2
    bottom,upper=beam(.215),beam(.429)
    # Keep a full row open beneath the dot even at 13 ppem.
    dot_top=cap+20 if cap-x==128 else cap
    dot_bottom=max(x+64,dot_top-dot)
    wm=round(.30*size)*64
    wm_cap=round(.345*size)*64
    m_leg=round(.1*size*2)*32
    transom=beam(.252)
    # g: the foot of its head keeps to one row, about midway between
    # the x-height and the top of the loop. White on both sides of it.
    center=round(.43*x/64-.5)*64+32
    # Four strokes share this letter: in Bold none is over a pixel
    # until there is a second one to give.
    thin=min(bar,64) if size<17 else bar
    head=[center-thin//2,center+thin//2]
    # Its loop ends on a full row, to stay open and clear.
    loop=-max(2,round(.214*size+.15))*64
    return [0,bar,x,x-bar,cap,cap-bar,desc,desc+bar,dot_bottom,dot,x-dot,
            -64,-64+bar,cap+64,cap+64-bar,*transom,*bottom,*upper,
            dot_top,wm,wm_cap,m_leg,*beam(.322),*beam(.398),*head,64,64-thin,loop,loop+thin]

def install(font, chars, bold):
    # CVT numbers for extrema and the two sides of horizontal strokes
    out=['SVTCA[0]','PUSHB[ ] 0 9 MPPEM[ ] LT[ ] MPPEM[ ] PUSHB[ ] 20 LT[ ] AND[ ] WS[ ]']
    for size in range(10,20):
        out.append(f'MPPEM[ ] PUSHB[ ] {size} EQ[ ] IF[ ]')
        for k,y in enumerate(zones(size, bold)):
            out.append(f'PUSHW[ ] {k} {y} WCVTP[ ]')
        out.append('EIF[ ]')
    font['cvt ']=newTable('cvt ')
    font['cvt '].values=array.array('h',[0]*len(zones(14, bold)))
    font['prep']=newTable('prep')
    font['prep'].program=program(out)
    font['maxp'].maxStorage=1
    font['maxp'].maxStackElements=16
    font['maxp'].maxZones=1
    font['gasp'].gaspRange={9:10,19:15,65535:10}
    lengths=[]
    for name,c in chars.items():
        base=unicodedata.normalize('NFD',c)[0]
        g=font['glyf'][name]
        if not g.numberOfContours: continue
        h=80 if bold else 58
        zones_by_y={}
        ys={y for x,y in g.coordinates}
        def add(slot,*ys):
            for y in ys: zones_by_y[y]=slot
        def band(slot,low,high):
            add(slot,*(y for y in ys if low<=y<=high))
        # The far side of a stroke may be a little thinner than h.
        if base.isalnum() or base in "&!?,.;:'|":
            band(0,-6,0)
            band(1,h-24,h)
            band(4,714,725)
            band(5,714-h,732-h)
            band(6,-205,-200)
            band(7,h-205,h-200)
        if base.islower() or base in ',.;:':
            band(2,500,506)
            band(3,500-h,524-h)
        if base=='g':
            add(29,*((186,) if bold else (190,)))
            add(30,*((254,) if bold else (240,)))
            add(31,*((66,) if bold else (62,)))
            add(32,*((2,) if bold else (13,)))
            band(33,-216,-214)
            band(34,-165,-152)
        if base in 'ij' and c==base:
            add(8,595 if bold else 605)
            add(21,723 if bold else 713)
        if base in 'wW':
            add(22,298)
            add(23,343)
        if base=='m':
            add(24,104,86)
            add(3,450,429)
        if base in '.,;:!?':
            add(9,118,120,138,141)
            add(10,382,362)
        if base in '[](){}|':
            add(11,-72)
            add(13,786)
            if base in '[]{}':
                z=(72 if bold else 53) if base in '{}' else h
                add(12,z-72)
                add(14,786-z)
        if base in 'ea':
            add(15,212,225,220,230)
            add(16,294,286,281,287)
        if base in '-+÷−–—':
            add(25,322-h//2)
            add(26,322+h//2)
        if base=='f':
            add(27,433-h)
            add(28,433)
        if base in '=≠':
            for i,y in enumerate((215-h//2,215+h//2,429-h//2,429+h//2)): add(17+i,y)
        ops=[]
        first=0
        rest,anchor=[],None
        for n,last in enumerate(g.endPtsOfContours):
            low=min(g.coordinates[k][1] for k in range(first,last+1))
            if base!=c and low>(730 if c.isupper() else 540): rest.append(n)
            else:
                for k in range(first,last+1):
                    y=g.coordinates[k][1]
                    if y not in zones_by_y or not g.flags[k]&1: continue
                    before=g.coordinates[k-1 if k>first else last][1]
                    after=g.coordinates[k+1 if k<last else first][1]
                    if (before-y)*(after-y)<0: continue
                    ops.append(f'PUSHB[ ] {k} {zones_by_y[y]} MIAP[0]')
                    if zones_by_y[y]==(4 if c.isupper() else 2): anchor=k
            first=last+1
        # Accents rise and fall with the letter below them.
        if rest and anchor is not None:
            ops.append(f'PUSHB[ ] {anchor} SRP2[ ]')
            ops.extend(f'PUSHB[ ] {n} SHC[0]' for n in rest)
        if ops:
            g.program=program(['PUSHB[ ] 0 RS[ ] IF[ ] SVTCA[0]',*ops,'IUP[0] EIF[ ]'])
            lengths.append(len(g.program.getBytecode()))
    font['maxp'].maxSizeOfInstructions=max(lengths)
