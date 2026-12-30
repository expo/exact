"""Light y-only fitting for small ppem. No x instructions, no advance changes."""
from array import array
from unicodedata import normalize
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program
import greek, cyrillic

# Added letters that stand between the same heights as one of the first.
LIKE = {**{c: normalize('NFD',b)[0] for c,b in {**greek.TWINS,**cyrillic.TWINS}.items()},
        **dict(zip('đħłŀþĳћђφф','dhllbihhdd')),
        **dict(zip('ɓƙɗɖһƒƴ','bkddhfy'))}
# These reach the ascender in one sweep and have nothing at the x-height.
SWEEP = 'βδζθλξðſ'
RAISED = 'ªº⁰¹²³⁴⁵⁶⁷⁸⁹ⁿ₀₁₂₃₄₅₆₇₈₉'
# These go on below the line without a foot, in the uprights too.
TAILED = 'ƒɣүұ'
# Letters that are told from another by their bar, and the heights between which it lies.
BARS = {'Ө': (290,430), 'Ғ': (290,430), 'ғ': (190,330), 'Ұ': (110,250), 'ұ': (-60,90)}


def program(code):
    pr=Program()
    pr.fromAssembly(code)
    return pr


def control(tt,bold,like=LIKE,tailed=''):
    """`like` says which letter each one is fitted as, `tailed` which go on below the line without a foot."""
    cut=20
    tt['gasp'].gaspRange={cut:15,65535:10}
    tt["prep"]=newTable("prep")
    tt["prep"].program=program([
        "PUSHB[] 64", "SCVTCI[]",       # one-pixel control value cut-in
        "PUSHW[] 511", "SCANCTRL[]",    # dropout control on monochrome displays
        "PUSHB[] 4", "SCANTYPE[]",
        "MPPEM[]", f"PUSHB[] {cut}", "GT[]",
        "IF[]","PUSHB[] 1 1","INSTCTRL[]","EIF[]"
    ])
    tt["cvt "]=newTable("cvt ")
    tt["cvt "].values=array('h',[0,547 if bold else 540,716,803,240 if bold else 255])
    tt["maxp"].maxStackElements=2
    tt["head"].flags |= 4
    for ch,n in tt.getBestCmap().items():
        letter,*marks=normalize('NFD',chr(ch))
        # A caron that became an apostrophe follows the stem beside it.
        fit(tt['glyf'][n],like.get(letter,letter),bold,bool(marks) and chr(ch) not in 'ďľť',
            tailed if letter not in TAILED else tailed+like.get(letter,letter))
    for d in '0123456789':
        if 'digit'+d+'.tab' in tt['glyf']:
            fit(tt['glyf']['digit'+d+'.tab'],d,bold)
    tt['maxp'].maxSizeOfInstructions=max(
        len(g.program.getBytecode()) for g in tt['glyf'].glyphs.values() if g.numberOfContours
    )


def fit(g,c,bold,marked=False,tailed=''):
    if not (c.isalpha() or c.isnumeric()) or c in RAISED:
        return
    ys=[y for _,y in g.coordinates]
    asm=['SVTCA[0]']
    used=set()
    def align(y,cv,lo,hi,accent=False):
        # The Regular is a blend, so a height may have moved by a unit.
        y=min(ys,key=lambda h: abs(h-y))
        # Snap one point, shift the other edge of the stroke by the same
        # amount. Intermediate points follow the curve with IUP.
        i=next((i for i,h in enumerate(ys) if h==y and g.flags[i]&1),None)
        if i is None:
            return
        asm.extend([f'PUSHB[] {i} {cv}','MIAP[1]'])
        used.add(i)
        # Move detached marks with the base to preserve the light between them.
        if accent:
            start=0
            for end in g.endPtsOfContours:
                if min(ys[start:end+1])>hi and start not in used:
                    asm.extend([f'PUSHB[] {start}','SHP[1]'])
                    used.add(start)
                start=end+1
        for j,h in enumerate(ys):
            if lo<=h<=hi and j not in used and g.flags[j]&1:
                asm.extend([f'PUSHB[] {j}','SHP[1]'])
                used.add(j)

    if c.isupper() or c.isnumeric():
        align(716 if 716 in ys else 728 if bold else 727,2,595,728,marked)
    else:
        top=547 if bold else 537
        curve=559 if bold else 547
        if c in 'bhkld':
            align(800,3,778,818,marked)
        if c=='ß':
            align(818 if bold else 812,3,664,818)
        if c=='f':
            align(818 if bold else 812,3,672,818)
        if c in 'eæœө':
            align(234 if bold else 252,4,228,316)
        if c in SWEEP:
            align(800 if c in 'ζξ' else 818 if bold else 812,3,740,818)
        elif c in 'ft':
            align(top,1,450,top)
        else:
            align(top if top in ys else curve,1,400 if bold else 430,curve,marked or c in 'ij')
    if c not in tailed:
        align(0 if 0 in ys else -12 if bold else -11,0,-12,120 if bold else 95)
    # A whole row of pixels for the bar.
    if c in BARS:
        low,high=BARS[c]
        bar=[]
        start=0
        for end in g.endPtsOfContours:
            for j in range(start,end+1):
                level=[k for k in (j-1 if j>start else end, j+1 if j<end else start) if ys[k]==ys[j]]
                if g.flags[j]&1 and low<=ys[j]<=high and any(g.flags[k]&1 for k in level) and j not in used:
                    bar.append(j)
            start=end+1
        first=min(bar,key=lambda j: ys[j])
        asm.append(f'PUSHB[] {first} MDAP[1]')
        asm.extend(f'PUSHB[] {j} SHP[1]' for j in bar if j!=first)
        used.update(bar)
    # Hold the return on g and j in place. The waist of the eight and
    # the inner crossbars must stay between the two fitted extremities.
    if c in 'gjB8RP4a' or c in tailed:
        for j,h in enumerate(ys):
            if (j not in used and g.flags[j]&1 and
                (h < 135 if c in 'gj' or c in tailed else 260 <= h <= 397)):
                asm.append(f'PUSHB[] {j} MDAP[0]')
    if used:
        g.program=program(asm+['IUP[0]'])

