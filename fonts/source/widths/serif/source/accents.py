"""Extended Latin marks. Keep the centres of the skinny face, including on
the tall stems. Code points with side carons and descenders are drawn separately.
"""
from unicodedata import normalize
from outline import line as P, parts, flip, shift, oval, rect

ABOVE=('ÌÎÏÒÔÕÙÚÛÝýĀāĂăĆćĈĉĊċČčĎĒēĔĕĖėĚěĜĝĞğĠġĤĥĨĩĪīĬĭİĴĵĹĺŃńŇň'
       'ŌōŎŏŐőŔŕŘřŚśŜŝŠšŤŨũŪūŬŭŮůŰűŴŵŶŷŸŹźŻżŽžẀẁẂẃẄẅỲỳ')
HOOKS='ąįų'


def capital_dots(seq):
    """The close, round dots of ï at the height of a capital, for Ï Ї Ϊ."""
    (_,a,_,b),(_,c,_,e)=seq[1].bounds,seq[2].bounds
    return shift(seq[1],0,round((c+e-a-b)/2))


def marks(d):
    v=d.v
    a=d.accents
    macron=rect(v(-120,-134),v(635,628),v(120,134),v(686,695))
    breve=v(P((-129,726),(-104,735),(-87,673,-51,642,-2,642),
              (47,642,83,673,104,735),(129,726),
              (119,631,70,574,-3,574),(-75,574,-120,631,-129,726)),
            P((-145,735),(-108,746),(-91,690,-57,660,-2,660),
              (52,660,89,690,108,746),(145,735),
              (132,625,78,565,-3,565),(-86,565,-134,625,-145,735)))
    dot=v(oval(-52,612,52,718),oval(-66,601,66,736))
    hat,ihat,caphat=a['CIRCUMFLEX']
    wave,_,capwave=a['TILDE']

    def double(cap):
        dx=v(63,74)
        slanted=flip(a['ACUTE'][2 if cap else 0],.84,1,-13)
        return parts(shift(slanted,-dx),shift(slanted,dx))

    # Keep a recognisable rise and dip even in the narrow tilde over i.
    iwave=v(P((-94,614),(-85,688,-69,721,-38,721),
               (-6,721,12,664,41,664),(57,664,67,679,76,714),
               (96,709),(88,635,70,602,40,602),
               (8,602,-15,659,-43,659),(-59,659,-68,644,-75,609)),
            P((-110,609),(-101,694,-77,733,-41,733),
               (-3,733,18,680,43,680),(60,680,72,693,82,722),
               (112,713),(101,630,78,591,41,591),
               (4,591,-19,644,-44,644),(-61,644,-72,632,-82,601)))
    d.marks={
        '\u0300':a['GRAVE'], '\u0301':a['ACUTE'], '\u0302':a['CIRCUMFLEX'],
        '\u0303':(wave,iwave,capwave),
        '\u0304':(macron,flip(macron,.78,1),shift(macron,0,177)),
        '\u0306':(breve,flip(breve,.76,1),flip(breve,1,.86,0,264)),
        '\u0307':(dot,dot,shift(dot,0,168)),
        '\u0308':a['DIAERESIS'], '\u030a':a['RING'],
        '\u030b':(double(False),None,double(True)),
        '\u030c':(flip(hat,1,-1,0,1310),None,flip(caphat,1,-1,0,1658))
    }
    centres=dict(d.centres, D=v(248,267), G=v(307,325), J=v(143,156),
                 L=v(117,131), R=v(243,260), S=v(221,237),
                 g=v(201,218), h=v(102,115), j=v(105,119), l=v(102,115),
                 r=v(160,177),s=v(179,193), w=v(293,315),z=v(182,199))
    jhead,_,jtail=d.paths['j'].contours
    d.dotless_j=parts(jhead,jtail)
    d.put('ı',d.widths['i'],d.dotless_i)
    for ch in ABOVE:
        b,m=normalize('NFD',ch)
        base={'i':d.dotless_i,'j':d.dotless_j}.get(b,d.paths[b])
        w=d.widths[b]
        accent=d.marks[m][1 if b in 'ij' else 2 if b.isupper() or b in 'hl' else 0]
        if b in 'IJh' and m in '\u0302\u0303\u0304\u0306':
            accent=flip(accent,.81,1)
        if ch=='Ï':
            accent=capital_dots(d.marks[m])
        if ch=='ĝ':
            accent=shift(accent,0,16)
        if b in 'hl':
            accent=shift(accent,0,42)
        d.put(ch,w,base,shift(accent,centres.get(b,w//2)))
    for ch,m,w in [('¨','\u0308',v(312,358)),('´','\u0301',v(258,281)),('¯','\u0304',v(296,318))]:
        d.put(ch,w,shift(d.marks[m][0],w//2))
    d.put('¸',v(258,281),shift(a['CEDILLA'][0],v(122,138)))
    sides(d)
    under(d)


def sides(d):
    v=d.v
    # Keep the point clear of the head on an adjacent u. The extra
    # advance is partly returned when the following letter is low.
    wedge=v(P((0,580),(15,704),(19,732,31,747,53,747),
              (77,747,89,726,78,703),(25,570)),
            P((-4,577),(9,698),(13,734,32,754,60,754),
              (92,754,107,729,94,696),(34,565)))
    for ch,b,x in [('ď','d',v(418,475)),('ľ','l',v(178,208))]:
        extra=v(21,32) if b=='d' else v(55,72)
        d.put(ch,d.widths[b]+extra,d.paths[b],shift(wedge,x))
    d.put('ť',d.widths['t'],d.paths['t'],flip(wedge,1,.84,v(195,225),94))
    d.put('Ľ',d.widths['L'],d.paths['L'],flip(wedge,1.07,1.22,v(237,269),-219))


def under(d):
    v,g=d.v,d.put
    for ch,x in [('Ş',v(209,224)),('ş',v(165,178)),('Ţ',v(246,259)),('ţ',v(152,166))]:
        b=normalize('NFD',ch)[0]
        g(ch,d.widths[b],d.paths[b],shift(d.accents['CEDILLA'][0],x))
    comma=v(P((-44,-223),(-15,-197,1,-164,1,-130),
              (-28,-137,-50,-114,-50,-88),(-50,-62,-33,-43,-9,-43),
              (23,-43,45,-70,45,-108),(45,-162,14,-207,-31,-238)),
            P((-50,-223),(-18,-197,-1,-168,-1,-144),
              (-36,-152,-64,-124,-64,-93),(-64,-62,-43,-40,-10,-40),
              (32,-40,59,-69,59,-114),(59,-172,18,-216,-32,-244)))
    for ch,x in [('Ģ',v(307,323)),('Ķ',v(258,282)),('ķ',v(200,223)),('Ļ',v(214,227)),
                 ('ļ',v(102,115)),('Ņ',v(273,292)),('ņ',v(219,246)),('Ŗ',v(246,270)),
                 ('ŗ',v(125,145)),('Ș',v(216,234)),('ș',v(175,190)),('Ț',v(254,269)),
                 ('ț',v(163,181))]:
        b=normalize('NFD',ch)[0]
        g(ch,d.widths[b],d.paths[b],shift(comma,x))
    g('ģ',d.widths['g'],d.paths['g'],flip(comma,-1,-.96,v(197,212),535))

    # Flat ogoneks leave from the very end of a foot. Curved joins slope
    # into the outside stroke. Short forms return under the letter before j.
    flat=v(P((-77,18),(0,18),(0,0),(-56,-35,-92,-75,-92,-117),
             (-92,-150,-75,-170,-50,-170),(-29,-170,-13,-156,1,-138),
             (18,-153),(-2,-194,-34,-216,-68,-216),
             (-122,-216,-159,-186,-159,-134),(-159,-75,-105,-28,-49,9)),
           P((-101,24),(0,24),(0,0),(-54,-32,-89,-73,-89,-114),
             (-89,-145,-72,-163,-45,-163),(-25,-163,-9,-151,8,-134),
             (29,-154),(6,-200,-31,-224,-76,-224),
             (-140,-224,-184,-189,-184,-132),(-184,-72,-135,-23,-63,12)))
    for ch,x in [('Ą',v(534,571)),('Į',v(209,237)),('į',v(177,206)),('Ę',v(443,460))]:
        b=normalize('NFD',ch)[0]
        g(ch,d.widths[b],d.paths[b],shift(flat,x))

    turn=v([(-69,-151,-52,-170,-27,-170),(-4,-170,14,-157,31,-138),(48,-153),
            (27,-194,-5,-216,-45,-216),(-99,-216,-136,-186,-136,-134)],
           [(-61,-146,-44,-163,-17,-163),(7,-163,24,-151,43,-134),(64,-154),
            (41,-200,4,-224,-40,-224),(-105,-224,-156,-189,-156,-132)])
    curved=v(P((-47,24),(34,31),(-31,-20,-69,-74,-69,-117),
               *turn,(-136,-76,-84,-26,-38,11)),
             P((-66,31),(42,37),(-26,-17,-61,-72,-61,-114),
               *turn,(-156,-69,-103,-22,-45,12)))
    for ch,x in [('ą',v(336,373)),('ę',v(260,277)),('Ų',v(340,365))]:
        b=normalize('NFD',ch)[0]
        g(ch,d.widths[b],d.paths[b],shift(curved,x))
    # Replace the angled underside of u with a continuous sweeping turn.
    left,right,_,arch=d.paths['u'].contours
    u=parts(left,right,arch)
    shoulder=v([(300,131),(375,131),(375,74,385,64,420,54),(420,25)],
               [(322,131),(433,131),(433,74,443,71,474,61),(474,25)])
    ux=v(364,410)
    g('ų',d.widths['u'],u,P(*shoulder,
        v((336,-13,295,-68,295,-117),(387,-14,349,-69,349,-114)),
        *(tuple(x+ux if i%2==0 else x for i,x in enumerate(row)) for row in turn),
        v((228,-78,300,-37,300,23),(254,-76,322,-33,322,22))))
    short=v([(-96,-152,-80,-170,-58,-170),(-40,-170,-26,-158,-14,-141),(1,-155),
             (-15,-193,-41,-216,-77,-216),(-128,-216,-162,-186,-162,-135)],
            [(-84,-148,-69,-163,-45,-163),(-27,-163,-12,-154,0,-137),(21,-155),
             (2,-196,-31,-224,-73,-224),(-137,-224,-179,-188,-179,-133)])
    g('ą.beforej',d.widths['a'],d.paths['a'],shift(P(
        v((-33,16),(-38,20)),v((42,29),(58,35)),
        v((-27,-26,-96,-55,-96,-119),(-26,-20,-84,-57,-84,-116)),
        *short,v((-162,-76,-89,-40,-28,14),(-179,-71,-93,-33,-31,17))),v(314,339)))
    g('į.beforej',d.widths['i'],d.paths['i'],shift(P(
        (-56,18),(49,18),(49,0),v((-28,-38,-96,-61,-96,-119),(-26,-42,-84,-62,-84,-116)),
        *short,v((-162,-70,-64,-33,0,14),(-179,-66,-96,-30,-29,17))),v(128,157)))
    ux=v(351,380)
    g('ų.beforej',d.widths['u'],u,P(*shoulder,
        v((336,-12,255,-54,255,-119),(380,-16,296,-52,296,-116)),
        *(tuple(x+ux if i%2==0 else x for i,x in enumerate(row)) for row in short),
        v((189,-73,300,-38,300,23),(201,-70,322,-28,322,22))))
