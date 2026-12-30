"""Path construction and glyph registration, in units of 1/1000 em.

Regular and Bold make the same calls to the functions marked `drawn`, with different numbers.
`record` notes the numbers of one drawing. `replay` draws again with others in their place,
such as those that `blend` finds between Regular and Bold."""
from contextlib import contextmanager
from functools import wraps
from inspect import signature

import pathops
from fontTools import agl

tape = None  # While drawing: a list to add calls to, or an iterator of calls to take from.

def drawn(f):
    bind = signature(f).bind
    @wraps(f)
    def call(*args, **options):
        global tape
        bound = bind(*args, **options)
        bound.apply_defaults()
        args, outer = bound.args, tape
        if isinstance(tape, list):
            tape.append((f.__name__, numbers(args)))
        elif tape is not None:
            args = fill(args, next(tape)[1])
        tape = None  # Calls that f makes itself follow from its own numbers.
        try:
            return f(*args)
        finally:
            tape = outer
    return call

def numbers(x):
    """The numbers and names in x, with None for each outline."""
    if isinstance(x, tuple):
        return tuple(map(numbers, x))
    return x if isinstance(x, (int, float, str)) else None

def fill(x, new):
    if isinstance(x, tuple):
        return tuple(map(fill, x, new))
    return x if new is None else new

def blend(a, b, t):
    """Numbers a fraction t of the way from a to b, which must have the same arrangement."""
    if type(a) is tuple and type(b) is tuple and len(a) == len(b):
        return tuple(blend(x, y, t) for x, y in zip(a, b))
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return a + (b - a) * t
    if a != b:
        raise ValueError(f'cannot blend {a} with {b}')
    return a

@contextmanager
def using(calls):
    global tape
    art.clear()
    tape = calls
    try:
        yield calls
    finally:
        tape = None

def record():
    return using([])

def replay(calls):
    return using(iter(calls))

# A contour is a start, then any mix of lines, quadratic and cubic Beziers.
@drawn
def p(*pts):
    path = pathops.Path()
    path.moveTo(*pts[0])
    draw = {2:path.lineTo, 4:path.quadTo, 6:path.cubicTo}
    for segment in pts[1:]:
        draw[len(segment)](*segment)
    path.close()
    return path

@drawn
def box(x,b,r,t):
    return p((x,b),(x,t),(r,t),(r,b))

@drawn
def oval(x,b,r,t,k=.555):
    dx,dy=(r-x)*k/2,(t-b)*k/2
    u,v=(r+x)/2,(t+b)/2
    return p((x,v),(x,v+dy,u-dx,t,u,t),(u+dx,t,r,v+dy,r,v),
             (r,v-dy,u+dx,b,u,b),(u-dx,b,x,v-dy,x,v))

@drawn
def shift(g,x=0,y=0,sx=1,sy=1):
    return g.transform(sx,0,0,sy,x,y)

def merge(*paths):
    res=pathops.Path()
    for part in paths:
        # Make reflected strokes agree in winding before union.
        filled=pathops.Path()
        filled.addPath(part)
        filled.simplify(clockwise=True)
        res.addPath(filled)
    if len(paths)>1:
        res.simplify(clockwise=True)
    return res

def cut(base,hole):
    return pathops.op(base,hole,pathops.PathOp.DIFFERENCE,clockwise=True)

# Drawings have absolute positions in the advance. Holes can be specified
# with either winding when using cut. Disjoint shapes share the baseline.
art={}
@drawn
def put(c,width,*paths):
    art[c]=width, merge(*paths)

def name(c):
    return (agl.UV2AGL.get(ord(c)) or 'uni%04X'%ord(c)) if len(c)==1 else c

@drawn
def space(c,left=0,right=0):
    w,g=art[c]
    art[c]=(w+left+right,shift(g,left))
