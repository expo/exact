"""Upright Cyrillic. Two sizes of the same construction, drawn about
the stems of H and n. Shorter joins and deeper brackets in the capitals.
"""
from outline import line as P, parts, rect, shift, flip, cut
from slant import arms

SAME=dict(zip('АВЕКМНОРСТХІЈЅаеорсухіјѕ','ABEKMHOPCTXIJSaeopcyxijs'))


def cyrillic(d):
    for ch,b in SAME.items():
        d.put(ch,d.widths[b],d.paths[b])
    for caps in (True,False):
        case(d,caps)
    round_forms(d)
    serbian(d)
    for c,b,m in [('Ё','Е','̈'),('ё','е','̈'),('Ї','І','̈'),('ї','і','̈'),
                  ('Й','И','̆'),('й','и','̆'),('Ў','У','̆'),('ў','у','̆'),
                  ('Ѐ','Е','̀'),('ѐ','е','̀'),('Ѝ','И','̀'),('ѝ','и','̀'),
                  ('Ѓ','Г','́'),('ѓ','г','́'),('Ќ','К','́'),('ќ','к','́')]:
        w=d.widths[b]
        a=d.marks[m][2 if b.isupper() else 0]
        if c in 'Її':
            d.put(c,w,d.paths['Ï' if c=='Ї' else 'ï'])
        else:
            center=d.centres.get(SAME.get(b),w//2)
            if c in 'Ќќ':
                center-=17
            d.put(c,w,d.paths[b],shift(a,center))


def case(d,caps):
    v,p,w=d.v,d.paths,d.widths
    def size(A,B,a,b):
        return v(A,B) if caps else v(a,b)
    def g(ch,width,*paths):
        d.put(ch if caps else ch.lower(),width,*paths)
    def get(ch):
        return p[ch if caps else ch.lower()]
    h=696 if caps else 512
    s=d.cap if caps else d.stem
    x=size(76,70,64,59)
    r=size(396,408,300,322)
    width=x+s+r
    tip=d.tip+2*caps
    serif=size(52,46,38,35)
    bar=size(48,61,43,55)
    def foot(z,y=0,l=serif,r=serif,stem=s):
        return d.foot(z,y,l,r,stem,caps)
    def top(z,l=serif,r=serif,stem=s):
        return flip(foot(z,0,l,r,stem),1,-1,0,h)
    def post(z,bottom=True,head=True,stem=s):
        return parts(rect(z,75 if bottom else 0,z+stem,h-75 if head else h),
                     foot(z,stem=stem) if bottom else None,top(z,stem=stem) if head else None)

    # П and the Greek pi use the flat head and short brackets of E.
    g('П',width,foot(x),foot(r),rect(x,72,x+s,h),rect(r,72,r+s,h),
      top(x,r=0),top(r,l=0),rect(x,h-bar,r+s,h))
    if not caps:
        g('Н',width,post(x),post(r),rect(x+24,v(242,235),r+36,v(285,290)))
    # The opposite diagonal has light joints on sturdy posts.
    g('И',width,post(x),post(r),P(
        (x+s-7,size(73,72,67,70)),(r+8,h-size(163,194,145,179)),
        (r+8,h-size(73,72,67,70)),(x+s-7,size(163,194,145,179))))

    # Head of Г, plus the upright terminal of Ukrainian Ґ.
    gw=size(439,468,356,393)
    reach=size(149,158,125,137)
    spur=v(26,34)
    def roof(right):
        return P((x,h),(right-15,h),(right,h-reach),(right-spur,h-reach-5),
                 (right-spur-21,h-bar-23,right-spur-43,h-bar,right-143,h-bar),(x,h-bar))
    g('Г',gw,top(x,r=0),foot(x,r=serif+16),rect(x,75,x+s,h),roof(gw-15))
    u=gw-28
    g('Ґ',gw,top(x,r=0),foot(x,r=serif+16),rect(x,75,x+s,h),
      P((x,h-bar),(x,h),(u-112,h),(u-56,h,u-37,h+18,u-24,h+90),
        (u+3,h+86),(u,h-bar)))
    if not caps:
        # Give the short T the full lower-case stem and baseline details.
        y=v(157,153)
        g('Т',v(389,417),foot(y,l=52,r=52),rect(y,67,y+s,h),
          v(P((14,386),(27,512),(362,512),(375,386),(350,382),
              (332,451,315,469,263,469),(126,469),(74,469,57,451,39,382)),
            P((11,380),(24,512),(393,512),(406,380),(374,375),
              (352,442,337,456,288,456),(129,456),(80,456,65,442,43,375))))
        g('К',w['k'],post(x),list(p['k'].contours)[-1])
        # Leave the centre of м just below the baseline.
        a,b=v(65,61),v(447,482)
        light=v(43,55)
        g('М',b+s+x,foot(a,stem=light),foot(b),
          P((a-serif,512),(a+s+13,512),(v(277,302),v(129,169)),(b-9,512),
            (b+s+serif,512),(b+s+serif,512-tip),
            (b+s+9,504-tip,b+s,490-tip,b+s,413),(b+s,68),(b,68),
            (b,v(419,405)),(v(269,296),-7),(v(239,258),-7),
            (a+light,v(417,409)),(a+light,66),(a,66),(a,413),
            (a,490-tip,a-9,504-tip,a-serif,512-tip)))

    # Mirror the two flaring legs, keeping the centre clear where they meet.
    leg=list(p['K' if caps else 'k'].contours)[-1]
    z=size(349,373,273,303)
    shaft=size(76,108,69,99)
    f=size(.90,.89,.91,.90)
    start=size(157,191,139,170)
    wing=flip(leg,f,1,z+shaft-start*f)
    ww=2*z+shaft
    g('Ж',ww,post(z,stem=shaft),wing,flip(wing,-1,1,ww))
    # When three uprights share the base, retain the same white intervals
    # as in м. Use short tails, below the right-hand vertical only.
    step=size(273,295,213,232)
    for count,A,B in [(2,'Ц','Џ'),(3,'Ш','Щ')]:
        end=r if count==2 else x+step*2
        stem=s if count==2 else s-v(3,7)
        posts=[post(z,False,True,stem) for z in ([x,end] if count==2 else [x,x+step,end])]
        slab=parts(*posts,rect(x,0,end+stem,bar),foot(x,r=0,stem=stem),foot(end,l=0,stem=stem))
        ww=end+stem+x
        tail=size(145,151,132,137)
        t=ww-12
        corner=P((end-89,0),(end-89,bar),(t,bar),(t-7,-tail),
                 (t-v(36,44),-tail),(t-50,-35,t-63,0,end-89,0))
        if count==2:
            g(A,ww+9,slab,corner)
            m=ww//2
            g(B,ww,slab,P((m-s//2,17),(m+s//2,17),(m+v(20,30),-tail),(m-v(20,30),-tail)))
        else:
            g(A,ww,slab)
            g(B,ww+9,slab,corner)

    # Rolled left terminal of Л. On Д this becomes a straight landing
    # behind the cross stroke, with two descending spurs.
    end=r+v(5,13)
    z=size(165,172,133,138)
    light=v(49,61) if caps else v(44,56)
    link=parts(rect(z-6,h-bar,end+s,h),top(end,l=0),rect(end,0,end+s,h))
    depth=size(260,278,200,220)
    roll=P((z,h-117),(z,h-51,z-10,h-40,z-57,h-tip),(z-57,h),
           (z+light,h),(z+light,h-100),
           (z+light-8,depth,z+light-32,-12,v(68,74),-12),
           (31,-12,10,11,10,v(45,58)),(10,v(72,96),27,v(90,118),v(51,65),v(90,118)),
           (v(77,96),v(90,118),v(83,109),v(66,91),v(97,121),v(66,91)),
           (z-9,v(66,91),z-6,depth,z,h-117))
    g('Л',end+s+x,link,foot(end),roll)
    side=size(150,156,127,135)
    ww=end+s+size(102,103,87,91)
    flap=P((12,bar),(181,bar),(181,0),(79,0,63,-23,47,-side),(20,-side))
    g('Д',ww,link,rect(52,0,ww-52,bar),flap,flip(flap,-1,1,ww),
      P((z,h-117),(z,h-51,z-10,h-40,z-57,h-tip),(z-57,h),(z+light,h),
        (z+light,h-102),(z+light-13,depth,z,134,113,18),
        (49,18),(z-42,140,z-11,depth,z,h-117)))

    # Bowl shared by soft and hard signs, and the right half of Љ and Њ.
    # Each quarter is as full as that of o.
    flat=size(54,54,42,42)
    def turn(x,y,r,mid,k=.57):
        return x+(r-x)*k,y,r,mid+(y-mid)*k,r,mid
    def bowl(z,high):
        edge=z+size(370,402,298,334)
        y=high//2
        sw=size(89,129,81,116)
        left=z+s
        return parts(
            P((left-10,high),(left+flat,high),turn(left+flat,high,edge,y+9),
              (edge,(y+9)*.43,left+flat+(edge-left-flat)*.57,0,left+flat,0),(left-10,0)),
            cut(P((left,high-bar),(left,bar+2),(left+14,bar,left+30,bar),
                  turn(left+30,bar,edge-sw,y-5),
                  (edge-sw,y-5+(high-bar-y+5)*.57,left+30+(edge-sw-left-30)*.57,high-bar,
                   left+30,high-bar))))
    high=size(379,391,286,299)
    bw=size(477,501,387,416)
    left=parts(top(x),rect(x,0,x+s,h-70),foot(x,r=0))
    g('Ь',bw,left,bowl(x,high))
    if caps:
        g('Б',bw+9,top(x,r=0),rect(x,0,x+s,h),foot(x,r=0),roof(bw-45),bowl(x,high))
    add=size(106,119,87,96)
    z=x+add
    g('Ъ',bw+add,shift(bowl(x,high),add),rect(z,0,z+s,h),top(z,l=0),foot(z,r=0),
      P((12,h-reach),(27,h),(z+19,h),(z+19,h-bar),(z-45,h-bar),
        (74,h-bar,60,h-76,12+spur,h-reach-5)))
    y=bw+x-10
    g('Ы',y+s+x,get('Ь'),post(y))
    g('Љ',end+bw-x,link,roll,foot(end,r=0),bowl(end,high))
    g('Њ',r+bw-x,post(x),top(r),rect(r,0,r+s,h-74),foot(r,r=0),
      rect(x+32,high-bar,r+16,high),bowl(r,high))
    if not caps:
        # Two full bowls and a short, unbroken central join.
        hi=v(287,298)
        g('В',bw,left,bowl(x,hi),
          v(P((122,512),(199,512),(289,512,343,475,343,408),
              (343,354,310,299,247,269),(135,269)),
            P((156,512),(228,512),(325,512,381,474,381,408),
              (381,344,345,305,285,267),(162,267))),
          cut(v(P((139,470),(139,287),(182,287),(234,287,264,338,264,398),
                  (264,443,243,470,194,470)),
                P((170,460),(170,298),(202,298),(242,298,269,338,269,391),
                  (269,437,251,460,211,460)))))

    # Ч narrows only the thin part of the join. Use the same returning
    # stroke as on u, at the waist of the capital.
    mid=size(293,288,213,212)
    g('Ч',width,top(x),post(r),
      P((x,h-74),(x+s,h-74),(x+s,mid+139),
        (x+s,mid+78,x+s+31,mid+bar+5,(r+x+s)//2,mid+bar+5),
        (r-53,mid+bar+5,r-20,mid+bar+25,r+13,mid+bar+49),
        (r+13,mid+bar-6),(r-34,mid+11,r-76,mid,(r+x+s)//2-25,mid),
        (x+47,mid,x,mid+52,x,mid+149)))
    # A restrained, slightly narrower O makes room for the joining bar.
    o='O' if caps else 'o'
    dx=x+s+size(46,50,37,42)
    factor=.958
    g('Ю',round(w[o]*factor)+dx,post(x),flip(p[o],factor,1,dx),
      rect(x+26,h//2-bar//2,dx+78,h//2+(bar+1)//2))
    if caps:
        g('Я',w['R'],flip(p['R'],-1,1,w['R']))
    else:
        g('Я',width,post(r,bottom=True,head=False),top(r,l=0),
          v(P((315,512),(200,512),(95,512,41,461,41,377),
              (41,308,86,264,152,246),(108,221,91,148,61,89),
              (39,46,26,34,7,29),(7,0),(91,0),(155,63,153,225,231,225),(315,225)),
            P((338,512),(213,512),(93,512,36,466,36,375),
              (36,309,79,265,147,247),(111,226,90,156,57,90),
              (40,56,24,41,7,36),(7,0),(126,0),(179,66,186,217,253,217),(338,217))),
          cut(v(P((300,470),(236,470),(160,470,124,433,124,373),
                  (124,301,167,267,236,267),(300,267)),
                P((322,458),(266,458),(191,458,152,429,152,370),
                  (152,303,189,270,262,270),(322,270)))))

    # The oval of ф rises all the way to x-height. A taller post and a
    # shorter oval keep the same white space inside the capital.
    a=size(265,285,221,239)
    ww=2*a+s
    top_y=size(609,612,524,524)
    low=size(87,84,-12,-12)
    half=size(224,249,189,212)
    y=(top_y+low)//2
    weight=size(88,125,79,111)
    inside=a-half+weight
    leaf=parts(P((a+17,top_y),(a,top_y),(a-half+90,top_y,a-half,y+142,a-half,y-12),
                 (a-half,low+99,a-half+71,low,a,low),(a+17,low)),
               cut(P((a,top_y-bar),(inside+47,top_y-bar,inside,y+102,inside,y+21),
                     (inside,y-96,inside+39,low+bar,a,low+bar))))
    stem=post(a) if caps else d.stem_piece(a,746,-220)
    g('Ф',ww,stem,leaf,flip(leaf,-1,-1,ww,top_y+low))


def round_forms(d):
    p,w,v,g=d.paths,d.widths,d.v,d.put
    # Rounded top of б nests just under the long, rising head stroke.
    g('б',w['o'],
      v(P((360,766),(386,759),(358,652,334,639,230,615),
          (138,594,87,524,79,389),(109,468,164,515,233,515),
          (332,515,392,419,392,277),(392,111,314,-12,198,-12),
          (84,-12,32,96,32,284),(32,544,95,644,228,688),
          (308,714,340,710,360,766)),
        P((380,771),(413,761),(390,638,356,620,247,600),
          (158,584,99,524,84,398),(119,475,180,520,254,520),
          (356,520,423,419,423,277),(423,105,339,-12,212,-12),
          (85,-12,28,94,28,289),(28,544,90,647,237,691),
          (327,717,360,713,380,771))),
      cut(v(P((113,288),(113,153,153,32,230,32),(283,32,311,106,311,222),
              (311,355,272,470,195,470),(142,470,113,390,113,288)),
            P((144,286),(144,144,179,43,246,43),(288,43,307,108,307,220),
              (307,361,276,465,208,465),(164,465,144,391,144,286)))))
    # Two bowls with an open cut on the left and a firm horizontal at the waist.
    g('З',v(461,496),
      v(P((43,526),(57,668),(102,695,156,710,215,710),
          (330,710,403,649,403,551),(403,451,347,397,267,367),
          (373,354,429,292,429,201),(429,73,329,-14,202,-14),
          (117,-14,61,6,24,52),(33,182),(60,184),(77,90,125,34,206,34),
          (284,34,337,90,337,181),(337,283,274,337,174,337),
          (126,337),(126,386),(158,386),(252,386,316,445,316,540),
          (316,621,271,663,205,663),(145,663,99,622,70,520)),
        P((39,525),(55,669),(108,697,167,710,230,710),
          (361,710,438,651,438,553),(438,453,377,397,299,370),
          (401,354,468,298,468,203),(468,66,358,-14,212,-14),
          (130,-14,64,5,21,46),(29,187),(65,190),(87,97,139,46,211,46),
          (285,46,336,94,336,180),(336,279,280,331,180,331),
          (128,331),(128,392),(160,392),(252,392,313,445,313,541),
          (313,617,272,650,210,650),(157,650,107,609,74,517))))
    g('з',v(357,390),
      v(P((33,383),(43,490),(80,513,120,524,165,524),
          (253,524,311,477,311,409),(311,337,263,293,204,274),
          (279,262,329,216,329,148),(329,52,249,-12,151,-12),
          (94,-12,48,4,21,34),(28,137),(51,140),(64,71,103,31,155,31),
          (211,31,249,70,249,135),(249,208,203,248,135,248),
          (95,248),(95,289),(120,289),(185,289,236,334,236,399),
          (236,453,206,482,159,482),(114,482,79,451,56,377)),
        P((31,380),(42,491),(79,512,129,524,184,524),
          (292,524,348,481,348,409),(348,336,297,295,235,275),
          (313,262,366,215,366,148),(366,50,279,-12,164,-12),
          (100,-12,49,1,18,32),(27,140),(58,143),(74,76,109,40,163,40),
          (215,40,251,74,251,134),(251,207,214,242,141,242),
          (97,242),(97,295),(124,295),(186,295,240,334,240,403),
          (240,450,215,472,170,472),(126,472,91,444,62,372))))
    for A,B,c,h,bar in [('Э','Є','C',358,v(48,61)),('э','є','c',256,v(43,55))]:
        base=p[c]
        left=w[c]-v(170,176) if c=='C' else w[c]-v(120,129)
        horizontal=P((68,h+bar//2),(left-70,h+bar//2),
            (left-30,h+bar//2,left-23,h+bar//2+9,left-15,h+bar//2+38),
            (left+9,h+bar//2+38),(left+9,h-bar//2-38),(left-15,h-bar//2-38),
            (left-23,h-bar//2-9,left-30,h-bar//2,left-70,h-bar//2),(68,h-bar//2))
        g(B,w[c],base,horizontal)
        g(A,w[c],flip(p[B],-1,1,w[c]))
    # У has a round return on the baseline, independent of the descender of у.
    ww=v(534,575)
    a,b,c,f=v(45,40),v(135,171),v(438,468),v(490,534)
    g('У',ww,arms(696,d.tip+2,(a,b,c,f),(a-8,59,62,ww-8-f),
        v([(244,193),(210,101,181,58,148,58),(119,58,112,99,75,99),
           (50,99,30,79,30,50),(30,12,58,-14,103,-14),
           (186,-14,241,51,294,191)],
          [(247,206),(213,122,185,84,152,84),(122,84,121,130,81,130),
           (44,130,21,105,21,62),(21,18,50,-14,101,-14),
           (195,-14,258,58,314,204)]),
        [(v(286,318),v(298,348))]))


def serbian(d):
    # Keep two independent heights on the barred ascenders. On the lower
    # case the arch springs from below the bar as on ħ.
    v,g,p,w=d.v,d.put,d.paths,d.widths
    x,r=v(64,59),v(300,322)
    bar=rect(9,v(569,560),v(318,350),v(611,616))
    stem,foot,arch,right,flag,_=p['ħ'].contours
    g('ћ',w['h'],stem,foot,arch,right,flag,bar)
    g('ђ',w['h'],stem,foot,arch,flag,bar,
      shift(list(p['j'].contours)[-1],r-v(67,63)))
    x=v(144,136)
    r=v(398,425)
    ww=v(542,603)
    roof=v(P((14,546),(30,696),(391,696),(409,546),(381,540),
             (360,620,340,648,281,648),(147,648),(84,648,66,615,41,540)),
           P((11,542),(27,696),(412,696),(429,542),(394,534),
             (369,616,351,635,295,635),(147,635),(91,635,71,607,46,534)))
    left=parts(roof,rect(x,66,x+d.cap,662),d.foot(x,cap=True))
    arch=v(P((220,401),(255,473,296,510,355,510),(438,510,479,449,479,345),
             (479,61),(398,61),(398,327),(398,412,374,451,328,451),
             (286,451,249,399,220,317)),
           P((250,401),(287,478,337,515,404,515),(494,515,546,457,546,349),
             (546,69),(425,69),(425,327),(425,404,404,444,352,444),
             (306,444,275,390,250,303)))
    g('Ћ',ww,left,arch,d.foot(r,cap=True))
    g('Ђ',ww,left,arch,
      v(P((398,126),(479,126),(479,25),(479,-130,407,-235,307,-235),
          (249,-235,216,-206,216,-163),(216,-136,233,-116,258,-116),
          (281,-116,291,-135,300,-156),(308,-176,318,-187,335,-187),
          (377,-187,398,-109,398,5)),
        P((425,130),(546,130),(546,30),(546,-142,455,-241,326,-241),
          (260,-241,222,-211,222,-163),(222,-127,245,-105,275,-105),
          (301,-105,316,-123,324,-146),(331,-167,342,-180,359,-180),
          (399,-180,425,-100,425,12))))

