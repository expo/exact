"""Put the two pen drawings on the slope together, after removing overlaps."""
from math import dist
from fontTools.misc.bezierTools import calcCubicParameters, solveQuadratic, splitCubicAtT
from fontTools.cu2qu.cu2qu import curves_to_quadratic
from fontTools.pens.ttGlyphPen import TTGlyphPen
from outline import aligned, tidy, rounded
from penhand import LEAN


def cubic(a,b,c):
    def middle(p):
        return tuple((i+2*j)/3 for i,j in zip(p,b))
    return a,middle(a),middle(c),c


def strokes(p):
    """Match at original joins, independently of the extrema of a weight."""
    for c in tidy(p).contours:
        seq=[]
        for op,pts in c.segments:
            if op=='moveTo':
                first=at=pts[0]
                continue
            if op=='closePath':
                pts=(first,)
            arc=(at,)+pts
            if dist(at,pts[-1])>.35:
                seq.append(cubic(*arc) if len(arc)==3 else arc)
            at=pts[-1]
        # At a union the boolean kernel sometimes retains a node halfway
        # down a straight side. Do not let it determine the correspondence.
        i=0
        while i<len(seq):
            left,right=seq[i-1],seq[i]
            if len(left)==len(right)==2 and any(
                    abs(a-b)+abs(b-c)<.02 for a,b,c in zip(left[0],right[0],right[1])):
                seq[i-1]=left[0],right[1]
                seq.pop(i)
            else:
                i+=1
        yield c.clockwise,seq


def slope(s, lean=LEAN):
    return tuple((x+lean*(y-256),y) for x,y in s)


def extremes(s):
    a,b,c,_=calcCubicParameters(*s)
    return sorted({t for i in (0,1)
                   for t in solveQuadratic(3*a[i],2*b[i],c[i])
                   if .0001<t<.9999})


def arcs(pair):
    if len(pair[0])==2:
        yield pair
        return
    # Most extrema are present in both weights and move along the
    # curve. For one present only on one side, split the other there too.
    a,b=map(extremes,pair)
    if len(a)!=len(b) or any(abs(x-y)>.28 for x,y in zip(a,b)):
        a=b=sorted(set(a+b))
    if not a:
        yield pair
        return
    pieces=[splitCubicAtT(*s,*ts) for s,ts in zip(pair,[a,b])]
    # Fold tiny fragments beside a near-extremum into the adjacent arc.
    keep=[i for i,pp in enumerate(zip(*pieces)) if all(
        dist(rounded(p[0]),rounded(p[-1]))>=2 for p in pp)]
    if not keep:
        yield pair
        return
    for i in keep:
        yield [p[i] for p in pieces]


def draw(regular,bold,lean=LEAN):
    pens=[TTGlyphPen(None),TTGlyphPen(None)]
    for contours in aligned(list(strokes(regular)),list(strokes(bold))):
        start=[rounded(slope(c[0],lean)[0]) for c in contours]
        for pen,p in zip(pens,start):
            pen.moveTo(p)
        prev=start
        sections=[a for ss in zip(*contours) for a in arcs([slope(s,lean) for s in ss])]
        for j,ss in enumerate(sections):
            ends=[rounded(s[-1]) for s in ss] if j<len(sections)-1 else start
            if len(ss[0])==4:
                ss=curves_to_quadratic(ss,[.39,.39])
            # There is no room for another integer node on a short
            # tangent. Keep it as a single edge in both weights.
            if any(dist(a,b)<5 for a,b in zip(prev,ends)) and all(
                    abs(a[0]-b[0])<=1 or abs(a[1]-b[1])<=1 for a,b in zip(prev,ends)):
                ss=[(s[0],s[-1]) for s in ss]
            steps=[]
            for spline,p,q in zip(ss,prev,ends):
                ctrl=[]
                for pt in spline[1:-1]:
                    r=tuple(sorted(t)[1] for t in zip(p,rounded(pt),q))
                    ctrl.append(r)
                    p=r
                steps.append(ctrl)
            # A point rounded into its neighbour carries no curvature.
            # Remove the corresponding point from both splines.
            controls=[[],[]]
            old=prev
            for cp in zip(*steps):
                if all(x!=y and x!=z for x,y,z in zip(cp,old,ends)):
                    for u,t in zip(controls,cp):
                        u.append(t)
                    old=cp
            # Avoid two adjacent off-curve nodes on the same extremal
            # line. Replace a flat pair by its common tangent control.
            for i in reversed(range(1,len(controls[0]))):
                if any(any(a==b for a,b in zip(t[i-1],t[i])) for t in controls):
                    for t in controls:
                        t[i-1:i+1]=[rounded([(a+b)/2 for a,b in zip(t[i-1],t[i])])]
            for pen,control,q in zip(pens,controls,ends):
                if control:
                    pen.qCurveTo(*control,q)
                else:
                    pen.lineTo(q)
            prev=ends
        for pen in pens:
            pen.closePath()
    return tuple(p.glyph() for p in pens)
