"""Draw Exterm: python3 source/build.py writes font.ttf and bold.ttf beside source/. The first 194 characters are made here, and extend.py adds the later ones."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.agl import UV2AGL
from fontTools.ttLib import newTable
import numpy as np
import pen, glyphs, hint

ADV = 643
MID = ADV / 2 - 4.5 * pen.U            # puts the middle of the cell on the middle of the advance, so that mirrored curves round alike
def put(q):
    x, y = round(float(q[0]) + MID, 2), round(float(q[1]), 2)
    return math.floor(x + .5) if x < ADV / 2 else ADV - math.floor(ADV - x + .5), math.floor(y + .5)
def spline(c, n):
    """The off-curve points of n quadratic arcs that follow the cubic c; the points between them are implied, so they stay smooth."""
    out, rest = [], c
    for i in range(n):
        a, rest = pen.split(rest, 1 / (n - i)) if i < n - 1 else (rest, None)
        u = a[0] + (a[1] - a[0]) * 1.5; v = a[3] + (a[2] - a[3]) * 1.5
        out.append((u + v) / 2 if n == 1 else u + (v - u) * i / (n - 1))
    return out
TT = np.linspace(0, 1, 200); UU = np.linspace(.04, .96, 12)[:, None]
def turnings(d, a): return (d[:, 0] * a[:, 1] - d[:, 1] * a[:, 0]) / np.maximum(np.linalg.norm(d, axis=1), 1e-6)**3
def error(c, p):
    """How far the rounded arcs p stray from the cubic, and how unevenly they bend beside it."""
    P = pen.bez(c, TT); D = pen.dbez(c, TT); K = turnings(D, np.gradient(D, TT, axis=0)); at = p[0]; q, k, w = [], [], []
    for i in range(1, len(p) - 1):
        b = p[i]; e = p[-1] if i == len(p) - 2 else (b + p[i + 1]) / 2
        d = 2 * ((1 - UU) * (b - at) + UU * (e - b)); a = np.repeat([2 * (at - 2 * b + e)], len(UU), 0)
        q.append((1 - UU)**2 * at + 2 * UU * (1 - UU) * b + UU**2 * e); k.append(turnings(d, a)); w.append(np.linalg.norm(d, axis=1)); at = e
    q, k, w = map(np.concatenate, (q, k, w)); m = ((P[:, None] - q[None])**2).sum(2); n = m.argmin(0)
    return math.sqrt(m.min(0).max()), math.sqrt((w * (k - K[n])**2).sum() / w.sum()) / (abs(K).mean() + 1e-4)
def arcs(c):
    key = tuple(round(float(v), 2) for q in c for v in q)
    if key not in DONE: DONE[key] = choose(c)
    return DONE[key]
DONE = {}                              # the accented letters share their curves
def controls(c,n):
    """Quantize a monotone cubic without introducing extra extrema.

    The pen splits at extrema. Tiny turns at the ends of strokes can
    still pick up a bulge of less than a unit when rounded. Give that
    unit to the end point, keeping controls in order on each axis.
    """
    off = [list(put(q)) for q in spline(c,n)]
    start,end = put(c[0]),put(c[-1])
    for axis in (0,1):
        a,b = start[axis],end[axis]
        if abs(c[1][axis]-c[0][axis]) < .12: off[0][axis] = a
        if abs(c[-2][axis]-c[-1][axis]) < .12: off[-1][axis] = b
        for q in off:
            q[axis] = min(max(a,b),max(min(a,b),q[axis]))
            a = q[axis]
    return [tuple(q) for q in off]

def choose(c):
    small = pen.seglen(c) < 40; best = None
    for n in ((1, 2) if small else (2, 3, 4, 5)):
        off = controls(c,n)
        pts = [put(c[0]),*off,put(c[-1])]
        if any(a==b for a,b in zip(pts,pts[1:])): continue
        far, lump = error(c,[np.array(q,float)-(MID,0) for q in pts])
        # Give the joins a vote too. On a short oblique corner, a single
        # unit of rounding can otherwise noticeably change the tangent.
        drift = 0.
        for i,j in ((0,1),(-1,-2)):
            a,b = c[j]-c[i],np.subtract(pts[j],pts[i])
            sine = abs(pen.cross(a,b))/max(1.e-6, np.linalg.norm(a)*np.linalg.norm(b))
            drift += max(0.,sine-.025)
        stub = min(math.dist(a,b) for a,b in zip(pts,pts[1:]))
        score = round(lump + .02*n + max(0,far-1.3)*2 + 5.*drift + 4*max(0,2-stub), 3)
        if best is None or score < best[0]: best = (score, off)
    return best[1] if best else []
def draw(contours, p):
    """Writes the contours as quadratic curves on whole units, turning them to run clockwise."""
    for c in contours:
        c = pen.rev(c); p.moveTo(put(c[0][0])); at = put(c[0][0])
        for i, s in enumerate(c):
            off = arcs(s) if len(s)==4 else []
            if off: p.qCurveTo(*off,put(s[-1]))
            elif i<len(c)-1 and put(s[-1])!=at: p.lineTo(put(s[-1]))
            at = put(s[-1])
        p.closePath()

def polish(g):
    """Reconcile adjoining quadratics after rounding to the TrueType grid.

    A one-unit discrepancy between the last control of one spline and the
    first of the next matters most at the little soft corners. Try the
    adjacent grid point for the control. Leave flat tangents, extrema,
    on-curve nodes and the bearing of straight edges alone.
    """
    start = 0
    for end in g.endPtsOfContours:
        contour = list(g.coordinates[start:end+1])
        on = g.flags[start:end+1]
        size = len(contour)

        def bend(i):
            a, b, c = contour[i-1], contour[i], contour[(i+1)%size]
            u, v = (b[0]-a[0],b[1]-a[1]), (c[0]-b[0],c[1]-b[1])
            return abs(math.degrees(math.atan2(pen.cross(u,v),u[0]*v[0]+u[1]*v[1])))

        for i in range(size):
            if not on[i]&1: continue
            angle = bend(i)
            if not 2.1 < angle < 16: continue
            best = angle
            change = None
            for step in (-1,1):
                k = (i+step)%size
                if on[k]&1: continue
                a,b,c = contour[k-1],contour[k],contour[(k+1)%size]
                other = (k+step)%size
                limit = max(2.,bend(other)) if on[other]&1 else 180.
                for axis in (0,1):
                    if b[axis] in (a[axis],c[axis]): continue
                    for shift in (-1,1):
                        alt = list(b)
                        alt[axis] += shift
                        if not min(a[axis],c[axis])<=alt[axis]<=max(a[axis],c[axis]): continue
                        if min(math.dist(alt,a),math.dist(alt,c))<2: continue
                        contour[k] = tuple(alt)
                        score = bend(i) + .38
                        if score < best and (not on[other]&1 or bend(other)<=limit):
                            best,change = score,(k,contour[k])
                        contour[k] = b
            if change:
                k,pt = change
                contour[k] = pt
                g.coordinates[start+k] = pt
        start = end+1


def build(bold=False):
    G, dotted, _ = glyphs.design(bold)
    style = "Bold" if bold else "Regular"
    fullname = "Exterm " + style
    rule = 93 if bold else 69
    names = {ch: UV2AGL.get(ord(ch), f"uni{ord(ch):04X}") for ch in G}
    order = [".notdef", "space"] + [names[c] for c in sorted(G)] + ["zero.dotted"]
    cmap = {32: "space", 160: "space", **{ord(c): n for c, n in names.items()}}
    if 0xB5 in cmap: cmap[0x3BC] = cmap[0xB5]
    glyf = {"space": TTGlyphPen(None).glyph()}
    todo = {names[c]: f for c, f in G.items()}
    todo["zero.dotted"] = dotted
    todo[".notdef"] = lambda: pen.box(1, 0, 8, 10) + pen.tf(pen.box(2.25, 1.12, 6.75, 8.88) if bold else pen.box(1.8, .8, 7.2, 9.2), lambda x, y: (x, y), True)
    for n, f in todo.items():
        t = TTGlyphPen(None)
        draw(pen.finish(f()), t)
        glyf[n] = t.glyph()
        polish(glyf[n])
    fb = FontBuilder(1000, isTTF=True); fb.setupGlyphOrder(order); fb.setupCharacterMap(cmap); fb.setupGlyf(glyf)
    g = fb.font["glyf"]
    fb.setupHorizontalMetrics({n: (ADV, getattr(g[n], "xMin", 0) if g[n].numberOfContours else 0) for n in order})
    fb.setupHorizontalHeader(ascent=960, descent=-250, lineGap=0)
    fb.setupNameTable(dict(familyName="Exterm", styleName=style, uniqueFontIdentifier=fullname + " 3.002", fullName=fullname, psName="Exterm-" + style,
        version="Version 3.002", description="A smooth drawing of 9x15, the public-domain terminal font of the X Window System."))
    fb.setupOS2(version=4, sTypoAscender=960, sTypoDescender=-250, sTypoLineGap=0, usWinAscent=960, usWinDescent=250, usWeightClass=700 if bold else 400, usWidthClass=5,
        sxHeight=500, sCapHeight=714, fsSelection=(0x20 if bold else 0x40) | 0x80, xAvgCharWidth=ADV, achVendID="    ", fsType=0,
        yStrikeoutPosition=290, yStrikeoutSize=rule, ulCodePageRange1=1)
    fb.font["OS/2"].recalcUnicodeRanges(fb.font)
    p = fb.font["OS/2"].panose
    p.bFamilyType, p.bSerifStyle, p.bWeight, p.bProportion, p.bContrast, p.bStrokeVariation, p.bArmStyle, p.bLetterForm, p.bMidline, p.bXHeight = 2, 11, 8 if bold else 5, 9, 2, 2, 3, 2, 2, 4
    fb.setupPost(isFixedPitch=1, underlinePosition=-107, underlineThickness=rule)
    head = fb.font["head"]
    head.lowestRecPPEM, head.macStyle, head.fontRevision = 9, int(bold), 3.002
    # Stable timestamps for byte-for-byte rebuilds.
    head.created, head.modified = 3881357682, 3881361600
    head.flags |= 4  # instructions depend on ppem
    fb.font.recalcTimestamp = False
    gasp = fb.font["gasp"] = newTable("gasp"); gasp.version = 1; gasp.gaspRange = {10: 0x000A, 18: 0x000F, 0xFFFF: 0x000A}
    hint.hints(fb.font,cmap,bold)
    return fb
if __name__ == "__main__":
    import extend
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    builders = build(), build(True)
    extend.extend(builders)
    for fb, filename in zip(builders, ("font.ttf", "bold.ttf")):
        fb.font["maxp"].recalc(fb.font)
        fb.save(os.path.join(root, filename))
        print(f"{filename}  {len(fb.font.getGlyphOrder())} glyphs, {len(fb.font.getBestCmap())} characters")
