"""Italic details for the Greek and Cyrillic alphabets."""
from outline import parts, shift, flip, rect, line as P, cut
from penhand import roll
from cyrillic import SAME as CYR
from greek import SAME as GRK, tonos


def cyrillic(d):
    v,g,p,w=d.v,d.put,d.paths,d.widths
    for c,b in CYR.items():
        g(c,w[b],p[b])
    x,r,s=d.first,d.last,d.stem
    bar=v(44,56)
    # Letters built on uprights take the entering stroke and the turning
    # toe of the other small letters.
    def finish(a,top=512):
        return parts(rect(a,105,a+s,top),d.leave(a))
    g('н',w['n'],d.start(x),finish(r),rect(x+32,264-bar//2,r+25,264+bar//2))
    g('к',w['ĸ'],p['ĸ'])
    # The paired branches of zhe carry the same nib as short k. The
    # middle downstroke has a clipped entry to open both upper joins.
    mid=(w['ж']-s)//2
    arm=shift(d.kbranch,mid+s)
    g('ж',w['ж'],d.start(mid),arm,flip(arm,-1,1,w['ж']))
    # Let the thin upstroke climb all the way to the head of em.
    a=v(439,470)
    g('м',w['м'],d.entry(x),finish(a),v(
        P((64,387),(142,387),(142,493),(282,123),(428,512),
          (451,512),(451,421),(282,-7),(250,-7),(111,385),
          (111,0),(64,0)),
        P((59,387),(173,387),(173,493),(311,154),(459,512),
          (486,512),(486,410),(311,-9),(268,-9),(119,381),
          (119,0),(59,0))))
    wd=v(340,380)
    g('ґ',wd,d.start(x,101,512),d.leave(x),
      P((x+s-3,512-bar),(x+s-3,512),(wd-130,512),
        (wd-67,512,wd-53,531,wd-38,602),(wd-8,598),(wd-11,512-bar)))
    a,b=v(134,140),r+v(5,13)
    ll=rect(a-4,512-bar,b+s,512)
    g('л',w['л'],finish(b),ll,list(p['л'].contours)[-1])
    # Raised terminals on ч, and the same leaf and small bowls on ю, в.
    g('ч',w['n'],d.entry(x),finish(r),v(
        P((64,393),(142,393),(142,349),(142,290,160,261,211,261),
          (245,261,275,275,309,310),(309,255),(269,224,229,202,183,202),
          (104,202,64,244,64,340)),
        P((59,393),(173,393),(173,351),(173,297,188,269,236,269),
          (270,269,292,283,332,320),(332,248),(283,213,239,194,187,194),
          (103,194,59,239,59,344))))
    offset=x+s+v(39,41)
    g('ю',offset+round(w['o']*.96),d.start(x),flip(p['o'],.96,1,offset),
      rect(x+32,256-bar//2,offset+73,256+bar//2))
    def soft(x):
        sw=v(80,112)
        edge=x+v(299,335)
        y=v(286,302)
        z=x+s
        return parts(P((x,175),(x,116),(x,31,x+30,-6,z+42,-6),
                       (edge-75,-6,edge,64,edge,y/2+9),
                       (edge,y-60,edge-77,y,z+40,y),(z-9,y),(z-9,175)),
              cut(P((z,y-bar),(z+27,y-bar),
                    (edge-sw-30,y-bar,edge-sw,y-bar-43,edge-sw,135),
                    (edge-sw,76,edge-sw-33,bar-5,z+58,bar-5),
                    (z+15,bar-5,z,57,z,112))))
    g('ь',w['ь'],d.start(x,145),soft(x))
    g('в',w['в'],d.start(x,145,512),soft(x),
      v(P((140,512),(200,512),(295,512,349,475,349,408),
          (349,354,314,299,248,269),(140,269)),
        P((171,512),(232,512),(331,512,389,474,389,408),
          (389,344,347,305,286,267),(171,267))),
      cut(v(P((142,470),(142,289),(184,289),(235,289,267,338,267,398),
              (267,443,246,470,197,470)),
            P((173,460),(173,305),(204,305),(246,305,272,338,272,391),
              (272,437,252,460,214,460)))))
    a=x+v(87,96)
    g('ъ',w['ъ'],rect(a,140,a+s,512),soft(a),list(p['ъ'].contours)[-1])
    g('ы',w['ы']+6,p['ь'],finish(w['ь']+x-12))
    g('њ',w['њ'],d.start(x),rect(r,148,r+s,512),soft(r),
      rect(x+44,v(242,246),r+20,v(286,302)))
    g('љ',w['љ'],ll,list(p['л'].contours)[-1],rect(b,140,b+s,500),soft(b))
    cursive(d)
    for c in 'бФ':
        g(c,w[c],roll(p[c],w[c]//2,v(.038,.05) if c=='б' else .024))
    # A long plain shaft between the bowls of ef, like the p stem.
    f=v(221,239)
    g('ф',w['ф'],d.start(f,-220,746),*list(p['ф'].contours)[-4:])
    g('я',w['я'],finish(r),*list(p['я'].contours)[-2:])
    g('Я',w['R'],flip(p['R'],-1,1,w['R']))
    g('ћ',w['h'],p['h'],rect(9,v(566,561),v(313,349),v(610,617)))
    g('ђ',w['ŋ'],d.start(x,top=746),d.arch(x+s,r),d.eng_tail,
      rect(9,v(566,561),v(313,349),v(610,617)))
    for c,b in zip('ЁёЇїЀѐ','ËëÏïÈè'):
        g(c,w[b],p[b])
    for c,b,m in [('Й','И','̆'),('й','и','̆'),('Ў','У','̆'),('ў','у','̆'),
                  ('Ѝ','И','̀'),('ѝ','и','̀'),('Ѓ','Г','́'),('ѓ','г','́'),
                  ('Ќ','К','́'),('ќ','к','́')]:
        center=w[b]//2-17*(b in 'Кк')
        g(c,w[b],p[b],shift(d.marks[m][2 if b.isupper() else 0],center))


def cursive(d):
    """The written forms of г д и п т ц ш щ џ, from the strokes of n u m q."""
    v,g,p,w=d.v,d.put,d.paths,d.widths
    x,s=d.first,d.stem
    for c,b in zip('ипт','unm'):
        g(c,w[b],p[b])
    a=v(282,306)
    g('д',w['q'],d.bowl(a),rect(a,12,a+s,317),shift(d.eng_tail,a-d.last))
    # A reversed, open s with a long change of stress through the middle.
    wd=v(356,399)
    l,r=v(105,135),wd-v(120,146)
    low,high=v(37,49),v(479,467)
    g('г',wd,P((39,390),(71,475,134,524,wd-139,524),
               (wd-75,524,wd-42,483,wd-42,420),
               (wd-42,292,l,226,l,v(106,116)),
               (l,66,l+19,low,v(164,187),low),
               (wd-132,low,wd-83,78,wd-49,144),
               (wd-28,131),(wd-63,38,wd-132,-12,v(139,153),-12),
               (66,-12,27,31,27,105),
               (27,251,r,310,r,v(419,400)),
               (r,455,r-27,high,v(174,188),high),
               (124,high,88,433,60,377)))
    # The inverted arch of u is repeated at m's tighter stem interval.
    step=v(220,238)
    end=d.last+step
    arch=flip(d.arch(x+s,x+step),-1,-1,2*x+step+s,512)
    g('ш',w['u']+step,d.entry(x),arch,rect(x+step,117,x+step+s,512),
      shift(d.underturn,step),rect(end,108,end+s,512),d.leave(end))
    for c,b in zip('цщ','uш'):
        z=w[b]-v(64,60)
        g(c,w[b]+31,p[b],P((z-17,10),(z+83,v(73,78)),
                           (z+88,-28,z+52,-118,z-37,-166),
                           (z-55,-145),(z-6,-96,z+5,-45,z-17,10)))
    # The first turn runs on level to the middle, where the descender leaves it.
    b,z,low=v(20,29),(x+s+d.last)/2,x+s+v(8,6)
    y=v(43,76)     # the underside of the rising stroke there
    g('џ',w['u'],p['u'],P((low,12),(z+b+3,y+16),(z+b+3,y),
                          (z+b+1,y-40,z+b,-50,z+b,-137),(z-b,-137),
                          (z-b,-46,z-b-9,-12,z-b-30,-12),(low,-12)))


def greek(d):
    v,g,p,w=d.v,d.put,d.paths,d.widths
    for c,b in GRK.items():
        g(c,w[b],p[b])
    g('Λ',w['V'],flip(p['V'],-1,-1,w['V'],696))
    g('Θ',w['O'],p['O'],list(p['Θ'].contours)[-1])
    x,r,s=d.first,d.last,d.stem
    g('ι',w['i'],d.dotless_i)
    g('ν',w['v'],p['v'])
    g('η',w['n']-9,d.start(x),d.arch(x+s,r),rect(r,-220,r+s,140))
    g('κ',w['ĸ'],p['ĸ'])
    for c,t in [('π',v(293,311)),('τ',v(147,151))]:
        a=list(p[c].contours)
        g(c,w[c],a[0],rect(t,105,t+s,475),d.leave(t),*a[2:])
    # Keep upsilon distinct from nu with a generous round base.
    g('υ',w['υ'],d.entry(x),v(
        P((64,387),(142,387),(142,195),(142,93,168,43,221,43),
          (281,43,323,138,323,293),(323,407,284,430,284,478),
          (284,505,303,524,329,524),(379,524,403,456,403,350),
          (403,121,322,-12,197,-12),(104,-12,64,63,64,178)),
        P((59,387),(173,387),(173,191),(173,104,194,54,242,54),
          (296,54,336,144,336,292),(336,388,286,420,286,463),
          (286,501,313,524,344,524),(415,524,450,452,450,342),
          (450,119,359,-12,208,-12),(105,-12,59,60,59,177))))
    # The cross stroke of chi ends at the descender line. Bring the
    # bottom left tip in and give the rising stroke a little more body.
    g('χ',w['χ'],v(
        P((13,469),(35,502,65,524,99,524),(167,524,190,431,225,282),
          (336,512),(403,512),(245,198),(292,-2),
          (310,-77,327,-165,367,-165),(382,-165,398,-157,412,-141),(431,-160),
          (410,-205,380,-235,342,-235),(273,-235,255,-144,197,95),
          (67,-220),(4,-220),(176,179),(135,344),
          (120,405,103,459,72,459),(58,459,45,452,31,443)),
        P((10,469),(35,501,75,524,119,524),(200,524,230,430,258,300),
          (360,512),(448,512),(284,192),(331,3),
          (353,-86,371,-153,401,-153),(420,-153,434,-144,448,-131),(473,-155),
          (445,-211,407,-241,358,-241),(266,-241,235,-137,194,72),
          (85,-220),(4,-220),(171,171),(127,331),
          (111,400,93,440,70,440),(59,440,44,434,31,425))))
    # The feet of Ω stay level, so only the round letters are rolled.
    for c in 'θδσαωε':
        g(c,w[c],roll(p[c],w[c]/2,v(.045,.052) if c in 'θδσ' else .026))
    tonos(d)
