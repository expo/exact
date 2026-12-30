"""Ligatures, accented forms, and letters with additional strokes."""
import unicodedata
import pathops
from penhand import still, roll
from outline import parts, line as P, shift, rect, flip
from accents import HOOKS, capital_dots


def additions(d):
    v,g,p,w=d.v,d.put,d.paths,d.widths
    x,r,s=d.first,d.last,d.stem
    for c,b in [('ø','o'),('Ø','O')]:
        # The bar loses a little perpendicular weight on the lean.
        bar=list(p[c].contours)[-1]
        g(c,w[b],p[b],flip(bar,1.035,1,-w[b]*.026))
    g('ð',w['ð'],roll(p['ð'],w['ð']/2,.055))
    g('ə',w['e'],flip(p['e'],-1,-1,w['e'],512))
    for c,b in [('Ħ','H'),('ł','l'),('ŀ','l'),('ŧ','t')]:
        dx={'Ħ':18,'ł':21}.get(c,0)
        g(c,w[c],shift(p[b],dx),list(p[c].contours)[-1])
    def barred(ch,b,z):
        head=v(P((0,530),(0,654),(0,679,-8,686,-43,679),(-49,704),
                 (0,721,31,734,66,746),(78,746),(78,530)),
               P((0,530),(0,662),(0,684,-9,692,-41,689),(-48,720),
                 (11,733,54,743,99,750),(114,750),(114,530)))
        base=parts(*[q for q in p[b].contours if q.bounds[3]<740])
        bar=rect(z-v(60,63),v(568,564),z+s+v(52,55),v(611,620))
        g(ch,w[b]+10*(b=='d'),base,shift(head,z),bar)
    barred('đ','d',v(282,306))
    barred('ħ','h',x)
    g('₫',round(w['đ']*.9),flip(p['đ'],.88,.88),rect(26,v(-98,-109),round(w['đ']*.9)-26,-53))
    g('¢',w['¢'],flip(p['c'],1.055,1.1,3),
      v(P((160,-90),(194,-90),(270,668),(236,668)),
        P((166,-90),(213,-90),(293,668),(246,668))))
    g('ª',w['ª'],flip(p['a'],.62,.636,10,341),list(p['ª'].contours)[-1])
    g('ß',v(461,509),v(
        P((158,50),(158,-106,99,-204,17,-226),(8,-199),(66,-172,82,-92,82,40),
          (82,493),(82,664,146,757,253,757),(329,757,386,698,386,614),
          (386,536,347,484,289,415),(380,354,431,283,431,186),
          (431,71,368,-12,281,-12),(258,-12,236,-8,218,4),
          (215,42,210,88,204,122),(227,128),(240,64,265,32,297,32),
          (334,32,356,77,356,149),(356,233,311,300,233,371),(233,410),
          (281,474,310,524,310,599),(310,672,282,712,242,712),
          (185,712,158,653,158,512)),
        P((187,50),(187,-112,106,-210,14,-232),(4,-197),(63,-168,76,-83,76,44),
          (76,495),(76,668,152,759,281,759),(380,759,433,700,433,618),
          (433,538,389,482,325,420),(418,358,484,282,484,177),
          (484,63,408,-12,304,-12),(279,-12,254,-6,234,6),
          (231,48,225,94,217,131),(247,139),(268,74,292,43,326,43),
          (360,43,376,83,376,144),(376,223,338,280,245,365),(245,415),
          (292,482,323,536,323,597),(323,672,297,704,256,704),
          (205,704,187,640,187,525))))
    g('ſ',w['f']-8,pathops.op(p['f'],rect(v(166,193),420,300,540),pathops.PathOp.DIFFERENCE))
    g('ĳ',v(409,464),p['i'],shift(p['j'],v(187,209)))
    d.eng_tail=v(
        P((301,131),(301,-16),(301,-124,274,-191,241,-191),
          (227,-191,222,-180,215,-164),(206,-141,196,-128,177,-128),
          (156,-128,141,-146,141,-170),(141,-207,171,-235,211,-235),
          (315,-235,379,-147,379,-19),(379,131)),
        P((321,131),(321,-15),(321,-123,303,-181,277,-181),
          (262,-181,258,-170,249,-150),(240,-131,224,-115,201,-115),
          (172,-115,151,-137,151,-168),(151,-210,189,-239,244,-239),
          (363,-239,435,-151,435,-12),(435,131)))
    g('ŋ',w['n']-10,d.start(x),d.arch(x+s,r),d.eng_tail)
    # Merge the sloping eye of e into a or o. The shoulder of a reaches
    # only as far as the shared curve, avoiding a spike at the junction.
    eye=list(p['e'].contours)[1]
    for c,dx in [('æ',v(228,258)),('œ',v(269,289))]:
        # The shared stroke has its own left edge at the waist.
        right=v([(dx+292,524,dx+342,479,dx+342,410),
                 (dx+342,301,dx+255,233,dx+108,210),
                 (dx+108,111,dx+150,44,dx+212,44),(dx+261,44,dx+305,74,dx+341,132),
                 (dx+358,118),(dx+317,31,dx+257,-12,dx+185,-12)],
                [(dx+337,524,dx+388,478,dx+388,405),
                 (dx+388,293,dx+290,222,dx+137,201),
                 (dx+138,108,dx+176,51,dx+239,51),(dx+298,51,dx+341,85,dx+378,148),
                 (dx+399,129),(dx+356,35,dx+290,-12,dx+209,-12)])
        if c=='æ':
            outline=v(P((31,207),(31,394,115,524,221,524),
                        (260,524,292,509,318,465),(354,505,394,524,449,524),
                        *right,(342,-12,288,41,259,146),
                        (225,47,180,-12,124,-12),(67,-12,31,81,31,207)),
                      P((27,202),(27,393,121,524,243,524),
                        (299,524,334,511,368,466),(413,505,455,524,506,524),
                        *right,(375,-12,319,42,285,140),
                        (246,46,198,-12,143,-12),(68,-12,27,76,27,202)))
            white=list(d.bowl(v(257,281)).contours)[1]
        else:
            outline=v(P((31,239),(31,402,108,524,219,524),
                        (276,524,321,486,347,429),(384,489,430,524,490,524),
                        *right,(400,-12,360,13,331,68),
                        (297,16,250,-12,194,-12),(94,-12,31,91,31,239)),
                      P((27,232),(27,403,111,524,240,524),
                        (298,524,348,490,377,439),(419,496,472,524,537,524),
                        *right,(438,-12,391,14,358,60),
                        (317,16,270,-12,210,-12),(98,-12,27,88,27,232)))
            white=list(p['o'].contours)[1]
        g(c,w['e']+dx,outline,white,shift(eye,dx))


def marks(d,model):
    g,v,p,w=d.put,d.v,d.paths,d.widths
    centres=dict(a=v(213,234),e=v(195,211),c=v(193,210),g=v(200,214),
        i=v(103,116),j=v(120,137),h=v(103,116),l=v(103,116),r=v(166,185),
        E=v(235,251),C=v(295,310),A=v(272,292),U=v(275,294),R=v(243,260),
        G=v(307,325),J=v(170,182),L=v(117,131),D=v(248,267))
    def extra(c,b):
        # Separate the mark from the model before mounting it on its new base.
        body={'i':model.dotless_i,'j':model.dotless_j}.get(b,model.paths[b])
        return parts(*list(model.paths[c].contours)[len(list(body.contours)):])
    d.marks={k:tuple(still(m, (m.bounds[1]+m.bounds[3])/2, .7 if k in '̈̇' else .44)
                     if m else None for m in seq) for k,seq in model.marks.items()}
    for c in list(p):
        if len(c)!=1 or (ord(c)>0x2ff and c not in "ẀẁẂẃẄẅỲỳ"):
            continue
        seq=unicodedata.normalize('NFD',c)
        if len(seq)!=2:
            continue
        b,m=seq
        if m not in d.marks:
            continue
        if c in 'ďľťĽ':
            continue
        base={'i':d.dotless_i,'j':d.dotless_j}.get(b,p[b])
        tag=1 if b in 'ij' else 2 if b.isupper() or b in 'hl' else 0
        accent=d.marks[m][tag]
        if b in 'IJh' and m in '̂̃̄̆':
            accent=flip(accent,.79,1)
        if c=='Ï':
            accent=capital_dots(d.marks[m])
        if b in 'hl':
            accent=shift(accent,0,42)
        if c=='ĝ':
            accent=shift(accent,0,13)
        g(c,w[b],base,shift(accent,centres.get(b,w[b]//2)))
    for c,b,delta in [('ď','d',-12),('ľ','l',6),('ť','t',-1),('Ľ','L',0)]:
        g(c,w[b]+{'ď':v(45,54),'ľ':v(81,97)}.get(c,0),
          p[b],shift(still(extra(c,b),655,.5),delta))
    for c in '¨´`¯':
        g(c,w[c],still(p[c],665,.6))
    for c in 'çÇŞşŢţĢĶķĻļŅņŖŗȘșȚțģĮĄĘęŲ':
        b=unicodedata.normalize('NFD',c)[0]
        mark=extra(c,b)
        if c in 'ĢĶķĻļŅņŖŗȘșȚțģ':
            mark=still(mark,-120 if c!='ģ' else 690,.42)
        dx={'ķ':-10,'ŗ':-14,'ș':-8,'ş':-7,'ţ':-10,'ț':-10,'ç':-6,'ę':-33,'Ą':-1}.get(c,0)
        g(c,w[b],p[b],shift(mark,dx))
    for c in HOOKS:
        b=unicodedata.normalize('NFD',c)[0]
        x={'i':d.first,'u':d.last,'a':v(280,304)}[b]
        # The hook is drawn out of the low point of the tail. A short
        # version turns back earlier before j, leaving the descent clear.
        for short in (False,True):
            reach=v(42,57) if short else v(79,97)
            hook=v(P((37,19),(99,13),(48,-18,-14,-69,-14,-118),
                     (-14,-151,-2,-170,18,-170),
                     ((31 if short else 44),-170,reach-12,-155,reach,-137),(reach+16,-152),
                     (reach-2,-194,34,-216,4,-216),
                     (-47,-216,-77,-186,-77,-134),(-77,-78,-16,-27,37,19)),
                   P((45,22),(135,19),(68,-21,-4,-71,-4,-114),
                     (-4,-147,10,-164,31,-164),
                     ((44 if short else 52),-164,reach-10,-152,reach,-136),(reach+20,-152),
                     (reach-3,-196,58,-224,13,-224),
                     (-51,-224,-89,-190,-89,-133),(-89,-74,-13,-23,45,22)))
            if b=='i':
                hook=flip(hook,v(.92,.82),1,v(6,15))
            g(c+('.beforej' if short else ''),w[b],p[b],shift(hook,x))
