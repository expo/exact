"""Bracketed serifs on diagonals. The shoulder of each bracket is
tangent to the particular diagonal to which it belongs."""
from outline import line as P, flip, parts


def flag(x,y,width,slope,left,right,tip,up=False):
    # x = left edge of stroke at serif line, looking toward increasing y
    # if up, toward decreasing y otherwise. Slope = dx for one unit in.
    h=tip+64
    l,r=-left,width+right
    u,v=slope if isinstance(slope,tuple) else (slope,slope)
    p=P((l,0),(r,0),(r,tip),
        (r-31,tip+5,width+(tip+21)*v,tip+21,width+h*v,h),
        (h*u,h),((tip+21)*u,tip+21,l+31,tip+5,l,tip))
    return flip(p,1,1 if up else -1,x,y)


def arms(top,t,edges,serifs,outside,inside):
    """Taper each diagonal between its serif and its two landing points.
    Follow the outside from left to right and the inside back to the left.
    """
    a,b,c,f=edges
    l1,r1,l2,r2=serifs
    def slope(x,point):
        return (point[0]-x)/(top-point[1])
    u,v=slope(a,outside[0]),slope(b,inside[-1])
    w,z=slope(c,inside[0]),slope(f,outside[-1])
    k=t+64
    return parts(flag(a,top,b-a,(u,v),l1,r1,t),flag(c,top,f-c,(w,z),l2,r2,t),
                 P((a+u*k,top-k),*outside,(f+z*k,top-k),
                   (c+w*k,top-k),*inside,(b+v*k,top-k)))


def vee(d):
    v,g=d.v,d.put
    t=d.tip
    # v and y share the same top, but the lower junction in y is raised.
    W=v(402,438)
    a,b,c,f=v(43,37),v(119,147),v(314,342),v(363,400)
    e,h=v(181,188),v(214,232)
    dx,dy=(e-a)/525,(f-h)/525
    ser1=flag(a,512,b-a,dx,a-8,v(64,51),t)
    ser2=flag(c,512,f-c,-dy,v(51,48),W-8-f,t)
    g('v',W,ser1,ser2,
      P((a+50*dx,462),(e,-13),(h,-13),(f-50*dy,462),
        (c-50*dy,462),(c-((c-b)/(dx+dy))*dy,512-(c-b)/(dx+dy)),(b+50*dx,462)))
    g('y',W,ser1,ser2,
      v(P((43+92*dx,420),(119+92*dx,420),(212,155),(314-92*dy,420),(363-92*dy,420),
          (202,-31),(166,-153,121,-235,62,-235),
          (28,-235,5,-211,5,-181),(5,-157,21,-139,42,-139),
          (62,-139,70,-153,78,-170),(84,-183,91,-188,98,-188),
          (119,-188,150,-101,172,13)),
        P((37+100*dx,412),(147+100*dx,412),(235,204),(342-100*dy,412),(400-100*dy,412),
          (221,-46),(186,-158,132,-241,71,-241),
          (29,-241,3,-212,3,-175),(3,-145,22,-122,51,-122),
          (77,-122,90,-139,99,-161),(105,-175,111,-180,118,-180),
          (134,-180,161,-103,184,1))))

    # w has an unbracketed middle peak.
    W=v(594,644)
    a,b,c,f=v(42,37),v(114,140),v(506,545),v(554,601)
    e,h,i,j=v(158,159),v(192,206),v(402,427),v(432,470)
    g('w',W,arms(512,t,(a,b,c,f),(a-8,v(61,48),v(59,55),W-8-f),
                 [(e,-11),(h,-11),(v(287,300),v(361,316)),(i,-11),(j,-11)],
                 [(v(421,466),v(150,198)),(v(313,344),515),(v(282,303),515),
                  (v(199,216),v(145,197))]))

    cross(d,'x',v(409,450),512,t,
          v((37,85,289,304,53,27),(32,122,297,349,66,30)),
          v((28,58,58,42,59,26,18,59),(24,54,60,27,55,23,22,61)))

    g('z',v(365,401),
      v(P((33,512),(339,512),(339,487),(107,43),(205,43),
          (269,43,298,60,318,144),(344,141),(334,0),(22,0),
          (22,25),(255,469),(166,469),(97,469,70,449,53,382),(27,385)),
        P((29,512),(379,512),(379,478),(143,56),(217,56),
          (290,56,317,77,342,156),(378,151),(366,0),(18,0),
          (18,34),(253,456),(178,456),(105,456,82,438,58,369),(23,374))))


def cross(d,ch,w,h,t,strokes,serifs):
    # Four independent brackets, anchored to the edges of the two strokes.
    a,b,c,e,f,g=strokes
    l1,r1,l2,r2,l3,r3,l4,r4=serifs
    u,v=(c-a)/h,(e-g)/h
    k=t+64
    d.put(ch,w,flag(a,h,b,u,l1,r1,t),flag(e,h,f,-v,l2,r2,t),
          flag(c,0,b,-u,l3,r3,t,True),flag(g,0,f,v,l4,r4,t,True),
          P((a+k*u,h-k),(a+b+k*u,h-k),(c+b-k*u,k),(c-k*u,k)),
          P((e-k*v,h-k),(e+f-k*v,h-k),(g+f+k*v,k),(g+k*v,k)))
