"""Vertical grid fitting. No movement across the column, even at odd ppems.

Round the common writing lines and set stroke *depths* separately. On a
grayscale display a stem can be less than one pixel. The horizontal
centres that tend to blur across two rows get individual positions.
"""
from array import array
from unicodedata import normalize
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program


def levels(z,b):
    cap=round(.714*z)
    x=(z+1)//2
    depth=max(.795,z*.060) if not b else z*.084
    # Dot of the i, independent of its foot.
    dot=z*(.113+.019*b)
    # Give the eye and the return of the g their own clear rows.
    bottom=round(z*.19*2)/2
    lower=round(.17*z)
    light=depth*.925
    bar={6:3.28,7:3.50,8:4.32,9:4.55}[x]
    mid=.322*z
    centre=.5+int(mid)
    if b: centre=mid
    gap=z*(.104+.005*b)
    def snap(a):
        return .73*(.5+int(a))+.27*a if not b else a
    accent=x+max(1,z*.072)
    capital=min(cap+max(.94,z*.067),z*.813)
    return dict(accent=accent,accentIn=accent+z*.05,
                capital=capital,capitalIn=capital+z*.05,
                base=0, floor=depth, x=x, xIn=x-depth, cap=cap,
                capIn=cap-depth, dot=cap-dot, tail=-bottom, tailIn=-bottom+depth,
                head=lower, headIn=lower+light, headTop=x-light,
                loop=1, loopIn=1-light, loopBase=light-bottom,
                bar1=bar-.46*depth, bar2=bar+.46*depth,
                minus1=centre-depth/2,minus2=centre+depth/2,
                eq1=snap(mid-gap)-depth/2,eq2=snap(mid-gap)+depth/2,
                eq3=snap(mid+gap)-depth/2,eq4=snap(mid+gap)+depth/2,
                high=cap+1,highIn=cap+1-depth,low=-1,lowIn=depth-1)


def lines(b):
    """The design levels of the letters: height, label, and how near a point
    must be. Everything between them is interpolated by IUP."""
    h=83 if b else 60
    return dict(
        low=[(0,'base'),(-6,'base'),(h,'floor'),(h-6,'floor'),(h+2,'floor')],
        x=[(500,'x'),(506,'x'),(506-h,'xIn'),(500-h,'xIn')],
        cap=[(714,'cap'),(720,'cap'),(714-h,'capIn'),(720-h,'capIn')],
        tail=[(-198,'tail'),(-200,'tail'),(-200+h,'tailIn')])


def zones(c,b):
    """Which levels a character keeps, by the base letter of accented forms."""
    c='0' if c=='zero.dot' else normalize('NFD',c)[0]
    z=lines(b)
    h=83 if b else 60
    if c in '-+−÷':
        return [(322-h/2,'minus1'),(322+h/2,'minus2')]
    if c=='=':
        lo,hi=(176,385) if b else (188,396)
        return [(lo,'eq1'),(lo+h,'eq2'),(hi,'eq3'),(hi+h,'eq4')]
    if c in '[]{}()':
        e=76 if b else 56
        return [(786,'high'),(786-e,'highIn'),(-72,'low'),(-72+e,'lowIn')]
    if c in '.,;:…':
        return [(0,'base'),(500,'x'),(506,'x')]
    if c in '"\'':
        return [(500,'x'),(728,'cap')]
    if c=='g':
        return [(506,'x'),(501,'x'),(434 if b else 451,'headTop'),(176 if b else 171,'head'),(246 if b else 226,'headIn'),
                (75 if b else 72,'loop'),(-3 if b else 18,'loopIn'),(-200,'tail'),(-131 if b else -145,'loopBase')]
    if c in 'abcdefghijklmnopqrstuvwxyzøßµæœ':
        levels=list(z['low'])
        if c not in 'fhklbdißt' or c in 'hbdkit': levels+=z['x']
        if c in 'bdfhijklß': levels+=z['cap'][:2]
        if c in 'flß': levels+=z['cap'][2:]
        if c in 'ij': levels+=[(602-8*b,'dot'),(716+10*b,'cap')]
        if c in 'pqyjµ': levels+=z['tail'] if c in 'yj' else [(-192,'tail')]
        if c=='m': levels.append((424 if b else 446,'xIn'))
        if c=='e': levels+=[(205 if b else 221,'bar1'),(286 if b else 281,'bar2')]
        if c=='a': levels+=[(213 if b else 233,'bar1'),(298 if b else 290,'bar2')]
        return levels
    if c.isdigit() or c.isalpha() and c.isascii() or c in '?!&ØÆŒ':
        return z['low']+z['cap']
    return []


def near(y,levels):
    """The label of the closest level, if it is within two units."""
    if not levels: return None
    far,label=min((abs(y-a),i) for i,(a,_) in enumerate(levels))
    return levels[label][1] if far<=2 else None


def install(f, characters, bold):
    b=int(bold)
    keys=list(levels(14,b))
    f['cvt ']=newTable('cvt ')
    f['cvt '].values=array('h',[0]*len(keys))
    # Storage slot 0 controls the ppem range of the glyph instructions.
    pre=['SVTCA[0]','PUSHB[ ] 0 10','MPPEM[ ]','LT[ ]','MPPEM[ ]',
         'PUSHB[ ] 19','LT[ ]','AND[ ]','WS[ ]']
    for z in range(11,19):
        pre.extend(['MPPEM[ ]','PUSHB[ ] '+str(z),'EQ[ ]','IF[ ]'])
        for i,px in enumerate(levels(z,b).values()):
            pre.extend([f'PUSHW[ ] {i} {round(px*64)}','WCVTP[ ]'])
        pre.append('EIF[ ]')
    f['prep']=newTable('prep')
    program=Program()
    program.fromAssembly(pre)
    f['prep'].program=program
    maximum=0
    for c,n in characters.items():
        g=f['glyf'][n]
        positions=zones(c,b)
        if not positions or not g.numberOfContours: continue
        # Keep the accents clear of the fitted letter. Moving one
        # point on each accent contour translates the rest with it.
        ops=[]
        base=normalize('NFD',c)
        is_accented=len(c)==1 and len(base)>1 and base[1]!='\u0327'
        start=0
        for end in g.endPtsOfContours:
            points=[(i,g.coordinates[i][1]) for i in range(start,end+1) if g.flags[i]&1]
            start=end+1
            i,y=min(points,key=lambda pair: pair[1])
            if is_accented and y>(745 if c.isupper() else 540):
                label='capital' if c.isupper() else 'accent'
                if base[1]=='\u030a' and y in (608,816):
                    label+='In'
                ops.extend([f'PUSHB[ ] {i} {keys.index(label)}','MIAP[0]'])
            else:
                for i,y in points:
                    label=near(y,positions)
                    if label: ops.extend([f'PUSHB[ ] {i} {keys.index(label)}','MIAP[0]'])
        if not ops: continue
        g.program.fromAssembly(['PUSHB[ ] 0','RS[ ]','IF[ ]','SVTCA[0]',
                                *ops,'IUP[0]','EIF[ ]'])
        maximum=max(maximum,len(g.program.getBytecode()))
    f['maxp'].maxStorage=1
    f['maxp'].maxSizeOfInstructions=maximum
    f['maxp'].maxStackElements=8
    f['head'].flags|=4
    f['gasp'].gaspRange={10:10,18:15,65535:10}
