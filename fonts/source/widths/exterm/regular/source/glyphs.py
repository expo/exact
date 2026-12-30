"""Exterm masters. Coordinates are in the original 9 by 15 cell, y up.

pick(a, b) gives the Regular and Bold values in that order. Both masters
are drawn from the same landmarks. Some letters share construction, some
have separate paths. See pen.py for the tension and outline conventions.
"""
import math
from functools import partial
from types import SimpleNamespace
import pen
from pen import (bar as level, blob, both, clip, flipy, line, mirror,
                 move, outline, poly, rot180, scale, stem as upright)


def design(bold=False):
    def pick(light, dark):
        return dark if bold else light

    G = {}
    def glyph(*chs):
        def add(f):
            for ch in chs: G[ch] = f
            return f
        return add

    def g(ch): return G[ch]()

    XH, CH, DS = 7., 10., -3.
    O = .07
    V, H = pick((1.05, .97), (1.68, 1.36))
    DG = pick(1., 1.55)
    T = pick(.795, .65)
    inset = pick(1., .69)
    L = inset + V / 2
    R = 9 - L
    TOP, BOT, CT = XH + O - H / 2, H / 2 - O, CH + O - H / 2
    DB = DS + BOT
    # Thin only the branch at the join. Leave a little ear on the stem.
    THIN = pick(.62, .95)
    JX,JY,JA,JT = pick((.22, 1.88, 66, (.56, .84)), (.39, 2.28, 67, (.61, .7)))
    HK = pick((.70, .79), (.6, .68))
    AX, EQ = 4.53, 4.03
    DOT = pick(1.85, 2.25)

    stroke = partial(pen.stroke, weights=(V,H))
    def stem(x, a, b, w=V): return upright(x, a, b, w)
    def bar(y, a, b, w=H): return level(y, a, b, w)
    def ring(x0, y0, x1, y1, tx=T, ty=T, wv=V, wh=H):
        return pen.ring(x0, y0, x1, y1, tx, ty, wv, wh)
    def slant(x0, y0, x1, y1, w=DG): return pen.slant(x0,y0,x1,y1,w)
    def zig(*pts, w=DG, cap="bb"): return pen.zig(*pts, w=w, cap=cap)

    def roundel(x0,y0,x1,y1,v,h,t=.62,inside=None):
        """Small counters have their own turning radius, independent of the outside."""
        cx,cy = (x1+x0)/2,(y1+y0)/2
        outer = blob(cx,cy,x1-x0,y1-y0,t)
        inner = blob(cx,cy,x1-x0-2*v,y1-y0-2*h,inside or t)
        return outer + [pen.rev(inner[0])]

    def shoulder(x0,x1):
        xm = (x0 + x1) / 2
        return stroke((x0+JX, TOP-JY, JA, THIN), JT, (xm, TOP, "r"),
                      (T, pick(.74,.63)), (x1, TOP-pick(2.5,2.78), "d"), (x1, 0, "d"))

    def bowl(x0,x1):
        xm = (x0+x1)/2
        return stroke((x0+JX, TOP-JY, JA, THIN), JT, (xm, TOP, "r"),
                      T, (x1, 3.5, "d"), T, (xm, BOT, "l"),
                      JT[::-1], (x0+JX, BOT+JY, 180-JA, THIN))

    def cup(x0,x1, start=XH):
        return stroke((x0, start, "d"), (x0, pick(2.6,2.92), "d"),
                      (pick(.74,.63),T), ((x0+x1)/2, BOT, "r"),
                      JT[::-1], (x1-JX, BOT+JY, JA, THIN))

    # ---- Lowercase ----
    @glyph("a")
    def _():
        barweight = pick(.92, 1.19)
        return (stroke((pick(1.94,1.66), TOP-pick(.17,.31), pick(5,12)), (.47,.68),
                       (4.51, TOP, "r"), (T, pick(.74,.66)), (R, 4.3, "d"), (R, 0, "d"))
                + stroke((R, 3.57, "l", barweight), (4.35, 3.57, "l", barweight),
                         (T,.69), (L-.03, 1.97, "d"), (.69,T), (4.32, BOT, "r"),
                         JT[::-1], (R-JX, BOT+pick(1.88,2.02), JA, THIN)))

    @glyph("b")
    def _(): return stem(L, 0, CH) + bowl(L,R+.03)

    @glyph("c")
    def _():
        reach = pick(2., 2.25)
        return stroke((7.4, XH-reach, "u"), HK, (4.6, TOP, "l"),
                      T, (L-.04, 3.5, "d"), T, (4.6, BOT, "r"), HK[::-1], (7.4, reach, "u"))

    @glyph("d")
    def _(): return mirror(g("b"))

    @glyph("e")
    def _():
        end = ((7.35, .58, 5) if not bold else (7.5, 1.16, 21, 1.28))
        return (stroke((R, 3.25, "u"), (R, pick(4.2,4.), "u"), (pick(.74,.64),T),
                       (4.5, TOP, "l"), T, (L-.04, 3.5, "d"), T, (4.77, BOT, "r"),
                       (pick(.7,.62),.48), end)
                + bar(pick(3.55,3.43), L, 9-inset, pick(.92,1.2)))

    @glyph("f")
    def _():
        return (stroke((3.5, 0, "u"), (3.5, 7.38, "u"), (.72,T), (5.61, CT, "r"),
                       HK[::-1], (7.39, 7.8, "d")) + bar(4.55, inset, 6.28))

    @glyph("g")
    def _(lower_right=None):
        # Upper bowl offset to leave room for the ear. The link has a
        # concave left edge at each end, with two independent white cuts.
        left, right = pick((.98,7.), (.67,7.32))
        bot, top = pick((2.14,.94),(2.27,1.))
        v, h = pick((1.01,.87), (1.51,1.1))
        upper = roundel(left,bot,right,7+O,v,h,pick(.72,.623),pick(.735,.655))
        lower = roundel(inset-.06,DS-O,lower_right or 9.02-inset,top,v,h,pick(.74,.694),pick(.75,.705))
        ear = stroke((6.05, 5.95, 37, THIN), (.57,.72),
                     (pick(7.98,8.42), pick(6.55,6.39), "r", pick(.92,1.24)))
        # The link is a light c. It leaves the bowls at once, so that
        # the white between them runs in to its back.
        w = pick(.76,1.08)
        l = pick(1.33,.98)+w/2
        a, b = bot+h/2, top-h/2
        link = stroke(((left+right)/2,a,"l",h),(3.4,a,"l",h),(.7,.62),(l,pick(1.56,1.68),"d",w),
                      (.62,.7),(3.4,b,"r",h),(4.48,b,"r",h))
        return upper + lower + ear + link

    @glyph("h")
    def _(): return stem(L,0,CH) + shoulder(L,R)

    def footed(hi):
        return (stem(4.5, 0, hi) + bar(hi-H/2, 2., 4.5)
                + bar(H/2, pick(2.,1.67), pick(7.,7.33)))

    def dot(x):
        return blob(x, pick(9.36,9.26), pick(1.83,2.15), pick(1.62,1.96), .71)

    @glyph("i")
    def _(): return footed(XH) + dot(4.5)

    @glyph("j")
    def _():
        x = pick(6.4,6.76)
        return (stroke((x,XH,"d"), (x,-.32,"d"), (.72,T), (4.06,DB,"l"),
                       (T,.74), (1.56,-.64,"u"), (1.56,.26,"u"))
                + bar(XH-H/2, pick(4.,3.86), x) + dot(x))

    def fork(top, crotch, y, reach, w):
        """The arms of k and K: a plain < pushed into the stem.

        crotch, y is the white corner between the arms and reach their
        outer corner on the line. The outside edges run straight on to
        the stem, so the join is as deep as the arms make it. The arms
        are cut level, as in x, with the very point taken off.
        """
        nick = pick(.16,.2)            # height of the little upright at the tip
        def arm(end):
            dx, dy = reach-crotch, end-y
            cut = w*math.hypot(dx,dy)/abs(dy)
            return (reach-cut,end), (L, y+(L-crotch+cut)*dy/dx)
        (a,b),(c,d) = arm(top), arm(0.)
        k = 1-nick/(top-y)
        return poly((crotch,y),(reach,y+(top-y)*k),(reach,top),a,b,d,c,(reach,0.),(reach,y*(1-k)))

    @glyph("k")
    def _():
        return stem(L,0,CH) + fork(XH,pick(2.83,3.36),pick(3.56,3.55),pick(7.95,8.32),pick(.94,1.4))

    @glyph("l")
    def _(): return footed(CH)

    @glyph("m")
    def _():
        w, hw = pick((.955,.91),(1.41,1.22))
        x = pick(.9,.53) + w/2
        y = XH+O-hw/2
        def hump(left,right,foot):
            return stroke((left+pick(.11,.28),pick(5.27,4.79),63,pick(.54,.78)),
                          (.52,pick(.735,.65)), ((left+right)/2+.11,y,"r",hw),
                          (pick(.8,.69),.68), (right,pick(4.88,4.54),"d",w), (right,foot,"d",w))
        return stem(x,0,XH,w) + hump(x,4.5,pick(1.05,.35)) + hump(4.5,9-x,0)

    @glyph("n")
    def _(): return stem(L,0,XH) + shoulder(L,R)

    @glyph("o")
    def _(): return ring(inset-.05,-O,9.05-inset,XH+O)

    @glyph("p")
    def _(): return stem(L,DS,XH) + bowl(L,R+.03)

    @glyph("q")
    def _(): return mirror(g("p"))

    @glyph("r")
    def _():
        x = pick(2.55,2.47)
        return (stroke((pick(1.04,.77),TOP-.05,"r",pick(.9,1.26)), (.62,.61),
                       (x,pick(5.2,4.72),"d"), (x,0,"d"))
                + stroke((x+JX,TOP-JY,JA,THIN), JT, (5.2,TOP,"r"),
                         HK[::-1], (7.43,pick(4.88,4.66),"d")))

    @glyph("s")
    def _():
        # The small s keeps the very broad, nearly level middle of the bitmap.
        w = pick(1.035,1.52)
        return stroke((7.34,5.1,"u",w), HK, (4.51,TOP,"l"), (.775,.67), (1.62,5.14,"d",w),
                      (pick(.388,.363),pick(.388,.363)), (7.42,1.9,"d",w),
                      (.67,.775), (4.45,BOT,"l"), HK[::-1], (1.56,1.97,"u",w))

    @glyph("t")
    def _():
        return (stroke((3.5,9.06,"d"), (3.5,2.64,"d"), (.74,T), (5.6,BOT,"r"),
                       HK[::-1], (7.42,2.1,"u")) + bar(XH-H/2,inset,7.11))

    @glyph("u")
    def _():
        if bold: return cup(L,R) + stem(R,0,XH)
        return cup(L,6.55) + stroke((6.55,XH,"d"), (6.55,1.8,"d"),
                                     (.6,.62), (8.,H/2-.02,"r",.9))

    def vee(cap):
        # The opening strokes stand nearly upright, then incline.
        if cap:
            if bold:
                half = outline((.63,10), (2.3,10), (2.4,7.45,3.09,5.92,4.5,1.83),
                               (4.5,0.), (3.62,0.), (1.39,5.85,.76,7.,.63,10))
            else:
                half = outline((.96,10), (2.02,10), (2.15,7.69,2.83,6.06,4.5,1.39),
                               (4.5,0.), (3.98,0.), (1.88,5.66,1.11,7.28,.96,10))
        elif bold:
            half = outline((.59,7.), (2.3,7.), (2.56,5.19,3.32,3.99,4.5,1.63),
                           (4.5,0.), (3.68,0.), (1.87,3.27,.84,5.18,.59,7.))
        else:
            half = outline((.94,7.), (2.02,7.), (2.45,5.34,3.17,4.04,4.5,1.2),
                           (4.5,0.), (4.02,0.), (2.66,2.85,1.39,5.15,.94,7.))
        return half + mirror(half)

    @glyph("v")
    def _(): return vee(False)

    def double_u(top,mid):
        # The little middle grows out of the inside of each scoop. Control
        # the return on both sides so it joins the upright tangentially.
        if bold:
            half = outline((.55,top),(1.95,top),(1.95,2.62),
                           (1.95,1.46,2.17,1.12,2.62,1.12),
                           (3.34,1.12,3.87,2.03,3.87,3.29),
                           (3.87,mid),(4.5,mid),(4.5,1.46),
                           (4.19,.44,3.52,-O,2.53,-O),
                           (1.19,-O,.55,.8,.55,2.59))
        else:
            half = outline((.95,top),(1.91,top),(1.91,2.4),
                           (1.91,1.25,2.15,.81,2.71,.81),
                           (3.56,.81,4.07,1.76,4.07,3.07),
                           (4.07,mid),(4.5,mid),(4.5,1.42),
                           (4.16,.41,3.56,-O,2.61,-O),
                           (1.49,-O,.95,.71,.95,2.42))
        return half + mirror(half)

    @glyph("w")
    def _(): return double_u(XH,5.)

    @glyph("x")
    def _():
        x = pick(1.62,1.6)
        return (line(x,XH,9-x,0,DG,"hh")
                + line(9-x,XH,x,0,pick(.97,1.43),"hh"))

    @glyph("y")
    def _():
        a, b = pick((1.66,7.12), (1.55,7.35))
        return (cup(a,b) + stroke((b,XH,"d"), (b,.13,"d"), (pick(.69,.65),pick(.79,.65)),
                                  (4.26,DB,"l"), (pick(.73,.65),.61),
                                  (pick(1.84,1.6),-1.21,"u")))

    def run(x0,y0,x1,y1,w=DG,down=.12,up=.12):
        """A diagonal between bars, specified at the two outside corners."""
        k = w
        for _ in range(30): k = w / math.sin(math.atan2(y1-y0,x1-k-x0))
        m = (x1-k-x0)/(y1-y0)
        return clip(slant(x0-m*down,y0-down,x1-k+m*up,y1+up,w),x0=x0,x1=x1)

    def zed(top):
        return (bar(top-H/2,inset,9-inset) + bar(H/2,inset,9-inset)
                + run(inset,H,9-inset,top-H, pick(1.,1.44)))

    @glyph("z")
    def _(): return zed(XH)

    # ---- Capitals ----
    @glyph("A")
    def _():
        # Roof run-in. Adjust the pitch and point for the heavier master.
        u,v = pick((3.3,8.447),(3.28,8.08))
        a = stroke((L,0,"u"), (L,4.7,"u"), (.695,.76),
                   (u,v,46,DG), (5.2,v+(5.2-u)*math.tan(math.radians(46)),46,DG), cap="bh")
        return clip(both(a),y1=CH) + bar(pick(3.55,3.47),L,R)

    @glyph("B")
    def _():
        m = 5.45
        r = pick(.66,.63)
        w = pick(1.02,1.59)
        h = pick(.92,1.27)
        return (stem(L,0,CH)
                + stroke((L,CH-H/2,"r"),(4.06,CH-H/2,"r"),r,(7.1,7.68,"d",w),
                         r,(4.06,m,"l",h),(L,m,"l",h))
                + stroke((3.99,m,"r",h),(4.25,m,"r",h),r,(R,2.87,"d",w),
                         r,(4.1,H/2,"l"),(L,H/2,"l")))

    @glyph("C")
    def _():
        return stroke((7.42,7.69,"u"),HK,(4.6,CT,"l"), (T,pick(.84,.75)),
                      (L-.03,5,"d"), (pick(.84,.75),T), (4.6,BOT,"r"), HK[::-1], (7.42,2.31,"u"))

    @glyph("D")
    def _():
        side = pick(.72,.63),pick(.79,.7)
        return stem(L,0,CH) + stroke((L,CH-H/2,"r"),(3.6,CH-H/2,"r"),side,
                                     (R+.02,5,"d"),side[::-1],(3.6,H/2,"l"),(L,H/2,"l"))

    @glyph("E")
    def _(): return g("F") + bar(H/2,L,8.95-inset)

    @glyph("F")
    def _(): return stem(L,0,CH) + bar(CH-H/2,L,8.95-inset) + bar(5.47,L,pick(6.24,6.57))

    @glyph("G")
    def _():
        return (stroke((7.38,7.75,"u"), HK, (4.6,CT,"l"), (T,pick(.84,.76)),
                       (L-.03,5,"d"), (pick(.84,.76),T), (4.5,BOT,"r"), (T,pick(.76,.69)),
                       (R,2.88,"u"), (R,4.55+H/2,"u")) + bar(4.55,pick(4.9,4.65),R))

    @glyph("H")
    def _(): return stem(L,0,CH) + stem(R,0,CH) + bar(5.48,L,R)

    @glyph("I")
    def _(): return footed(CH) + bar(CH-H/2,pick(2.,1.67),pick(7.,7.33))

    @glyph("J")
    def _():
        x = pick(6.1,6.06)
        return (stroke((x,CH-.2,"d"),(x,2.74,"d"), (.74,T), (3.7,BOT,"l"),
                       HK[::-1],(1.51,2.22,"u")) + bar(CH-H/2,3.89,8.16))

    @glyph("K")
    def _():
        return stem(L,0,CH) + fork(CH,pick(2.73,3.28),pick(5.32,5.3),pick(8.05,8.42),pick(.97,1.46))

    @glyph("L")
    def _(): return stem(L,0,CH) + bar(H/2,L,8.95-inset)

    @glyph("M")
    def _():
        if bold:
            half = outline((.56,0.),(.56,10.),(2.04,10.),(2.04,9.27),
                           (2.99,8.38,4.03,7.38,4.5,6.26),
                           (4.5,3.7),(3.81,3.7),(3.81,4.57),
                           (3.81,5.62,3.28,6.37,2.04,7.52),(2.04,0.))
            return half + mirror(half)
        w,x = .97,1.435
        diag = clip(slant(.4,9.55,4.18,3.48,.91),x0=x)
        return stem(x,0,CH,w) + stem(9-x,0,CH,w) + both(diag)

    @glyph("N")
    def _():
        return (stem(L,0,CH) + stem(R,0,CH)
                + line(L,pick(8.75,8.63),R,pick(1.25,1.37),pick(.95,1.37),"vv"))

    @glyph("O")
    def _(): return ring(inset-.05,-O,9.05-inset,CH+O,T,pick(.855,.773))

    @glyph("P")
    def _():
        turn = pick((.775,.75),(.72,.69))
        return stem(L,0,CH) + stroke((L,CH-H/2,"r"),(4.94,CH-H/2,"r"),
                                     turn,(R+.02,7.49,"d"),turn[::-1],(4.94,5.31,"l"),(L,5.31,"l"))

    @glyph("Q")
    def _():
        # The old Bold tail exits earlier, in the cell rather than below.
        tail = (stroke((3.61,3.23,-43,1.21),(5.48,1.487,-43,1.226),
                       (.51,.56),(8.34,-.09,-7,1.19)) if bold else
                stroke((3.54,2.76,-50,.94),(5.29,.67,-50,.98),
                       (.53,.57),(8.04,-1.48,-10,.91)))
        return g("O") + tail

    @glyph("R")
    def _(): return g("P") + line(3.77,5.31,pick(7.42,7.35),0,DG,"hh")

    def ess(y0,y1,sign=False):
        # Swing through a single inflection. The lower bowl takes a little
        # more of the height, the ends curl only enough to turn upright.
        mid = (y0+y1)/2+.16
        a = (y1-y0)/2
        v = V-pick(.045,.11) if sign else V
        h = H-pick(.046,.12) if sign else H
        t = pick(.725,.673)
        flow = pick((.352,.432),(.342,.394))
        return stroke((7.35,y1-pick(1.87,1.8),"u",v),HK,(4.51,y1,"l",h),
                      (t,.64),(1.62,mid+a*.50,"d",v),flow,(7.42,mid-a*.515,"d",v),
                      (.64,t),(4.46,y0,"l",h),HK[::-1],(1.55,y0+1.91,"u",v))

    @glyph("S")
    def _(): return ess(BOT,CT)

    @glyph("T")
    def _(): return stem(4.5,0,CH) + bar(CH-H/2,inset,9-inset)

    @glyph("U")
    def _():
        t = pick(.755,.65)
        return stroke((L,CH,"d"),(L,3.05,"d"),(t,T),(4.5,BOT,"r"),
                      (T,t),(R,3.05,"u"),(R,CH,"u"))

    @glyph("V")
    def _(): return vee(True)

    @glyph("W")
    def _():
        if not bold: return double_u(CH,6.1)
        # 9x15B has a fork in the middle of W, and two upright feet.
        half = outline((.56,10.),(2.04,10.),(2.04,2.44),
                       (2.04,2.22,2.05,2.09,2.08,1.96),
                       (3.43,3.06,3.81,3.56,3.81,4.92),
                       (3.81,6.11),(4.5,6.11),(4.5,2.91),
                       (3.92,1.83,2.27,-O,1.53,-O),
                       (.69,-O,.56,.64,.56,2.37))
        return half + mirror(half)

    def shoulders():
        # X and Y start with the same two upright shoulders as in 9x15.
        if bold:
            return outline((.65,10),(2.37,10),(2.37,8.36,2.81,7.96,5.32,5.),
                           (3.68,5.), (1.23,7.66,.65,8.01,.65,10))
        return outline((.98,10),(2.05,10),(2.05,8.44,2.5,8.03,5.13,5.),
                       (3.87,5.),(1.56,7.62,.98,8.13,.98,10))

    @glyph("X")
    def _():
        arm = shoulders()
        return arm + mirror(arm) + flipy(arm,5.) + rot180(arm)

    @glyph("Y")
    def _():
        if bold:
            half = outline((.65,10.), (2.37,10.), (2.37,8.46,2.82,7.91,4.5,5.99),
                           (4.5,0.), (3.66,0.), (3.66,4.73),
                           (3.66,4.93,3.61,4.99,3.42,5.2),
                           (1.2,7.66,.65,8.01,.65,10.))
        else:
            half = outline((.98,10.), (2.05,10.), (2.05,8.46,2.56,8.,4.5,5.75),
                           (4.5,0.), (3.975,0.), (3.975,4.8),
                           (3.975,4.93,3.94,4.99,3.81,5.14),
                           (1.56,7.74,.98,8.15,.98,10.))
        return half + mirror(half)

    @glyph("Z")
    def _(): return zed(CH)

    # ---- Figures ----
    @glyph("0")
    def _():
        return ring(inset+.03,-O,8.97-inset,CH+O,pick(.525,.5),pick(.69,.655))

    def dotted():
        return g("0") + blob(4.5,5.,pick(1.84,2.05),pick(1.98,2.24),.665)

    @glyph("1")
    def _():
        # Carry the diagonal right to the corner of the stem.
        if bold:
            flag = outline((3.66,10.),(.998,7.56),(2.05,6.41),(3.66,7.88),
                           (3.66,0.),(5.34,0.),(5.34,10.))
        else:
            flag = outline((3.975,10.),(1.227,7.51),(1.904,6.764),(3.975,8.64),
                           (3.975,0.),(5.025,0.),(5.025,10.))
        return flag + bar(H/2,pick(1.2,1.02),pick(7.8,7.98))

    @glyph("2")
    def _():
        # Draw the diagonal and its run into the foot as one path.
        if bold:
            return outline((.74,7.4),(.86,9.07,2.15,10.07,4.57,10.07),
                           (6.95,10.07,8.18,9.08,8.18,7.48),
                           (8.18,6.32,7.65,5.61,6.26,4.26),(3.27,1.36),(8.31,1.36),
                           (8.31,0),(.7,0),(.7,1.32),(5.,5.57),
                           (6.11,6.67,6.48,7.02,6.48,7.57),
                           (6.48,8.38,5.83,8.72,4.49,8.72),
                           (3.07,8.72,2.49,8.2,2.39,7.25))
        return outline((1.04,7.57),(1.1,9.4,2.07,10.07,4.5,10.07),
                       (6.89,10.07,7.96,9.3,7.96,7.71),
                       (7.96,6.77,7.47,6.02,6.17,4.67),(2.62,.97),(8.,.97),
                       (8.,0),(1.,0),(1.,.94),(5.49,5.41),
                       (6.59,6.5,6.91,7.04,6.91,7.65),
                       (6.91,8.71,6.24,9.1,4.5,9.1),
                       (2.72,9.1,2.16,8.79,2.07,7.53))

    @glyph("3")
    def _():
        y = pick(5.5,5.58)
        return (bar(CH-H/2,inset,9-inset) + run(3.64,y+H/2,9-inset,CH-H,down=.3)
                + stroke((3.64,y,"r"),(4.7,y,"r"),(.76,T),(R,2.97,"d"),
                         T,(4.5,BOT,"l"),HK[::-1],(1.54,2.26,"u")))

    @glyph("4")
    def _():
        x = pick(6.4,6.3)
        return (stem(x,0,CH) + bar(3.48,inset,9-inset)
                + clip(slant(inset-.05,3.48+H/2-.055,x-V/2-.16,CH,DG),x0=inset,x1=x))

    @glyph("5")
    def _():
        # Straight back, then the same little notch as in n. The bottom
        # opens as it approaches the end of the stroke.
        if bold:
            return outline((1.04,10.),(8.,10.),(8.,8.64),(2.58,8.64),(2.58,6.35),
                           (3.1,6.84,3.83,7.05,4.91,7.05),
                           (7.22,7.05,8.3,5.82,8.3,3.57),
                           (8.3,1.13,7.05,-.07,4.42,-.07),
                           (1.93,-.07,.89,.82,.63,2.49),(2.23,2.7),
                           (2.44,1.75,2.97,1.28,4.44,1.28),
                           (6.02,1.28,6.61,1.91,6.61,3.55),
                           (6.61,5.14,6.08,5.74,4.39,5.74),
                           (3.31,5.74,2.78,5.48,2.34,4.86),(1.04,4.86))
        return outline((1.15,10.),(7.79,10.),(7.79,9.03),(2.17,9.03),(2.17,6.02),
                       (2.74,6.68,3.48,6.96,4.75,6.96),
                       (7.2,6.96,8.01,6.1,8.01,3.49),
                       (8.01,.83,7.09,-.07,4.39,-.07),
                       (2.04,-.07,1.12,.55,.94,2.24),(1.96,2.35),
                       (2.1,1.26,2.64,.9,4.39,.9),
                       (6.45,.9,6.96,1.44,6.96,3.46),
                       (6.96,5.53,6.44,6.,4.48,6.),
                       (3.15,6.,2.49,5.7,2.1,4.92),(1.15,4.92))

    @glyph("6")
    def _():
        y = pick(5.89,5.92)
        start = ((7.39,7.99,"u",1.53),(.53,.69),(4.74,CT,"l")) if bold else (
                (7.04,CH-H/2,"l"),(5.2,CH-H/2,"l"))
        return stroke(*start,(pick(.7,.64),.73),(L,5.23,"d"),(L,3.17,"d"), T,(4.5,BOT,"r"),
                      T,(R+.02,3.16,"u"), T,(4.55,y,"l"), JT[::-1],(L+JX,y-JY,180+JA,THIN))

    @glyph("7")
    def _():
        # The angle steepens below the crossbar and the foot settles upright.
        if bold:
            return outline((.69,10.),(8.31,10.),(8.31,8.74),
                           (6.44,6.,4.42,2.92,4.27,0.),(2.52,0.),
                           (2.68,3.21,4.58,6.1,6.4,8.64),(.69,8.64))
        return outline((1.,10.),(8.,10.),(8.,9.07),
                       (6.2,6.02,4.14,2.64,3.88,0.),(2.74,0.),
                       (3.05,2.9,4.99,6.05,6.82,9.03),(1.,9.03))

    @glyph("8")
    def _():
        v, h = pick((1.035,.96),(1.59,1.32))
        mid = 5.4
        return (roundel(inset+.33,mid-h/2,8.67-inset,CH+O,v,h,.593,.628)
                + roundel(inset-.03,-O,9.03-inset,mid+h/2,v,h,.612,.65))

    @glyph("9")
    def _(): return rot180(g("6"))

    # ---- ASCII signs ----
    @glyph("!")
    def _():
        lo,hi = pick((.47,.57),(.71,.91))
        return (poly((4.5-hi,10.32),(4.5-lo,3.21),(4.5+lo,3.21),(4.5+hi,10.32))
                + blob(4.5,DOT/2,DOT))

    def tick(x):
        v = pick(1.08,1.61)/2
        return poly((x-v,10.18),(x-v*.84,7.),(x+v*.84,7.),(x+v,10.18))

    @glyph('"')
    def _(): return tick(2.93) + tick(6.07)

    @glyph("#")
    def _():
        v,h = pick((.865,.814),(1.28,1.13))
        d = pick(1.76,1.72)
        start = pick(1.16,.7)
        return (stem(4.5-d,.99,9.05,v) + stem(4.5+d,.99,9.05,v)
                + bar(6.55,start,9-start,h) + bar(3.49,start,9-start,h))

    @glyph("$")
    def _():
        return ess(BOT+.06,CT-1.,True) + stem(4.5,-1.06,10.19,pick(.74,.96))

    @glyph("%")
    def _():
        v,h = pick((.825,.8),(1.05,1.04))
        eye = roundel(pick(.78,.43),5.89,pick(3.89,3.97),CH+O,v,h,.596,.613)
        x = pick(1.6,1.47)
        return eye + rot180(eye) + line(9-x,CH,x,0,pick(.89,1.32),"hh")

    @glyph("&")
    def _():
        # Two white loops. Cross the descending stroke high on the left
        # and well clear of its end on the baseline.
        w, h, t = pick((.98,.92,.846),(1.4,1.245,1.16))
        a = pick(7.56,7.49)
        return stroke((a,0,131,w),(3.69,4.49,131,w),(.52,.65),
                      (pick(1.69,1.4),7.79,"u",w),(.706,.686),
                      (3.32,CH+O-h/2,"r",h),(.668,.664),
                      (pick(5.07,5.32),7.99,"d",w),(.65,.59),
                      (3.,5.14,217,t),(.56,.67),(L-.04,2.61,"d",w),
                      (.704,.76),(3.45,h/2-O,"r",h),(.60,.50),
                      (pick(6.3,6.3),pick(2.42,2.5),59,pick(.92,1.26)),
                      (pick(7.42,7.46),pick(4.28,4.43),59,pick(.92,1.26)),cap="hh")

    @glyph("'")
    def _(): return tick(4.5)

    @glyph("(")
    def _():
        if bold:
            return outline((4.97,11.),(3.51,9.4,2.78,7.41,2.78,5.),
                           (2.78,2.59,3.51,.6,4.97,-1.),(6.73,-1.),
                           (5.16,.92,4.39,2.75,4.39,5.),
                           (4.39,7.25,5.16,9.08,6.73,11.))
        return outline((5.36,11.),(3.87,9.18,3.09,7.33,3.09,5.),
                       (3.09,2.67,3.87,.82,5.36,-1.),(6.55,-1.),
                       (4.96,.94,4.15,2.81,4.15,5.),
                       (4.15,7.19,4.96,9.06,6.55,11.))

    @glyph(")")
    def _(): return mirror(g("("))

    @glyph("*")
    def _():
        # Six spokes. The bitmap Bold changes the orientation, and sits
        # down with the operators instead of beside the high quotes.
        cy = pick(6.5,4.7)
        sp = []
        for deg in pick((90,30,150),(0,60,120)):
            length = pick(3.41 if deg==90 else 3.55,3.61 if deg==0 else 3.31)
            v = pick(.874,1.25)
            dx,dy = pen.unit(deg)
            for sign in (-1,1):
                a,b = sign*dx,sign*dy
                sp += stroke((4.5,cy,deg,pick(.66,.89)),
                             (4.5+length*a,cy+length*b,deg,v))
        return sp

    @glyph("+")
    def _(): return g("-") + stem(4.5,AX-3.43,AX+3.43,pick(1.04,1.52))

    def comma(x,y,quote=False):
        # In one contour, the right edge of the dot becomes the tail.
        # Compared with the stop, most of the extra width is on the right.
        if bold:
            shape = outline((-1.1,0),(-1.1,.78,-.72,1.1,.03,1.1),
                            (.89,1.1,1.15,.73,1.15,-.15),
                            (1.15,-1.67,.48,-2.99,-.39,-3.8),
                            (-1.33,-3.15),(-.75,-2.47,-.35,-1.8,-.24,-1.05),
                            (-.84,-.99,-1.1,-.72,-1.1,0))
        else:
            shape = outline((-.91,0),(-.91,.65,-.63,.93,0,.93),
                            (.71,.93,.97,.62,.97,-.12),
                            (.97,-1.42,.5,-2.61,-.43,-3.64),
                            (-1.12,-3.13),(-.58,-2.39,-.17,-1.59,-.08,-.88),
                            (-.66,-.85,-.91,-.59,-.91,0))
        if quote: shape = scale(shape,.924,pick(.861,.82),cx=0)
        return move(shape,x,y)

    @glyph(",")
    def _(): return comma(4.55,DOT/2)

    @glyph("-","−")
    def _(): return bar(AX,inset+.045,8.955-inset)

    @glyph(".")
    def _(): return blob(4.5,DOT/2,DOT)

    @glyph("/")
    def _(): return line(7.45,10.39,1.55,-.39,pick(1.,1.47),"hh")

    @glyph("\\")
    def _(): return mirror(g("/"))

    @glyph(":")
    def _(): return g(".") + blob(4.5,6.,DOT)

    @glyph(";")
    def _(): return g(",") + blob(4.55,6.,DOT)

    @glyph("<")
    def _(): return zig((6.8,AX+4.2),(2.35,AX),(6.8,AX-4.2), w=pick(1.,1.48))

    @glyph(">")
    def _(): return mirror(g("<"))

    @glyph("=")
    def _(): return bar(EQ+1.5,inset+.045,8.955-inset) + bar(EQ-1.5,inset+.045,8.955-inset)

    @glyph("?")
    def _():
        return (stroke((1.6,7.7,"u"),HK,(4.5,CT,"r"),(.762,.62),
                       (7.4,7.5,"d"),(.4,.42),(4.5,3.65,"d"),(4.5,pick(3.,3.39),"d"))
                + blob(4.5,DOT/2,DOT))

    @glyph("@")
    def _():
        w,h = pick((.91,.884),(1.29,1.17))
        outer = pick(.79,.45)
        r = 9-outer-w/2
        t = pick(.703,.648)
        k = pick(.836,1.088)
        return (stroke((r,3.,"u",w),(r,6.87,"u",w),(.68,t),(4.52,CH+O-h/2,"l",h),
                       (t,.78),(9-r,5.,"d",w),(.78,t),(4.63,h/2-O,"r",h),
                       (pick(7.06,7.29),h/2-O,"r",h))
                + stroke((r,6.61,"l",k),(5.42,6.61,"l",k),(.716,.699),
                         (pick(3.51,3.67),5.,"d",w),(.68,.7),(5.27,3.38,"r",k),
                         (.72,.55),(r-.22,4.82,61,pick(.55,.743))))

    @glyph("[")
    def _():
        x = pick(3.6,3.41)
        return stem(x,-1.,11.) + bar(11-H/2,x,7.) + bar(-1+H/2,x,7.)

    @glyph("]")
    def _(): return mirror(g("["))

    @glyph("^")
    def _(): return zig((1.5,6.5),(4.5,9.6),(7.5,6.5),w=pick(.96,1.36))

    @glyph("_")
    def _(): return bar(-.66,.5,8.5)

    @glyph("`")
    def _(): return grave(4.5,8.35)

    @glyph("{")
    def _():
        # Each half thins into the nose, and the two part early.
        if bold:
            upper = outline((7.6,11.),(6.71,11.),(4.86,11.,4.02,10.39,4.02,8.6),
                            (4.02,7.28),(4.02,6.06,3.62,5.56,2.32,5.53),
                            (2.32,5.),(4.12,5.),(5.12,5.4,5.58,6.1,5.58,7.28),
                            (5.58,8.6),(5.58,9.46,5.86,9.71,6.82,9.71),(7.6,9.71))
        else:
            upper = outline((7.64,11.),(6.67,11.),(4.93,11.,4.24,10.39,4.24,8.71),
                            (4.24,7.36),(4.24,5.98,3.82,5.43,2.47,5.4),
                            (2.47,5.),(3.98,5.),(4.92,5.42,5.24,6.13,5.24,7.36),
                            (5.24,8.76),(5.24,9.8,5.56,10.06,6.68,10.06),(7.64,10.06))
        return upper + flipy(upper,5.)

    @glyph("|")
    def _(): return stem(4.5,-1.16,11.16)

    @glyph("}")
    def _(): return mirror(g("{"))

    def wave(y,k=1.,w=None):
        w = w or pick(.92,1.24)
        return stroke((1.39,y-.91*k,82,w),(.66,.62),(3.05,y+.81*k,"r",w),
                      (.436,.436),(5.95,y-.81*k,"r",w),(.62,.66),(7.61,y+.91*k,82,w))

    @glyph("~")
    def _(): return wave(8.5)

    # ---- Marks ----
    def acute(x,y,cap=False):
        # The capital marks sit entirely above the full-height capitals.
        if cap:
            v,d = pick((.89,1.88),(1.24,2.09))
            return poly((x-.57*d,y+.18),(x-.57*d+v,y+.18),
                        (x+.8*d,13.12),(x+.8*d-v*1.49,13.12))
        return stroke((x-1.,y,48,pick(.858,1.16)),
                      (x+1.16,y+2.38,48,pick(1.06,1.45)))

    def grave(x,y,cap=False): return mirror(acute(x,y,cap),x)

    def circ(x,y,cap=False):
        d = pick(1.96,2.12)
        h = (pick(1.85,1.72) if cap else 2.1)
        return zig((x-d,y+.3),(x,y+h),(x+d,y+.3),w=pick(.92,1.19))

    def dots(x,y,cap=False):
        d,w = pick((1.58,1.49),(1.67,1.79))
        return blob(x-d,y+.85,w) + blob(x+d,y+.85,w)

    def tilde(x,y,cap=False):
        a = scale(wave(0.,pick(.8,.75),pick(1.055,1.355)),.856,.878)
        return move(a,x-4.5,y+1.03)

    def halo(y):
        r = pick(1.57,1.68)
        return roundel(4.5-r,y,4.5+r,y+2*r,pick(.823,1.02),pick(.799,.979),.607,.62)

    def cedilla(x):
        # Slender neck, round return and a short, open terminal.
        if bold:
            hook = outline((-.18,.27),(-.64,-1.29),(.47,-1.26,.78,-1.41,.78,-1.84),
                           (.78,-2.2,.46,-2.32,-.04,-2.32),(-.51,-2.32,-.93,-2.22,-1.28,-2.04),
                           (-1.53,-2.82),(-1.12,-3.05,-.56,-3.16,.1,-3.16),
                           (1.24,-3.16,1.92,-2.71,1.92,-1.85),
                           (1.92,-1.06,1.37,-.68,.53,-.63),(.88,.27))
        else:
            hook = outline((-.11,.2),(-.56,-1.21),(.43,-1.18,.86,-1.36,.86,-1.86),
                           (.86,-2.29,.49,-2.46,-.09,-2.46),(-.5,-2.46,-.91,-2.35,-1.24,-2.14),
                           (-1.49,-2.81),(-1.12,-3.04,-.62,-3.16,-.05,-3.16),
                           (1.06,-3.16,1.7,-2.72,1.7,-1.85),
                           (1.7,-1.16,1.23,-.73,.38,-.63),(.68,.2))
        return move(hook,x)

    marks = [(acute,"áéóú íý"),(grave,"àèòù ì "),(circ,"âêôû î "),(dots,"äëöü ïÿ"),(tilde,"ã õ ñ  ")]
    for mark,chars in marks:
        for ch,base in zip(chars,"aeouniy"):
            if ch == " ": continue
            x = {"u":pick(4.13,4.5),"y":4.39}.get(base,4.5)
            fn = (lambda: footed(XH)) if base == "i" else G[base]
            G[ch] = lambda fn=fn,mark=mark,x=x: fn()+mark(x,8.28)
            if ch != "ÿ":
                x = 4.5 + (base == "a")*{acute:.22,grave:-.22}.get(mark,0)
                G[ch.upper()] = lambda fn=G[base.upper()],mark=mark,x=x: fn()+mark(x,10.88,True)

    @glyph("å")
    def _(): return g("a") + halo(8.)

    @glyph("Å")
    def _(): return g("A") + halo(pick(9.94,9.91))

    @glyph("ç")
    def _(): return g("c") + cedilla(4.35)

    @glyph("Ç")
    def _(): return g("C") + cedilla(4.35)

    # ---- Joined letters and stroked rounds ----
    @glyph("ß")
    def _():
        # One continuous stroke following the open top into the lower S.
        # Both masters use the clear, unspurred stem of the bold bitmap.
        if bold:
            return outline((.94,0.),(.94,6.92),(.94,9.05,2.01,10.07,4.25,10.07),
                           (6.33,10.07,7.4,9.13,7.4,7.69),
                           (7.4,6.35,5.44,5.76,5.44,5.14),
                           (5.44,4.53,8.21,4.42,8.21,2.21),
                           (8.21,.78,7.12,-.07,5.35,-.07),(4.51,-.07,4.14,.0,3.57,.17),
                           (3.81,1.48),(4.33,1.35,4.69,1.3,5.27,1.3),
                           (6.1,1.3,6.53,1.59,6.53,2.18),
                           (6.53,3.36,3.76,3.61,3.76,5.07),
                           (3.76,6.31,5.77,6.73,5.77,7.65),
                           (5.77,8.33,5.24,8.72,4.27,8.72),
                           (3.06,8.72,2.59,8.21,2.59,6.88),(2.59,0.))
        return outline((1.34,0.),(1.34,7.14),(1.34,9.24,2.19,10.07,4.38,10.07),
                       (6.24,10.07,7.18,9.28,7.18,7.85),
                       (7.18,6.38,4.97,5.81,4.97,5.05),
                       (4.97,4.23,7.91,4.06,7.91,2.05),
                       (7.91,.68,6.92,-.07,5.17,-.07),
                       (4.5,-.07,4.04,-.01,3.57,.13),
                       (3.74,1.07),(4.22,.95,4.61,.9,5.13,.9),
                       (6.3,.9,6.86,1.21,6.86,2.01),
                       (6.86,3.37,3.9,3.56,3.9,5.03),
                       (3.9,6.3,6.14,6.88,6.14,7.85),
                       (6.14,8.71,5.56,9.1,4.35,9.1),
                       (2.92,9.1,2.39,8.64,2.39,7.1),(2.39,0.))

    @glyph("ø")
    def _(): return g("o") + line(7.75,7.9,1.25,-.9,pick(.82,1.13))

    @glyph("Ø")
    def _(): return g("O") + line(7.75,10.9,1.25,-.9,pick(.84,1.16))

    @glyph("’")
    def _(): return comma(4.66,9.38,True)

    @glyph("‘")
    def _(): return rot180(g("’"),4.5,8.26)

    @glyph("”")
    def _(): return comma(3.01,9.38,True) + comma(6.35,9.38,True)

    @glyph("“")
    def _(): return rot180(g("”"),4.5,8.26)

    @glyph("æ")
    def _():
        w,h = pick((.93,.892),(1.34,1.18))
        l = pick(.72,.43)+w/2
        r = 9-l
        ct,cb = XH+O-h/2,h/2-O
        mid = 3.55
        return (stroke((pick(1.24,.91),ct-.1,6,h),(.48,.5),(2.44,ct,"r",h),
                       (.76,.72),(4.5,4.85,"d",w),(4.5,2.12,"d",w),(.73,.76),
                       (6.34,cb,"r",h),(.65,.51),(8.03,cb+.11,8,h))
                + stroke((4.5,4.9,"u",w),(.69,.75),(6.28,ct,"r",h),(.75,.69),
                         (r,4.85,"d",w),(r,3.19,"d",w)) + bar(mid,2.91,r+w/2,h)
                + stroke((2.97,mid,"l",h),(.75,.69),(l,1.97,"d",w),(.69,.75),
                         (2.63,cb,"r",h),(.75,.56),(4.32,2.,62,pick(.56,.77))))

    @glyph("œ")
    def _():
        w,h = pick((.93,.9),(1.35,1.19))
        l = pick(.7,.42)+w/2
        r = 9-l
        ct,cb = XH+O-h/2,h/2-O
        t = pick(.762,.681)
        return (roundel(l-w/2,-O,4.53+w/2,XH+O,w,h,pick(.777,.693),pick(.793,.734))
                + stroke((r,3.21,"u",w),(r,4.91,"u",w),(.69,t),(6.32,ct,"l",h),
                         (t,.69),(4.53,4.86,"d",w),(4.53,2.14,"d",w),(.73,t),
                         (6.35,cb,"r",h),(.65,.51),(8.02,cb+.11,8,h)) + bar(3.55,4.53,r+w/2,h))

    @glyph("Æ")
    def _():
        w = pick(.99,1.45)
        x = 4.6
        l = pick(.75,.54)+w/2
        return (stroke((l,0,"u",w),(l,7.31,"u",w),(.715,T),(3.4,CH-H/2,"r"),
                       (9-l+w/2,CH-H/2,"r"))
                + stem(x,0,CH-.3,w) + bar(5.35,x,7.52) + bar(H/2,x,9-l+w/2)
                + bar(4.,l,x,pick(.92,1.25)))

    @glyph("Œ")
    def _():
        w = pick(.99,1.45)
        x = 4.6
        l = pick(.71,.51)+w/2
        r = 9-l+w/2
        t = pick(.84,.79)
        return (stroke((r,CH-H/2,"l"),(3.4,CH-H/2,"l"),(T,t),(l,5.,"d",w),
                       (t,T),(3.4,H/2,"r"),(r,H/2,"r")) + stem(x,.3,CH-.3,w) + bar(5.35,x,7.54))

    # ---- More signs ----
    @glyph("«")
    def _():
        w = pick(.92,1.25)
        v = zig((4.29,AX+2.82),(1.56,AX),(4.29,AX-2.82),w=w)
        return v + move(v,3.49)

    @glyph("»")
    def _(): return mirror(g("«"))

    @glyph("–")
    def _(): return bar(AX,.4,8.6)

    @glyph("—")
    def _(): return bar(AX,-.25,9.25)

    @glyph("…")
    def _():
        w = pick(1.63,1.99)
        return blob(1.52,w/2,w) + blob(4.5,w/2,w) + blob(7.48,w/2,w)

    @glyph("•")
    def _(): return blob(4.5,AX,pick(3.6,4.09))

    @glyph("·")
    def _(): return blob(4.5,AX,DOT)

    @glyph("¡")
    def _(): return rot180(g("!"),4.5,4.1)

    @glyph("¿")
    def _(): return rot180(g("?"),4.5,4.1)

    @glyph("§")
    def _():
        v,h = pick((.96,.87),(1.43,1.17))
        high = stroke((6.3,8.55,"u",v),HK,(4.45,CH+O-h/2,"l",h),(.76,.7),
                      (2.81,8.43,"d",v),(.7,.76),(4.51,6.79,"r",h))
        return high + rot180(high,4.5,4.55) + ring(2.51-v/2,2.31-h/2,6.49+v/2,6.79+h/2,.733,.704,v,h)

    @glyph("¶")
    def _():
        h,v = pick((.91,.96),(1.24,1.31))
        x,y = pick((5.26,7.52),(5.1,7.66))
        return (stem(x,-.68,CH,v) + stem(y,-.68,CH,v) + bar(CH-h/2,3.82,y,h)
                + stroke((x,CH-h/2,"l",h),(3.64,CH-h/2,"l",h),(.71,.69),(1.49,7.41,"d",v),
                         (.69,.71),(3.64,5.21,"r",h),(x,5.21,"r",h)))

    def disc():
        return roundel(.18,.65,8.82,9.49,pick(.77,.95),pick(.735,.91),.613,.608)

    @glyph("©")
    def _():
        v,h = pick((.84,.76),(1.08,.98))
        return disc() + stroke((6.14,6.3,"u",v),HK,(4.6,7.29,"l",h),(.73,.72),
                               (2.92,5.07,"d",v),(.72,.73),(4.6,2.85,"r",h),
                               HK[::-1],(6.14,3.86,"u",v))

    @glyph("®")
    def _():
        v,h = pick((.817,.745),(1.085,.96))
        y = 7.47-h/2
        return (disc() + stem(3.19,2.75,7.47,v)
                + stroke((3.19,y,"r",h),(4.79,y,"r",h),(.697,.66),(5.99,6.13,"d",v),
                         (.66,.697),(4.79,5.03,"l",h),(3.19,5.03,"l",h))
                + line(4.55,5.,6.04,2.75,v*.95,"hh"))

    @glyph("°")
    def _():
        v = pick(.856,1.1)
        return roundel(2.58,6.32,6.42,CH+O,v,v*.97,.586,.59)

    @glyph("±")
    def _():
        return (bar(5.46,inset+.05,8.95-inset) + stem(4.5,2.47,8.45)
                + bar(H/2,inset+.05,8.95-inset))

    @glyph("×")
    def _():
        d = pick(2.55,2.68)
        half = line(4.5-d,AX+d,4.5+d,AX-d,DG)
        return half + mirror(half)

    @glyph("÷")
    def _():
        h = pick(1.65,2.)
        d = pick(2.68,2.93)
        return g("-") + blob(4.5,AX+d,h) + blob(4.5,AX-d,h)

    @glyph("≈")
    def _():
        d = pick(1.56,1.79)
        return wave(AX+d,.78) + wave(AX-d,.78)

    @glyph("≠")
    def _(): return g("=") + line(6.55,EQ+3.56,2.45,EQ-3.56,pick(.95,1.31),"hh")

    @glyph("≤")
    def _():
        return (zig((7.4,8.98),(1.91,5.77),(7.4,2.56),w=pick(.96,1.31))
                + bar(H/2,1.32,7.89))

    @glyph("≥")
    def _(): return mirror(g("≤"))

    @glyph("¬")
    def _(): return bar(5.6,inset+.05,7.78) + stem(7.78-V/2,2.6,5.6+H/2)

    @glyph("µ")
    def _(): return stem(L,DS,XH) + stem(R,0,XH) + cup(L,R)

    @glyph("€")
    def _():
        v,h = pick((1.,.83),(1.52,1.08))
        d = pick(1.017,1.109)
        return (stroke((7.78,8.27,"u",v),HK,(5.54,CT,"l"),(.72,.81),(2.56,5.,"d",v),
                       (.81,.72),(5.54,BOT,"r"),HK[::-1],(7.78,1.73,"u",v))
                + bar(5.+d,.67,6.25,h) + bar(5.-d,.67,6.25,h))

    @glyph("£")
    def _():
        v,h = pick((.946,.86),(1.251,1.1))
        y = pick(2.29,2.65)
        return (stroke((7.51,7.87,"u"),HK,(5.6,CT,"l"),(T,.74),(3.56,7.39,"d"),
                       (3.56,y+.42,"d"),(.68,.68),(2.11,h/2-O,"l",h),
                       (.68,.68),(1.13,y*.61,"u",v),(.68,.68),(2.17,y,"r",h),
                       (.42,.42),(5.89,BOT,"r"),HK[::-1],(7.68,2.01,"u"))
                + bar(5.27,1.13,6.38))

    @glyph("¥")
    def _():
        h = pick(.87,1.13)
        return g("Y") + bar(4.12,1.47,7.53,h) + bar(2.02,1.47,7.53,h)

    @glyph("¢")
    def _(): return move(g("c"),0,.9) + line(5.6,9.7,3.6,-.9,pick(.84,1.11),"hh")

    @glyph("→")
    def _():
        return bar(AX,.77,7.73) + zig((4.93,AX+3.),(7.87,AX),(4.93,AX-3.),w=pick(1.,1.39))

    @glyph("←")
    def _(): return mirror(g("→"))

    @glyph("↑")
    def _():
        return stem(4.5,.42,9.17,pick(1.05,1.47)) + zig((1.5,6.33),(4.5,9.31),(7.5,6.33),w=pick(1.,1.39))

    @glyph("↓")
    def _(): return flipy(g("↑"),4.85)

    @glyph("✓")
    def _(): return zig((1.31,4.3),(3.56,1.51),(7.8,8.61),w=pick(1.08,1.6))

    # What the modules of later characters draw with.
    tools = SimpleNamespace(
        bold=bold, pick=pick, stroke=stroke, stem=stem, bar=bar, ring=ring,
        slant=slant, zig=zig, roundel=roundel, shoulder=shoulder, bowl=bowl, cup=cup,
        footed=footed, dot=dot, fork=fork, run=run, comma=comma, wave=wave,
        acute=acute, grave=grave, circ=circ, dots=dots, tilde=tilde, halo=halo,
        cedilla=cedilla, XH=XH, CH=CH, DS=DS, O=O, V=V, H=H, DG=DG, T=T, inset=inset,
        L=L, R=R, TOP=TOP, BOT=BOT, CT=CT, DB=DB, THIN=THIN, JX=JX, JY=JY, JA=JA, JT=JT,
        HK=HK, AX=AX, EQ=EQ, DOT=DOT)
    return G,dotted,tools
