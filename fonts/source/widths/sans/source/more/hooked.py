"""Letters with hooks and other shapes, for Hausa, Ewe and their neighbours, with ĸ ŉ ſ.

The hooks follow the weight of f and j, with longer returns on the hooked letters.
The other forms follow the wide sibling and have the strokes of the skinny g, u and C."""
from draw import flip, hollow, join, shape as p, shift
from italic.capitals import recut
from .frame import drawn, moved, regrow, walk

LETTERS = 'ĸŉſƁƆƉƊƐƑƒƔƘƙƲƳƴɓɔɖɗɛɣʋ'

# Width, then the four top corners. Both slopes have the same loop.
GAMMA = ((406,16,95,318,388), (456,8,140,326,444), (398,18,92,308,382), (449,12,138,316,438))
CAPITAL_GAMMA = ((502,12,98,412,490), (556,8,148,414,548), (494,14,97,400,482), (548,10,145,402,541))


def gamma(m, c, measures):
    """Open the counter up into the crossing, with a round foot below."""
    w, l, a, b, r = m.pick(*measures)
    if c == 'ɣ':
        y, notch, cross, waist = m.pick((536,182,108,42), (547,224,114,64))
        radius, low, point, eye, bottom = m.pick((130,-229,34,65,-171), (160,-234,20,63,-155))
    else:
        y, notch, cross, waist = m.pick((716,414,340,45), (716,446,342,68))
        radius, low, point, eye, bottom = m.pick((144,-11,268,72,51), (177,-12,246,69,75))
    x = w/2
    outer, inner = low+126, bottom+65
    body = p(l,y,(a,y),(x,notch),(b,y),(r,y),(x+waist,cross),
             (x+radius-22,cross-80,x+radius,outer+52,x+radius,outer),
             (x+radius,outer-80,x+radius*.62,low,x,low),
             (x-radius*.62,low,x-radius,outer-80,x-radius,outer),
             (x-radius,outer+52,x-radius+22,cross-80,x-waist,cross))
    counter = p(x,point,(x+eye*.77,point-(point-inner)*.46,x+eye,inner+(point-inner)*.42,x+eye,inner),
                (x+eye,inner-42,x+eye*.62,bottom,x,bottom),
                (x-eye*.62,bottom,x-eye,inner-42,x-eye,inner),
                (x-eye,inner+(point-inner)*.42,x-eye*.77,point-(point-inner)*.46,x,point))
    m.add(c, w, hollow(body, counter))


SCRIPT_V = (
    (452, p(55,536,(130,536),(130,204),(130,102,164,50,230,50),(302,50,339,124,339,262),
            (339,384,308,456,246,482),(268,546),(366,510,417,412,417,270),(417,92,350,-11,226,-11),
            (114,-11,55,60,55,196))),
    (484, p(43,547,(165,547),(165,212),(165,126,192,86,242,86),(302,86,332,150,332,268),
            (332,374,300,436,238,458),(270,556),(394,518,458,418,458,280),(458,94,376,-12,240,-12),
            (112,-12,43,62,43,200))),
    (445, p(55,536,(130,536),(130,204),(130,102,166,50,231,50),(298,50,332,124,332,262),
            (332,384,296,456,234,482),(256,546),(354,510,409,412,409,270),(409,92,346,-11,232,-11),
            (118,-11,55,60,55,196))),
    (476, p(43,547,(165,547),(165,212),(165,126,194,86,243,86),(297,86,325,150,325,268),
            (325,374,288,436,226,458),(258,556),(382,518,450,418,450,280),(450,94,372,-12,246,-12),
            (116,-12,43,62,43,200))))
CAPITAL_SCRIPT_V = (
    (548, p(58,716,(136,716),(136,254),(136,120,180,54,272,54),(374,54,426,162,426,352),
            (426,514,390,608,312,648),(337,711),(454,662,507,540,507,360),(507,122,420,-11,268,-11),
            (128,-11,58,76,58,256))),
    (590, p(49,716,(178,716),(178,264),(178,146,212,94,288,94),(378,94,424,182,424,352),
            (424,490,386,576,302,610),(338,708),(488,660,557,542,557,364),(557,122,460,-12,290,-12),
            (130,-12,49,78,49,266))),
    (539, p(58,716,(136,716),(136,254),(136,120,183,54,274,54),(369,54,417,162,417,352),
            (417,514,377,608,299,648),(324,711),(441,662,498,540,498,360),(498,122,415,-11,277,-11),
            (134,-11,58,76,58,256))),
    (581, p(49,716,(178,716),(178,264),(178,146,214,94,290,94),(374,94,415,182,415,352),
            (415,490,373,576,289,610),(325,708),(475,660,548,542,548,364),(548,122,455,-12,298,-12),
            (135,-12,49,78,49,266))))


def head(m, left):
    """The head of f on a stem whose left side is at `left`."""
    (a, b), (x, y) = m.pick(((79,642),(154,645)), ((75,628),(197,638)), ((86,634),(161,640)), ((88,630),(210,642)))
    return moved(walk(m.up('f'), (a,b), (x,y)), left-a)


def tail(m, left, right):
    """The tail of j on a stem between `left` and `right`, walked from right to left."""
    first, last = m.pick(((130,-64),(55,-64)), ((166,-60),(44,-62)), ((143,-56),(68,-60)), ((192,-52),(70,-56)))
    size = (right-left)/(first[0]-last[0])
    return moved(walk(m.up('j'), first, last), left-last[0]*size, 0, size)


def hook(m, a, b, start, top, inner=0, outer=0):
    """Turn a stem or a rising diagonal over and down, past the inside of the curve."""
    straight = inner == 0
    spread = m.pick(146,162) if straight else m.pick(138,158)
    drop = m.pick(142,158) if straight else m.pick(162,180)
    thick = m.pick(62,89)
    height = top-start
    edge = b+outer*height*.56+spread
    x, end = edge-spread*.68, edge-thick*.96
    under, tip = top-thick, top-drop
    return [(a,start), (a+inner*height*.72,top-height*.28,x-(x-a)*.46,top,x,top),
            (x+(edge-x)*.68,top,edge,top-drop*.32,edge,tip+12), (end,tip),
            (end,under-24,x+(end-x)*.65,under,x,under),
            (x-(x-b)*.57,under,b+outer*(height-thick)*.42,start+(height-thick)*.42,b,start)]


def turned_tail(m, a, b):
    """The longer return of ɖ, rising to meet a slanting terminal."""
    y, deep, thick = m.pick((-228,138,59), (-234,156,86))
    x, mid, inside = b+deep, b+deep*.4, y+thick
    return [(b,-56), (b,inside+32,mid-37,inside,mid,inside),
            (mid+36,inside,x-25,inside+22,x-10,inside+52),
            (x+24,y+59), (x-2,y+19,mid+34,y,mid-4,y), (a+52,y,a,y+59,a,-50)]


def stems(m):
    """Replace the ends of the small letters’ stems with hooks."""
    left, right, high = m.pick((55,130,800), (43,165,800))
    for c, base in 'ɓb', 'ƙk':
        m.add(c, m.width(base), regrow(m.up(base), (left,high), (right,high), hook(m, left, right, 580, m.pick(812,818))))
    left, right = m.pick((330,405), (330,452), (315,390), (317,439))
    d = m.up('d')
    m.add('ɗ', m.width('d')+m.pick(54,58), regrow(d, (left,high), (right,high), hook(m, left, right, 580, m.pick(812,818))))
    # The bowl of ɖ meets the stem as in d above and as in q below.
    (meet, side), (low, turn) = m.pick(
        (((330,451),(35,259)), ((330,81),(35,256))), (((330,461),(25,266)), ((330,71),(25,261))),
        (((315,462),(35,250)), ((315,78),(35,250))), (((317,478),(24,252)), ((317,66),(24,252))))
    bowl = [*walk(m.up('q'), low, turn), *walk(d, side, meet)[1:]]
    white = [part for part in d.contours if part.bounds[3] < 600][-1]
    stem = drawn([[(right,high), *turned_tail(m, left, right), *bowl, (left,high)]])
    m.add('ɖ', m.width('d')+m.pick(60,64), join(stem, white))


def hooked(m):
    pick, up, width = m.pick, m.up, m.width
    m.copy('ĸк ɛε ƉĐ')
    stems(m)

    # The apostrophe of ŉ is the usual one, close to its letter.
    x = pick(124,132)
    m.add('ŉ', width('n')+x, shift(up('’'), pick(-24,-20)), shift(up('n'), x))
    foot = pick(((154,0),(79,0)), ((197,0),(75,0)), ((161,-18),(86,-28)), ((210,-26),(88,-36)))
    top = head(m, foot[1][0])
    if m.lean:
        # The f of an italic goes below the line, so ƒ takes the wide tail of g.
        m.add('ſ', width('f')-pick(24,28), drawn([[*top, *walk(up('f'), *foot)]]))
        r, l = foot[0][0], foot[1][0]
        wide = pick(
            [(r,6), (r,-150,r-56,-224,r-166,-224), (r-214,-224,r-252,-212,r-284,-190), (r-266,-133),
             (r-234,-153,r-202,-163,r-168,-163), (r-104,-163,l,-122,l,-16)],
            [(r,4), (r,-156,r-68,-233,r-198,-233), (r-252,-233,r-296,-219,r-332,-194), (r-304,-102),
             (r-272,-124,r-236,-136,r-200,-136), (r-146,-136,l,-104,l,-18)])
        room = pick(10,14)
        m.add('ƒ', width('f')+room, shift(regrow(up('f'), *foot, wide), room))
    else:
        m.add('ſ', width('f')-pick(24,30), drawn([[*top, *foot]]))
        m.add('ƒ', width('f'), regrow(up('f'), *foot, tail(m, foot[1][0], foot[0][0])))

    arms(m)
    for c, base in 'ƁB', 'ƊD':
        body = up(base)
        left = pick(63,51)
        out, low, inner, thick = pick((-76,530,-14,62), (-112,514,-18,98))
        top = 716-thick
        hook = [(left,top), (left-10,top), (left-10-(left-10-inner)*.6,top,inner,top-14,inner,top-pick(48,42)), (inner,low),
                (out,low), (out,top-pick(44,24)), (out,696,out+44,716,left-6,716)]
        room = pick(96,126)
        m.add(c, width(base)+room, shift(regrow(body, (left,716), (left,716), hook), room))
    left, right = pick((63,141), (51,180))
    room = pick(26,30)
    m.add('Ƒ', width('F')+room, shift(regrow(up('F'), (right,0), (left,0), tail(m, left, right)), room))

    # Turned halfway round, these hold back from the slope as c and C do.
    m.add('ɔ', width('c'), flip(up('c'), width('c'), pick(536,547)))
    m.add('Ɔ', width('C'), flip(up('C'), width('C'), 716))
    w, ze = m.upright['З']
    ze = w, flip(ze, w)
    m.f['Ɛ'] = recut(ze, *(((w-320,w-126,8),), ((w-312,w-130,8),), 9, 6), m.bold) if m.lean else ze
    gamma(m, 'ɣ', GAMMA)
    gamma(m, 'Ɣ', CAPITAL_GAMMA)
    for c, shapes in ('ʋ', SCRIPT_V), ('Ʋ', CAPITAL_SCRIPT_V):
        w, body = pick(*shapes)
        m.add(c, w, body)


def arms(m):
    """The rising arm of y, K and Y bends over to the right at its top."""
    pick = m.pick
    # The arm: a point low and a point high on its inner side, then the same on its outer side.
    y = pick(((212,101),(333,536),(236,-30),(399,536)), ((240,148),(343,547),(285,-18),(452,547)),
             ((207,101),(317,536),(230,-36),(387,536)), ((235,148),(327,547),(281,-24),(442,547)))
    big = pick(((141,380),(393,716),(244,408),(484,716)), ((180,411),(393,716),(315,407),(540,716)),
               ((141,378),(379,716),(240,406),(475,716)), ((180,408),(378,716),(310,406),(532,716)))
    why = pick(((245,365),(397,716),(279,288),(471,716)), ((269,409),(395,716),(331,283),(526,716)),
               ((241,367),(385,716),(276,288),(463,716)), ((265,411),(383,716),(328,283),(519,716)))
    for c, base, arm in (('ƴ','y',y), ('Ƙ','K',big), ('Ƴ','Y',why)):
        start, top = (376, pick(682,700)) if c == 'ƴ' else (540, pick(810,818))
        (ax, ay), (bx, by), (cx, cy), (dx, dy) = arm
        inner, outer = (bx-ax)/(by-ay), (dx-cx)/(dy-cy)
        a, b = ax+inner*(start-ay), cx+outer*(start-cy)
        steps = hook(m, a, b, start, top, inner, outer)
        m.add(c, steps[2][-2]+pick(34,32), regrow(m.up(base), (bx,by), (dx,dy), steps))
