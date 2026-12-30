"""Joined letters, accents and the other European letters in the Latin script.

Where a mark joins a letter follows the upright. Marks are drawn about x=0 and stand over the
centre of the letter; they lean with it, and dots and rings stay round."""
from unicodedata import normalize
from draw import shape as p, rect, roundel, join, hollow, shift, flip
from latin import (ABOVE, TALL, GRAVE, ACUTE, HAT, RING, DIERESIS, DOT, CARON,
                   bare, comma_below, ogonek, rise)
import latin as upright
from .capitals import recut
from .marks import round_dots
from .slope import still

CEDILLA = '\u0327'
RECUT = {
    'ß': (((219,360,5),), ((225,364,5),), 8, 5), 'æ': (((112,281,3),(362,565,7)), ((143,283,3),(424,588,7)), 9, 5),
    'œ': (((113,335,6),(418,612,6)), ((151,329,6),(470,632,6)), 15, 6),
    'Æ': (((430,660,9),), ((476,700,9),), 0, 0), 'Œ': (((125,360,6),(450,680,6)), ((164,370,6),(512,740,6)), 12, 6),
    'ð': (((113,343,7),), ((151,335,7),), 14, 6), 'ẞ': (((225,405,8),), ((232,398,8),), 10, 6),
    'Ə': (((126,434,10),), ((168,438,10),), 14, 6), 'Þ': (((141,366,8),), ((180,360,8),), 6, 4)}

# On a slender letter a mark leans far beyond the width. It stands a little further left there.
SLENDER = {'í': (6,18), 'Í': (4,14), 'ĩ': (8,6), 'Ĩ': (8,4), 'ĺ': (14,16), 'Ĵ': (26,26), 'ŕ': (10,20), 'ř': (14,16)}


def marks(bold):
    """The marks of the upright, with rising strokes a little wider and falling ones narrower."""
    wide, narrow, tall, _ = upright.marks(bold)
    if bold:
        wide[ACUTE] = p(-66,618,(24,775),(174,775),(42,618))
        wide[GRAVE] = p(64,618,(-24,775),(-168,775),(-39,618))
        wide[HAT] = p(-170,618,(-60,775),(56,775),(166,618),(63,618),(0,693),(-62,618))
        narrow[ACUTE] = p(-64,618,(8,775),(142,775),(32,618))
        narrow[GRAVE] = p(62,618,(-8,775),(-136,775),(-29,618))
        narrow[HAT] = p(-130,618,(-48,775),(44,775),(126,618),(49,618),(0,691),(-48,618))
        centres = dict(a=232,c=221,e=230,g=232,h=104,i=104,j=131,k=245,l=104,n=243,o=237,r=182,s=202,t=212,
                       u=243,w=346,y=230,z=198,A=276,C=297,D=295,E=247,G=304,H=295,I=148,J=257,K=291,L=116,
                       N=301,O=303,R=269,S=241,T=246,U=290,W=405,Y=261,Z=242)
    else:
        wide[ACUTE] = p(-50,615,(38,761),(134,761),(13,615))
        wide[GRAVE] = p(49,615,(-38,761),(-129,761),(-10,615))
        wide[HAT] = p(-147,615,(-41,761),(37,761),(143,615),(79,615),(0,706),(-77,615))
        narrow[ACUTE] = p(-56,615,(19,761),(103,761),(2,615))
        narrow[GRAVE] = p(55,615,(-19,761),(-98,761),(1,615))
        narrow[HAT] = p(-114,615,(-34,761),(30,761),(110,615),(55,615),(0,706),(-53,615))
        centres = dict(a=213,c=200,e=212,g=213,h=92,i=92.5,j=106,k=222,l=92,n=222,o=225,r=166,s=184,t=192,
                       u=222,w=311,y=204,z=182,A=252,C=275,D=277,E=231,G=285,H=271,I=126,J=253,K=271,L=102,
                       N=276,O=281,R=257,S=226,T=228,U=268,W=369,Y=236,Z=228)
    turned = (618+775) if bold else (615+761)
    wide[CARON] = p(*flip_points(wide[HAT], turned))
    for marks in wide, narrow:
        for k in (DOT, DIERESIS, RING):
            if k in marks:
                marks[k] = round_dots(marks[k])
    return wide, narrow, tall, centres


def flip_points(hat, height):
    """The hat upside down and turned back, so that its rising and falling strokes keep their cut."""
    points = [pts[0] for op, pts in hat.segments if op in ('moveTo', 'lineTo')]
    points = [(-x, height-y) for x, y in points]
    return (*points[0], *points[1:])


def above(f, bold):
    wide, narrow, tall, centres = marks(bold)
    rows = {**ABOVE}
    first = 'áàâäãåéèêëíìîïñóòôöõúùûüÿÁÀÂÄÃÅÉÈÊËÍÑÓÖÜ'
    for c in first:
        rows.setdefault(normalize('NFD', c)[1], '')
        rows[normalize('NFD', c)[1]] += c
    for mark, letters in rows.items():
        for c in letters:
            base = normalize('NFD', c)[0]
            w, body = bare(f, base)
            left = SLENDER.get(c, (0,0))[bold]
            if base in TALL:
                f[c] = w, join(body, shift(tall[mark], centres[base]-left))
                continue
            m = narrow.get(mark, wide[mark]) if base in 'iIj' else wide[mark]
            if c in first:      # as the first letters of the upright have them
                m = narrow.get(mark, wide[mark]) if base == 'i' or c == 'Í' else wide[mark]
                y = 0 if base.islower() else 144 if bold and mark == RING else 163 if base == 'O' else 155
            else:
                y = rise(base, mark, bold)
            f[c] = w, join(body, shift(m, centres[base]-left, y))


def below(f, u, bold):
    wide, _, _, centres = marks(bold)
    comma = comma_below(bold)
    # The hook leaves the last stroke of the letter: from its foot, or from the curve.
    hooks = dict(ą=(352,20,1),ę=(212,0,20),į=(78,20,1),ų=(356,20,1),Ą=(416,0,1),Ę=(310,0,1),
                 Į=(84,0,1),Ų=(262,0,20)) if bold else \
        dict(ą=(341,16,1),ę=(212,0,20),į=(81,16,1),ų=(340,16,1),Ą=(410,0,1),Ę=(312,0,1),
             Į=(88,0,1),Ų=(244,0,20))
    for c, (x, start, top) in hooks.items():
        w, body = f[normalize('NFD', c)[0]]
        f[c] = w, join(body, shift(ogonek(bold, start, top), x))
    # The cedilla hangs from the lowest point of the curve.
    places = dict(ç=247,Ç=342,ş=205,Ş=243,ţ=214,Ţ=246) if bold else dict(ç=223,Ç=320,ş=184,Ş=220,ţ=200,Ţ=228)
    for c, x in places.items():
        base = normalize('NFD', c)[0]
        f[c] = f[base][0], join(f[base][1], shift(wide[CEDILLA], x))
    under = dict(ķ=246,ļ=136,ņ=243,ŗ=104,ș=204,ț=216,Ķ=286,Ļ=240,Ņ=301,Ŗ=269,Ș=244,Ț=250,Ģ=318) if bold else \
        dict(ķ=222,ļ=122,ņ=222,ŗ=92,ș=184,ț=198,Ķ=268,Ļ=228,Ņ=276,Ŗ=257,Ș=226,Ț=232,Ģ=297)
    for c, x in under.items():
        base = normalize('NFD', c)[0]
        f[c] = f[base][0], join(f[base][1], shift(comma, x))
    f['ģ'] = f['g'][0], join(f['g'][1], shift(flip(comma,0,0), centres['g'], 572 if bold else 560))


def ticks(f, u, bold):
    """d, l, L and t take an apostrophe for their caron."""
    if bold:
        tick = p(-44,-154,(-24,-122,-14,-94,-12,-66),(-36,-60,-50,-44,-50,-20),
            (-50,4,-34,20,-8,20),(26,20,44,0,44,-34),(44,-88,26,-138,-6,-180))
        short = p(-36,-108,(-20,-84,-12,-66,-10,-50),(-32,-45,-45,-30,-45,-9),
            (-45,13,-31,27,-7,27),(24,27,40,9,40,-20),(40,-62,24,-104,-6,-136))
        places = dict(ď=(553,524,780),ľ=(295,249,780),Ľ=(440,268,696))
        w, x, y = 344, 262, 754
    else:
        tick = p(-36,-165,(-17,-134,-7,-102,-4,-71),(-26,-66,-41,-54,-41,-31),
            (-41,-8,-27,8,-4,8),(22,8,36,-9,36,-37),(36,-86,20,-136,-10,-180))
        short = p(-32,-118,(-16,-94,-7,-72,-5,-50),(-25,-46,-37,-34,-37,-15),
            (-37,5,-24,18,-3,18),(20,18,33,3,33,-22),(33,-64,19,-104,-8,-138))
        places = dict(ď=(502,472,792),ľ=(252,212,792),Ľ=(404,222,708))
        w, x, y = 288, 217, 762
    for c, (width, at, top) in places.items():
        f[c] = width, join(f[normalize('NFD', c)[0]][1], shift(tick, at, top))
    f['ť'] = w, join(f['t'][1], shift(short, x, y))


def barred(f, u, bold):
    """Bars and strokes across an upright."""
    if bold:
        f['đ'] = f['d'][0], join(f['d'][1], rect(203,632,469,710))
        f['ħ'] = f['h'][0], join(f['h'][1], rect(4,632,266,710))
        f['Đ'] = f['D'][0]+14, join(shift(f['D'][1],14), rect(8,316,310,410))
        f['Ħ'] = f['H'][0], join(f['H'][1], rect(2,522,588,604))
        f['Ŧ'] = f['T'][0], join(f['T'][1], rect(90,286,401,380))
        f['ŧ'] = f['t'][0], join(f['t'][1], rect(10,268,280,344))
        f['ł'] = f['l'][0]+20, join(shift(f['l'][1],12), p(2,312,(2,416),(230,530),(230,426)))
        f['Ł'] = f['L'][0]+12, join(shift(f['L'][1],12), p(8,266,(8,370),(290,500),(290,396)))
        dots = (440, still(roundel(320,372,68,69),372)), (360, still(roundel(290,386,68,69),386))
    else:
        f['đ'] = f['d'][0], join(f['d'][1], rect(232,638,437,693))
        f['ħ'] = f['h'][0], join(f['h'][1], rect(13,638,218,693))
        f['Đ'] = f['D'][0]+10, join(shift(f['D'][1],10), rect(17,326,264,388))
        f['Ħ'] = f['H'][0], join(f['H'][1], rect(12,532,529,588))
        f['Ŧ'] = f['T'][0], join(f['T'][1], rect(104,308,352,370))
        f['ŧ'] = f['t'][0], join(f['t'][1], rect(10,272,232,326))
        f['ł'] = f['l'][0]+14, join(shift(f['l'][1],10), p(12,335,(12,403),(193,508),(193,440)))
        f['Ł'] = f['L'][0]+10, join(shift(f['L'][1],10), p(16,290,(16,358),(259,476),(259,408)))
        dots = (404, still(roundel(277,358,50,51),358)), (300, still(roundel(238,378,50,51),378))
    f['Ð'] = f['Đ']
    f['Ŀ'] = dots[0][0], join(f['L'][1], dots[0][1])
    f['ŀ'] = dots[1][0], join(f['l'][1], dots[1][1])


def own(f, u, bold):
    """Letters with a drawing of their own. æ keeps an a of two storeys, or it would read as œ."""
    for c, how in RECUT.items():
        f[c] = recut(u[c], *how, bold)
    if bold:
        f['ø'] = f['o'][0], join(f['o'][1], p(40,-40,(372,588),(436,588),(104,-40)))
        f['Ø'] = f['O'][0], join(f['O'][1], p(54,-34,(474,750),(553,750),(133,-34)))
        f['ŋ'] = 485, p(43,0,(43,547),(145,547),(154,440),(177,512,224,559,293,559),
            (393,559,443,482,443,340),(443,-52),(443,-174,397,-234,305,-234),(281,-234,261,-231,246,-225),
            (265,-128),(275,-132,285,-134,295,-134),(317,-134,321,-110,321,-56),(321,308),
            (321,420,305,458,259,458),(204,458,165,392,165,258),(165,0))
        f['Ŋ'] = 602, p(51,0,(51,716),(191,716),(437,228),(435,360),(435,716),(551,716),(551,-40),
            (551,-164,498,-228,394,-228),(368,-228,346,-224,328,-216),(347,-119),(360,-124,370,-127,384,-127),
            (414,-127,426,-100,428,-32),(164,496),(167,374),(167,0))
        f['þ'] = 482, hollow(p(43,-231,(43,800),(165,800),(165,477),(190,530,232,559,285,559),
            (394,559,458,469,458,295),(458,101,384,-12,262,-12),(218,-12,186,10,165,52),(165,-231)),
            p(333,285,(333,401,300,461,249,461),(190,461,158,391,158,259),(158,149,194,86,245,86),
              (300,86,333,161,333,285)))
    else:
        f['ø'] = f['o'][0], join(f['o'][1], p(46,-36,(354,572),(403,572),(95,-36)))
        f['Ø'] = f['O'][0], join(f['O'][1], p(56,-31,(452,747),(506,747),(110,-31)))
        f['ŋ'] = 444, p(55,0,(55,536),(117,536),(124,420),(148,502,190,547,253,547),
            (340,547,389,478,389,342),(389,-56),(389,-168,352,-227,276,-227),(260,-227,248,-224,238,-219),
            (249,-157),(258,-160,266,-162,275,-162),(302,-162,314,-134,314,-60),(314,322),
            (314,444,287,485,234,485),(170,485,130,406,130,266),(130,0))
        f['Ŋ'] = 552, p(63,0,(63,716),(147,716),(420,134),(418,298),(418,716),(489,716),(489,-56),
            (489,-166,448,-224,362,-224),(341,-224,323,-220,308,-214),(319,-152),(331,-157,342,-160,356,-160),
            (393,-160,411,-128,414,-42),(132,588),(134,424),(134,0))
        f['þ'] = 446, hollow(p(55,-226,(55,800),(130,800),(130,456),(153,512,193,547,249,547),
            (348,547,410,456,410,286),(410,102,346,-11,231,-11),(186,-11,152,12,130,60),(130,-226)),
            p(333,276,(333,408,295,486,234,486),(162,486,125,396,125,246),(125,128,166,50,229,50),
              (295,50,333,136,333,276)))
    f['ə'] = f['e'][0], flip(f['e'][1], f['e'][0], 547 if bold else 536)
    f['ı'] = f['i'][0], bare(f, 'i')[1]
    for c, (a, b) in {'ĳ': 'ij', 'Ĳ': 'IJ'}.items():
        f[c] = f[a][0]+f[b][0], join(f[a][1], shift(f[b][1], f[a][0]))


def latin(f, u, bold):
    own(f, u, bold)
    above(f, bold)
    below(f, u, bold)
    ticks(f, u, bold)
    barred(f, u, bold)
