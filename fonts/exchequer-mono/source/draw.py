"""Drawing tools. Coordinates run up from the baseline, in thousandths of an em."""
import math
import re
import pathops
from fontTools.misc.bezierTools import solveQuadratic, splitCubicAtT
from fontTools.pens.basePen import BasePen
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.filterPen import FilterPen
from fontTools.pens.ttGlyphPen import TTGlyphPen

def outline(d):
    """M x y, L x y, C control1 control2 end, Q control end, Z.
    Separate contours in the same drawing alternate between ink and paper.
    """
    p = pathops.Path()
    tokens = iter(re.findall(r"[MLCQZ]|-?(?:\d+\.?\d*|\.\d+)", d))
    ops = {'M':(p.moveTo, 2), 'L':(p.lineTo, 2),
           'C':(p.cubicTo, 6), 'Q':(p.quadTo, 4), 'Z':(p.close, 0)}
    for item in tokens:
        op, count = ops[item]
        op(*(float(next(tokens)) for _ in range(count)))
    p.fillType = pathops.FillType.EVEN_ODD
    p.simplify(clockwise=True)
    return p

def poly(*xy):
    return outline('M%d %d'%xy[:2]+''.join(' L%d %d'%pair for pair in zip(xy[2::2],xy[3::2]))+'Z')

def rect(x, y, X, Y):
    return poly(x,y,x,Y,X,Y,X,y)

def inset(points, t):
    """The corners of a clockwise polygon after every side has moved in by t."""
    sides = []
    for (x, y), (X, Y) in zip(points, points[1:]+points[:1]):
        d = math.hypot(X-x, Y-y)
        u, v = (X-x)/d, (Y-y)/d
        sides.append((x+t*v, y-t*u, u, v))
    corners = []
    for (x, y, u, v), (X, Y, U, V) in zip(sides[-1:]+sides, sides):
        k = ((X-x)*V-(Y-y)*U)/(u*V-v*U)
        corners.append((round(x+k*u), round(y+k*v)))
    return corners

def hollow(points, t):
    """An outlined sign of one even stroke, drawn within the given corners."""
    return cut(poly(*(n for p in points for n in p)),
               poly(*(n for p in inset(points, t) for n in p)))

def oval(x, y, rx, ry=None):
    if ry is None: ry = rx
    dx, dy = .552285*rx, .552285*ry
    return outline(f"""M{x} {y+ry}
        C{x+dx} {y+ry} {x+rx} {y+dy} {x+rx} {y}
        C{x+rx} {y-dy} {x+dx} {y-ry} {x} {y-ry}
        C{x-dx} {y-ry} {x-rx} {y-dy} {x-rx} {y}
        C{x-rx} {y+dy} {x-dx} {y+ry} {x} {y+ry}Z""")

def join(*paths):
    p = pathops.Path()
    for part in paths:
        p.addPath(outline(part) if isinstance(part, str) else part)
    p.simplify(clockwise=True)
    return p

def cut(a, b):
    return pathops.op(a, b, pathops.PathOp.DIFFERENCE, clockwise=True)

def move(p, x, y):
    return p.transform(1,0,0,1,x,y)

def mirror(p, axis=300):
    v = p.transform(-1,0,0,1,axis*2,0)
    v.reverse()
    return v

def turn(p, x=300, y=274):
    return p.transform(-1,0,0,-1,x*2,y*2)

def scale(p, sx, sy, x=300, y=0):
    return p.transform(sx,0,0,sy,x*(1-sx),y*(1-sy))

class Remap(FilterPen):
    """Move every point of a drawing by a rule."""
    def __init__(self, pen, rule):
        super().__init__(pen)
        self.rule = rule

    def moveTo(self, p): self._outPen.moveTo(self.rule(*p))
    def lineTo(self, p): self._outPen.lineTo(self.rule(*p))
    def curveTo(self, *points): self._outPen.curveTo(*(self.rule(*p) for p in points))
    def qCurveTo(self, *points): self._outPen.qCurveTo(*(self.rule(*p) for p in points))

def ease(path, *knots):
    """Shift the strokes between knots (x, dx), so that their weight survives a new width."""
    def rule(x, y):
        if x <= knots[0][0]: return x+knots[0][1], y
        for (a, da), (b, db) in zip(knots, knots[1:]):
            if x <= b: return x+da+(db-da)*(x-a)/(b-a), y
        return x+knots[-1][1], y
    p = pathops.Path()
    path.draw(Remap(p.getPen(), rule))
    return p

def descend(path, depth):
    """Carry the last foot on the baseline down to depth at the weight of its own stroke.
    An upright runs on; a diagonal turns down with a mitred bend."""
    segments = [[verb, *points] for verb, points in path.segments]
    ends = [s[-1] if len(s) > 1 else None for s in segments]
    feet = [i for i, (a, b) in enumerate(zip(ends, ends[1:]))
            if a and b and segments[i+1][0] == 'lineTo' and abs(a[1])+abs(b[1]) < .01]
    i = max(feet, key=lambda i: ends[i][0])
    (right, _), (left, _), (x, y) = ends[i], ends[i+1], ends[i+2]
    slope = (x-left)/y
    if abs(slope) < .01:
        turn = [(right, depth), (left, depth)]
        if segments[i][0] == 'moveTo':
            segments[i][1] = turn.pop(0)
        else:
            del segments[i]; i -= 1
    else:
        width = round((right-left)/math.hypot(1, slope))
        inner = right-width
        turn = [(right, depth), (inner, depth), (inner, (inner-left)/slope)]
    segments[i+1:i+2] = [['lineTo', p] for p in turn]
    p = pathops.Path()
    pen = p.getPen()
    for verb, *points in segments:
        getattr(pen, verb)(*points)
    return p

class Extremes(BasePen):
    """Split cubics at their horizontal and vertical tangents before cu2qu."""
    def __init__(self, pen):
        super().__init__(None)
        self.pen = pen

    def _moveTo(self, p): self.pen.moveTo(p)
    def _lineTo(self, p): self.pen.lineTo(p)
    def _closePath(self): self.pen.closePath()
    def _qCurveToOne(self, a,b):
        p = self._getCurrentPoint()
        c = tuple((u+2*v)/3 for u,v in zip(p,a))
        d = tuple((u+2*v)/3 for u,v in zip(b,a))
        self._curveToOne(c,d,b)

    def _curveToOne(self, a,b,c):
        p = self._getCurrentPoint()
        ts = set()
        for P,A,B,C in zip(p,a,b,c):
            for t in solveQuadratic(-P+3*A-3*B+C, 2*(P-2*A+B), A-P):
                if .0001 < t < .9999:
                    ts.add(t)
        for _,u,v,w in splitCubicAtT(p,a,b,c,*sorted(ts)) if ts else [(p,a,b,c)]:
            self.pen.curveTo(u,v,w)

def make_glyph(p, error=.65):
    target = TTGlyphPen(None)
    if p is not None:
        p.draw(Extremes(Cu2QuPen(target, max_err=error)))
    # Preserve explicit on-curve extrema even at exact control-point midpoints.
    return target.glyph(dropImpliedOnCurves=False)
