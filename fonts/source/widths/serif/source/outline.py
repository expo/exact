"""Small drawing tools. Each contour starts with (x, y), followed by
lines (x, y), quadratics (cx, cy, x, y) or cubics (c1x, c1y, c2x, c2y, x, y).
All coordinates are at em 1000, y up. Overlapping pieces are united at export.
"""
from itertools import permutations
from math import sin, cos, radians
import pathops
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.misc.bezierTools import (calcCubicParameters, solveQuadratic,
                                        splitCubicAtT, splitQuadraticAtT)
from fontTools.cu2qu.cu2qu import curves_to_quadratic


def line(*nodes):
    p = pathops.Path()
    p.moveTo(*nodes[0])
    for t in nodes[1:]:
        {2:p.lineTo,4:p.quadTo,6:p.cubicTo}[len(t)](*t)
    p.close()
    if not p.clockwise:
        p.reverse()
    return p


def cut(p):
    q = pathops.Path()
    q.addPath(p)
    q.reverse()
    return q


def parts(*paths):
    p = pathops.Path()
    for q in paths:
        if q is not None:
            p.addPath(q)
    return p


def shift(p, x=0, y=0):
    return p.transform(1,0,0,1,x,y)


def flip(p, x, y, dx=0, dy=0):
    q = p.transform(x,0,0,y,dx,dy)
    if x*y < 0:
        q.reverse()
    return q


def turn(p, deg, x, y):
    c,s = cos(radians(deg)),sin(radians(deg))
    return p.transform(c,s,-s,c,x*(1-c)+y*s,y*(1-c)-x*s)


def oval(l,b,r,t):
    x,y=(l+r)*.5,(t+b)*.5
    i,j=(r-l)*.276142,(t-b)*.276142
    return line((x,t),(x+i,t,r,y+j,r,y),(r,y-j,x+i,b,x,b),
                (x-i,b,l,y-j,l,y),(l,y+j,x-i,t,x,t))


def rect(l,b,r,t):
    return line((l,b),(l,t),(r,t),(r,b))


def tidy(p):
    q = parts(p)
    q.simplify(clockwise=True)
    return q


def rounded(pt):
    return tuple(round(v) for v in pt)


def split(curve):
    # Split the original drawing before cu2qu, preserving tangents on both
    # sides of all extrema, including those introduced by boolean operations.
    ts = []
    if len(curve)==4:
        a,b,c,_ = calcCubicParameters(*curve)
        for i in (0,1):
            ts.extend(solveQuadratic(3*a[i], 2*b[i], c[i]))
        fn = splitCubicAtT
    else:
        for x,y,z in zip(*curve):
            if x+z!=2*y:
                ts.append((x-y)/(x+z-2*y))
        fn = splitQuadraticAtT
    knots=sorted(set(t for t in ts if 0.0001<t<.9999))
    return fn(*curve,*knots) if knots else [curve]


def contours(p):
    """Collect monotone sections, including the closing segment."""
    for c in tidy(p).contours:
        sections=[]
        for op,pts in c.segments:
            if op=='moveTo':
                cur=start=pts[0]
                continue
            if op=='closePath':
                pts=(start,)
            pieces=split((cur,)+pts) if len(pts)>1 else [(cur,)+pts]
            for piece in pieces:
                a,b=rounded(piece[0]),rounded(piece[-1])
                if a==b:
                    continue
                if a[0]==b[0] or a[1]==b[1]:
                    piece=piece[0],piece[-1]
                sections.append(piece)
            cur=pts[-1]
        yield c.clockwise,sections


def least_motion(costs):
    """Minimum assignment for the small contour sets in these masters."""
    def travel(order):
        return sum(row[i] for i,row in zip(order,costs))
    order=min(permutations(range(len(costs))),key=travel)
    return list(order),travel(order)


def aligned(a,b):
    """Boolean union can reorder contours or change their start points.
    Pick the like-for-like assignment with the least point travel.
    """
    assert len(a)==len(b)
    def match(left,right):
        cw,u=left
        other,v=right
        if cw!=other or len(u)!=len(v):
            return float('inf'),None
        best=(float('inf'),None)
        for k in range(len(v)):
            rotated=v[k:]+v[:k]
            if all(len(e)==len(f) for e,f in zip(u,rotated)):
                cost=sum((x-y)**2 for e,f in zip(u,rotated)
                         for x,y in zip(e[0],f[0]))
                if cost<best[0]:
                    best=(cost,rotated)
        return best
    options=[[match(x,y) for y in b] for x in a]
    order,_=least_motion([[cost for cost,_ in row] for row in options])
    for (_,u),i,row in zip(a,order,options):
        v=row[i][1]
        assert v is not None,'Different segment structure'
        yield u,v


def to_glyphs(regular,bold):
    """Fit the two masters with the same number of quadratic controls.
    Keep an explicit on-curve point at every extremum in either drawing.
    """
    pens=[TTGlyphPen(None),TTGlyphPen(None)]
    for pair in aligned(list(contours(regular)),list(contours(bold))):
        for pen,sections in zip(pens,pair):
            pen.moveTo(rounded(sections[0][0]))
        for pieces in zip(*pair):
            if len(pieces[0])==4:
                pieces=curves_to_quadratic(pieces,[.50,.50])
            for pen,spline in zip(pens,pieces):
                prev,end=rounded(spline[0]),rounded(spline[-1])
                controls=[]
                for point in spline[1:-1]:
                    # Limit sub-unit overshoots introduced by conversion.
                    cp=tuple(sorted((z,lo,hi))[1]
                             for z,lo,hi in zip(rounded(point),prev,end))
                    controls.append(cp)
                    prev=cp
                if controls:
                    pen.qCurveTo(*controls,end)
                else:
                    pen.lineTo(end)
        for pen in pens:
            pen.closePath()
    return tuple(p.glyph() for p in pens)


class Design:
    def __init__(self,bold):
        self.bold=bold
        self.paths={}
        self.widths={}
        self.stem=self.v(75,111)
        self.cap=self.v(81,121)
        self.tip=self.v(29,36)

    def v(self, regular, bold):
        return bold if self.bold else regular

    def put(self, ch, width, *paths):
        self.widths[ch]=width
        self.paths[ch]=parts(*paths)

    def foot(self,x,y=0,l=None,r=None,stem=None,cap=False):
        # Brackets rise higher under the right-hand side of the stem.
        s = stem or (self.cap if cap else self.stem)
        a = self.v(52,46) if cap else self.v(44,40)
        l,r = (a if l is None else l),(a if r is None else r)
        t=self.tip+2*cap
        h=t+60+12*cap
        return shift(line((-l,0),(-l,t),(-.19*l,t+6,0,t+18,0,h),
                       (s,h+11),(s,t+26,s+.22*r,t+8,s+r,t),(s+r,0)),x,y)

    def head(self,x,h=526,l=None,stem=None):
        s = stem or self.stem
        l = self.v(44,40) if l is None else l
        t=self.tip
        return shift(line((0,-94-t),(s,-94-t),(s,0),(s-11,0),
                    (s-36,-12,-l+30,-30,-l,-36),(-l,-36-t),
                    (-.23*l,-42-t,0,-53-t,0,-94-t)),x,h)

    def heel(self,x):
        s,r,t=self.stem,self.v(45,41),self.tip
        return shift(line((0,120),(s,120),(s,73,s+10,64,s+r,t+25),
                        (s+r,25),(s+15,19,44,6,12,-9),(0,-9)),x)

    def stem_piece(self,x,top=526,bottom=0,l=None,r=None,head_l=None):
        return parts(rect(x,bottom+65,x+self.stem,top-90),
                     self.head(x,top,head_l),self.foot(x,bottom,l,r))
