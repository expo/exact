"""Turn the two drawings of a character into matching TrueType outlines.

Regular and Bold go through every step together: the same contours, start
points, extra extrema and curve segments, so that the points of one weight
correspond to those of the other.
"""
from itertools import permutations
from math import hypot
import pathops as po
from fontTools.cu2qu.cu2qu import curves_to_quadratic
from fontTools.misc.bezierTools import (splitCubicAtT,splitQuadraticAtT,
    calcCubicParameters,calcQuadraticParameters,solveQuadratic)
from fontTools.pens.ttGlyphPen import TTGlyphPen

def near(p,q,e=.05): return abs(p[0]-q[0])<e and abs(p[1]-q[1])<e

def straight(a,b,c):
    u,v,s,t=b[0]-a[0],b[1]-a[1],c[0]-b[0],c[1]-b[1]
    return u*s+v*t>0 and abs(u*t-v*s)<.004*hypot(u,v)*hypot(s,t)

def rejoin(a,b):
    """Undo a cut that a boolean operation made at an extremum: the curve
    of which a and b are the two parts, or None if there is no such curve."""
    if len(a)!=len(b) or len(a)<3: return None
    u=hypot(a[-1][0]-a[-2][0],a[-1][1]-a[-2][1])
    v=hypot(b[1][0]-b[0][0],b[1][1]-b[0][1])
    if u+v<.01: return None
    t=u/(u+v)
    if not .01<t<.99: return None
    first=tuple(p+(q-p)/t for p,q in zip(a[0],a[1]))
    if len(a)==3: whole=a[0],first,b[-1]
    else: whole=a[0],first,tuple(p+(q-p)/(1-t) for p,q in zip(b[-1],b[-2])),b[-1]
    parts=split(whole,[t])
    if all(near(p,q,.12) for part,old in zip(parts,(a,b)) for p,q in zip(part,old)): return whole
    return None

def contours(drawing):
    """Closed lists of segments, each with its start and end."""
    result=[]
    for verb,pts in drawing:
        if verb==po.PathVerb.MOVE:
            segs=[]
            first=here=pts[0]
        elif verb==po.PathVerb.CLOSE:
            if not near(here,first): segs.append((here,first))
            elif segs: segs[-1]=(*segs[-1][:-1],first)
            # Boolean operations leave stray joints on straight lines.
            i=0
            while i<len(segs):
                a,b=segs[i-1],segs[i]
                if len(a)==len(b)==2 and straight(a[0],a[1],b[1]):
                    segs[i]=(a[0],b[1])
                    del segs[i-1]
                    i=0
                elif whole:=rejoin(a,b):
                    segs[i]=whole
                    del segs[i-1]
                    i=0
                else: i+=1
            result.append(segs)
        else:
            if near(here,pts[-1]) and len(pts)==1: continue
            segs.append((here,*pts))
            here=pts[-1]
    return result

def frame(drawing):
    x,y,X,Y=drawing.bounds
    return lambda p: ((p[0]-x)/(X-x or 1),(p[1]-y)/(Y-y or 1)*1.6)

def rotation(a,b,fa,fb):
    """The turn of b which lies closest to a; None if the segments differ."""
    if len(a)!=len(b): return None
    best=None
    starts=[fa(s[0]) for s in a]
    others=[fb(s[0]) for s in b]
    kinds=[len(s) for s in a]
    kindsb=[len(s) for s in b]
    for k in range(len(b)):
        if kinds!=kindsb[k:]+kindsb[:k]: continue
        d=sum(hypot(p[0]-q[0],p[1]-q[1]) for p,q in zip(starts,others[k:]+others[:k]))/len(a)
        if best is None or d<best[0]: best=d,k
    return best

def match(one,two):
    A,B=contours(one),contours(two)
    if len(A)!=len(B): raise ValueError(f'{len(A)} and {len(B)} contours')
    fa,fb=frame(one),frame(two)
    table=[[rotation(a,b,fa,fb) for b in B] for a in A]
    best=None
    for order in permutations(range(len(B))):
        row=[table[i][j] for i,j in enumerate(order)]
        if None in row: continue
        cost=sum(r[0] for r in row)
        if best is None or cost<best[0]: best=cost,order,row
    if best is None:
        raise ValueError('segments '+str([''.join(str(len(s)-1) for s in c) for c in A])+
                         ' / '+str([''.join(str(len(s)-1) for s in c) for c in B]))
    return A,[B[j][r[1]:]+B[j][:r[1]] for j,r in zip(best[1],best[2])]

def turns(seg):
    """Parameters of the extrema which stand clear of both ends."""
    found=[]
    for axis in (0,1):
        if len(seg)==4:
            a,b,c,_=(q[axis] for q in calcCubicParameters(*seg))
            roots=solveQuadratic(3*a,2*b,c)
        else:
            a,b,_=(q[axis] for q in calcQuadraticParameters(*seg))
            roots=[-b/(2*a)] if a else []
        for t in roots:
            if .02<t<.98:
                p=(splitCubicAtT if len(seg)==4 else splitQuadraticAtT)(*seg,t)[0][-1]
                ends=seg[0][axis],seg[-1][axis]
                if min(abs(p[axis]-e) for e in ends)>.6: found.append((t,axis))
    return sorted(found)

def common_turns(r,b):
    """One list of split points per weight. A turn that only one of them
    has is given to the other at the same place, where it does no harm."""
    s,t=turns(r),turns(b)
    if [q[1] for q in s]==[q[1] for q in t]: return [q[0] for q in s],[q[0] for q in t]
    if len(s)==len(t): return [q[0] for q in s],[q[0] for q in t]
    more,less=(s,t) if len(s)>len(t) else (t,s)
    own={axis:at for at,axis in less}
    there=[own.get(axis,at) for at,axis in more]
    if there!=sorted(there) or len(set(there))<len(there): raise ValueError(f'extrema {s} and {t}')
    both=[q[0] for q in more],there
    return both if more is s else both[::-1]

def split(seg,at):
    if not at: return [seg]
    return (splitCubicAtT if len(seg)==4 else splitQuadraticAtT)(*seg,*at)

def quads(pair):
    """The pair as equally many (control, end) steps."""
    parts=[split(seg,at) for seg,at in zip(pair,common_turns(*pair))]
    steps=[[],[]]
    for piece in zip(*parts):
        if len(piece[0])==3:
            for k in (0,1): steps[k].append((piece[k][1],piece[k][2]))
            continue
        for k,q in enumerate(curves_to_quadratic([list(p) for p in piece],[.35,.35],all_quadratic=True)):
            for i in range(1,len(q)-1):
                last=i==len(q)-2
                end=q[-1] if last else tuple((a+b)/2 for a,b in zip(q[i],q[i+1]))
                steps[k].append((q[i],end))
    return steps

def integer(p): return tuple(round(i) for i in p)

def level(a,b,c): return (b[0]-a[0])*(c[1]-b[1])==(b[1]-a[1])*(c[0]-b[0])

def simplify(loops):
    """Drop a point only where it is idle in both weights."""
    n=len(loops[0])
    i=0
    while i<n:
        here=[l[i] for l in loops]
        before=[l[i-1] for l in loops]
        after=[l[(i+1)%n] for l in loops]
        kind=here[0][1]
        twin=all(h[0]==b[0] for h,b in zip(here,before))
        idle=all(level(b[0],h[0],a[0]) for b,h,a in zip(before,here,after))
        if kind and (twin and before[0][1] or idle and before[0][1] and after[0][1]) or not kind and idle:
            for l in loops: del l[i]
            n-=1
            i=max(0,i-2)
        else: i+=1
    return loops

def glyph(loops):
    pen=TTGlyphPen(None)
    for loop in loops:
        pen.moveTo(loop[0][0])
        for i,(pt,on) in enumerate(loop[1:],1):
            if on:
                if loop[i-1][1]: pen.lineTo(pt)
            else:
                end=loop[(i+1)%len(loop)][0]
                # Rounding may push a control a unit past the ends.
                pt=tuple(sorted(three)[1] for three in zip(loop[i-1][0],pt,end))
                pen.qCurveTo(pt,end)
        pen.closePath()
    return pen.glyph()

unmatched=[]

def outlines(regular,bold,name=''):
    if not list(regular): return glyph([]),glyph([])
    try: return together(regular,bold)
    except ValueError as reason:
        # Still make a font, but say so.
        print('No match for',name,'-',reason)
        unmatched.append(name)
        return together(regular,regular)[0],together(bold,bold)[1]

def together(regular,bold):
    done=[[],[]]
    for a,b in zip(*match(regular,bold)):
        loops=[[(integer(a[0][0]),True)],[(integer(b[0][0]),True)]]
        for pair in zip(a,b):
            if len(pair[0])==2:
                for l,seg in zip(loops,pair): l.append((integer(seg[1]),True))
            else:
                for l,steps in zip(loops,quads(pair)):
                    for ctl,end in steps: l.extend([(integer(ctl),False),(integer(end),True)])
        for l in loops: l.pop()
        simplify(loops)
        if not loops[0][0][1]: loops=[l[1:]+l[:1] for l in loops]
        for d,l in zip(done,loops): d.append(l)
    return glyph(done[0]),glyph(done[1])
