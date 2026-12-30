"""Light vertical grid fitting for low-resolution terminals.

Y only. Give related strokes the same position in both designs. The
instructions use just the landmarks on the outline and interpolate the
rest. Nothing moves above 18 ppem, in x, or at either advance point.
"""
from array import array
from math import floor
import unicodedata
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

SIZES = range(11,19)

def fit(size, bold):
    """Design positions (in old pixels) and corresponding heights in pixels."""
    k = size/14
    cap = floor(10*k+.5)
    low = floor(7*k+.5)
    desc = -floor(3*k+.5)
    h = 1.36 if bold else .97
    rule = max(1.19,1.34*k) if bold else max(.93,.97*k)
    inside = max(1.055,1.2*k) if bold else max(.9,.92*k)
    def centered(y, fraction=.82):
        a = y*k
        return a + fraction*(floor(a)+.5-a)

    dot = 1.96 if bold else 1.62
    rise = 9.26 if bold else 9.36
    dot_top = max(cap,low+1+dot*k)
    mark = 2.25 if bold else 1.85
    middle = 3.43 if bold else 3.55
    mid = low/2 if low%2 else low/2+.35
    # Isolated accents move with their letter. At the awkward sizes
    # (e.g. 12 for capitals, 13 for lowercase) reserve a row of air.
    halo = .979 if bold else .799
    lo_mark = max(low+.97,8*k)
    hi_mark = max(cap+.94,10.9*k)
    common = {
        'lo_accent':(8,lo_mark), 'lo_inside':(8+halo,lo_mark+halo*k),
        'hi_accent':(10.9,hi_mark),
        'base':(0,0), 'bottom':(h,rule),
        'cap':(10,cap), 'top':(10-h,cap-rule),
        'lower':(7,low), 'shoulder':(7-h,low-rule),
        'tail':(-3,desc), 'turn':(-3+h,desc+rule),
        'dot':(rise+dot/2,dot_top), 'dotfoot':(rise-dot/2,dot_top-dot*k),
        'bar0':(middle-(.6 if bold else .46),mid-inside/2),
        'bar1':(middle+(.6 if bold else .46),mid+inside/2),
        'punct':(mark,mark*k),
        'colon0':(6-mark/2,low-mark*k), 'colon1':(6+mark/2,low),
        'bracket':(11,cap+1), 'bracketin':(11-h,cap+1-rule),
        'bracketfoot':(-1,-1), 'bracketup':(-1+h,-1+rule)
    }
    # g, m and w have lighter level strokes than the rest. The white
    # between the bowls of g is one clear row for as long as it can be.
    gh, gtop, gbot = (1.1,1.,2.27) if bold else (.87,.94,2.14)
    light = max(1.03,1.13*k) if bold else .9*rule
    waist = 2 if size<16+(not bold) else 3
    common.update({
        'g_shoulder':(7.07-gh,low-light), 'g_turn':(-3.07+gh,desc+light),
        'g_waist0':(gbot,waist), 'g_waist1':(gbot+gh,waist+light),
        'g_low0':(gtop-gh,0), 'g_low1':(gtop,light),
        'm_shoulder':(7.07-(1.13 if bold else .86),low-light),
        'w_bottom':(1.12 if bold else .81,light)
    })
    for zone,y in [('plus',4.53),('equal',2.53),('high',5.53),('four',3.5)]:
        center = centered(y)
        common[zone+'0'] = (y-h/2,center-rule/2)
        common[zone+'1'] = (y+h/2,center+rule/2)
    # Keep two clear slots in each hash mark even when the crossbars
    # would otherwise fall exactly between rows.
    h = 1.07 if bold else .785
    for k0,y in [('hashbottom',3.49),('hashtop',6.55)]:
        center = centered(y,.68)
        common[k0+'0'] = (y-h/2,center-h*k/2)
        common[k0+'1'] = (y+h/2,center+h*k/2)
    return common


def hints(font,cmap,bold):
    tables = [fit(n,bold) for n in SIZES]
    zones = tables[0]
    ids = {key:i for i,key in enumerate(zones)}
    font['cvt '] = newTable('cvt ')
    font['cvt '].values = array('h',(round(y*1000/14) for y,_ in zones.values()))
    # Storage slot 0 is true within the fitted range. Set fractional
    # control values once per size, in 1/64 pixels.
    code = ['SVTCA[0]','PUSH[]',f'0 {SIZES.start-1}','MPPEM[]','LT[]',
            'MPPEM[]','PUSH[]',str(SIZES.stop),'LT[]','AND[]','WS[]']
    for n,tab in zip(SIZES,tables):
        code += ['MPPEM[]','PUSH[]',str(n),'EQ[]','IF[]']
        for name,(_,y) in tab.items():
            code += ['PUSH[]',f'{ids[name]} {round(y*64)}','WCVTP[]']
        code.append('EIF[]')
    prep = font['prep'] = newTable('prep')
    prep.program = Program()
    prep.program.fromAssembly(code)
    prep.program.getBytecode()

    glyf = font['glyf']
    maxlen = 0
    names = {g:chr(c) for c,g in cmap.items()}
    names['zero.dotted'] = '0'
    for name,ch in names.items():
        if ch.isspace(): continue
        base = unicodedata.normalize('NFD',ch)[0]
        anchors = []
        if base.isalpha() or base.isdecimal():
            anchors += ['base','bottom']
            if base in 'abcdeghijkmnopqrstuvwxyzüøæœμ':
                anchors += ['lower','shoulder']
            if base.isupper() or base.isdecimal() or base in 'bdfhklß':
                anchors += ['cap','top']
            if base in 'gjpqyμ':
                anchors += ['tail','turn']
            if base in 'mwW':
                anchors.append('w_bottom' if base in 'wW' else 'm_shoulder')
            if base == 'g':
                anchors = ['lower','tail','g_shoulder','g_turn','g_waist0','g_waist1','g_low0','g_low1']
            if ch in 'ij': anchors += ['dot','dotfoot']
            if base in 'aeæœ': anchors += ['bar0','bar1']
            if base in 'EFHBPR3': anchors += ['high0','high1']
            if base in 'A4': anchors += ['four0','four1']
        elif ch == '#':
            anchors += ['hashbottom0','hashbottom1','hashtop0','hashtop1']
        elif ch == '@':
            anchors += ['base','cap']
        elif ch in '()[]{}':
            anchors += ['bracket','bracketin','bracketfoot','bracketup']
        elif ch in '+-−–—÷':
            anchors += ['plus0','plus1']
        elif ch in '=≠':
            anchors += ['equal0','equal1','high0','high1']
        elif ch in '.,:;!?':
            anchors += ['base','punct']
            if ch in ':;': anchors += ['colon0','colon1']
        if not anchors: continue
        g = glyf[name]
        xy, ends, flags = g.getCoordinates(glyf)
        commands = []
        first = 0
        for end in ends:
            if base!=ch and ch not in "ÅÇç":
                i = min(range(first,end+1),key=lambda j:xy[j][1])
                y = xy[i][1]
                if y>(714 if base.isupper() else 500):
                    key = 'hi_accent' if base.isupper() else 'lo_accent'
                    if ch=='å' and y>607: key = 'lo_inside'
                    commands.extend([i,ids[key]])
                    first = end+1
                    continue
            # Only points on a horizontal, or at a top or bottom. Fitting
            # controls on the way around a shoulder would flatten it.
            for i in range(first,end+1):
                if not flags[i]&1: continue
                y = xy[i][1]
                prev = xy[i-1 if i>first else end][1]
                nxt = xy[i+1 if i<end else first][1]
                if (prev-y)*(nxt-y)<0: continue
                dist,key = min((abs(y-zones[key][0]*1000/14),key) for key in anchors)
                if dist<10:
                    commands.extend([i,ids[key]])
            first = end+1
        if not commands: continue
        moves = ['PUSH[]','0','RS[]','IF[]','SVTCA[0]','PUSH[]',
                 ' '.join(map(str,commands))]
        moves += ['MIAP[0]']*(len(commands)//2) + ['IUP[0]','EIF[]']
        g.program.fromAssembly(moves)
        maxlen = max(maxlen,len(g.program.getBytecode()))
    m = font['maxp']
    m.maxStorage, m.maxStackElements = 1,128
    m.maxSizeOfInstructions = maxlen
