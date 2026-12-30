"""Drawing tools in design units. Each path is a solid until explicitly cut."""
from math import hypot
from functools import reduce
import pathops as po

def path(first,*cmds):
    """2, 4 or 6 coordinates for line, quadratic, cubic."""
    g=po.Path()
    g.moveTo(*first)
    for pt in cmds:
        {2:g.lineTo,4:g.quadTo,6:g.cubicTo}[len(pt)](*pt)
    g.close()
    if not g.clockwise: g.reverse()
    return g

def join(*gs):
    return reduce(lambda a,b:po.op(a,b,po.PathOp.UNION,clockwise=True),gs)

def cut(a,*gs):
    for b in gs: a=po.op(a,b,po.PathOp.DIFFERENCE,clockwise=True)
    return a

def shift(a,x=0,y=0): return a.transform(1,0,0,1,x,y)
def flip(a,x=215):
    g=a.transform(-1,0,0,1,2*x,0)
    g.reverse()
    return g
def turn(a,y=357): return a.transform(-1,0,0,-1,430,2*y)
def reflect(a,y=357):
    return flip(turn(a,y))

def poly(*nodes,r=10):
    """A third value on a node overrides the corner setback."""
    result=[]
    for i,(x,y,*opt) in enumerate(nodes):
        rad=opt[0] if opt else r
        def towards(pt):
            u,v=pt[0]-x,pt[1]-y
            q=min(.44,rad/hypot(u,v))
            return x+u*q,y+v*q
        if rad:
            result.extend([towards(nodes[i-1]),(x,y,*towards(nodes[(i+1)%len(nodes)]))])
        else: result.append((x,y))
    return path(*result)

def box(x,y,X,Y,r=10):
    return poly((x,y),(x,Y),(X,Y),(X,y),r=r)

def roundel(x,y,rx,ry=None,k=.58,ky=None):
    """The two tensions set the amount of squareness independently."""
    if ry is None: ry=rx
    a,b=rx*k,ry*(k if ky is None else ky)
    return path((x-rx,y),(x-rx,y+b,x-a,y+ry,x,y+ry),
                (x+a,y+ry,x+rx,y+b,x+rx,y),(x+rx,y-b,x+a,y-ry,x,y-ry),
                (x-a,y-ry,x-rx,y-b,x-rx,y))

def dot(x,y,w,h=None):
    h=h or w
    return path((x-w,y),(x-w,y+h,x,y+h),(x+w,y+h,x+w,y),
                (x+w,y-h,x,y-h),(x-w,y-h,x-w,y))

def ring(x,y,rx,ry,v,h,k=.68,ky=None,inner=.03):
    return cut(roundel(x,y,rx,ry,k,ky),roundel(x,y,rx-v,ry-h,k+inner,(ky or k)+inner))

def strip(x,y,X,Y,w,r=8):
    s=w*.5/hypot(X-x,Y-y)
    u,b=(Y-y)*s,(x-X)*s
    return poly((x+u,y+b),(X+u,Y+b),(X-u,Y-b),(x-u,y-b),r=r)

def sweep(p,q,s,t,start,end,r=9):
    """One curved stroke along a cubic, its width changing evenly."""
    def normal(a,b):
        n=hypot(b[0]-a[0],b[1]-a[1])*2
        return (a[1]-b[1])/n,(b[0]-a[0])/n
    n,m,o=normal(p,q),normal(q,s),normal(s,t)
    sides=[]
    for k in (1,-1):
        third=(start*2+end)/3,(start+end*2)/3
        a=p[0]+n[0]*start*k,p[1]+n[1]*start*k
        d=t[0]+o[0]*end*k,t[1]+o[1]*end*k
        b=[q[i]+(n[i]+m[i])/2*third[0]*k for i in (0,1)]
        c=[s[i]+(m[i]+o[i])/2*third[1]*k for i in (0,1)]
        sides.append((a,b,c,d))
    def back(a,b,d=r):
        n=hypot(b[0]-a[0],b[1]-a[1])
        return a[0]+(b[0]-a[0])*d/n,a[1]+(b[1]-a[1])*d/n
    (a,b,c,d),(e,f,g,h)=sides
    return path(back(a,b),(*b,*c,*back(d,c)),(*d,*back(d,h)),back(h,d),(*h,*back(h,g)),
                (*g,*f,*back(e,f)),(*e,*back(e,a)),back(a,e),(*a,*back(a,b)))
