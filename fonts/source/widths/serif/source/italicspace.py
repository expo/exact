"""Fitting for the written forms. Use the actual contours at style changes."""
from collections import defaultdict
from unicodedata import normalize, category

import numpy as np
from fontTools.pens.basePen import BasePen
from kerning import extend,sides
from accents import HOOKS
from indices import SUP, SUB
from spacing import TABULAR


class Profile(BasePen):
    """Horizontal ink limits in four-unit strips. Include both ends of
    each segment, and the intermediate ordinates traversed by long edges.
    """
    def __init__(self,glyph):
        super().__init__(None)
        self.left=[2048]*330
        self.right=[-2048]*330
        glyph.draw(self,None)

    def _moveTo(self,p):
        self.start=self.last=p

    def _lineTo(self,p):
        a,b=self.last
        x,y=p
        self.last=p
        if y<b:
            a,b,x,y=x,y,a,b
        lo,hi=int((b+280)//4),int((y+280)//4)
        if lo!=hi:
            rate=(x-a)/(y-b)
            first=a+rate*(lo*4-276-b)
            for i in range(lo,hi):
                self.left[i]=min(self.left[i],a,first)
                self.right[i]=max(self.right[i],a,first)
                a,first=first,first+4*rate
        self.left[hi]=min(self.left[hi],a,x)
        self.right[hi]=max(self.right[hi],a,x)

    def _qCurveToOne(self,b,c):
        a=self.last
        for i in range(1,9):
            t=i/8
            u=1-t
            self._lineTo((u*u*a[0]+2*t*u*b[0]+t*t*c[0],
                          u*u*a[1]+2*t*u*b[1]+t*t*c[1]))

    def _closePath(self):
        self._lineTo(self.start)


def profiles(chars,glyphs,adv,name):
    shapes=[Profile(glyphs[name(c)]) for c in chars]
    left=np.floor([q.left for q in shapes]).astype('int16')
    right=np.ceil([q.right for q in shapes]).astype('int16')
    return left,right-np.array([[adv[c]] for c in chars],dtype='int16')


def nearby(a,b,radius=2):
    # A cut close to the baseline needs room just above and below as well.
    edge=a.copy()
    for n in range(1,radius+1):
        np.maximum(edge[:,n:],a[:,:-n],out=edge[:,n:])
        np.maximum(edge[:,:-n],a[:,n:],out=edge[:,:-n])
    result=np.empty((len(a),len(b)),dtype='int16')
    for i,row in enumerate(edge):
        result[i]=np.max(row-b,axis=1)
    return result


def optical(chars,approved,bold):
    kern=extend(set(chars),approved,bold)
    left,right=defaultdict(list),defaultdict(list)
    for c in chars:
        a,b=sides(c)
        left[a].append(c)
        right[b].append(c)
    variants=defaultdict(list)
    for c in chars:
        variants[normalize('NFD',c[0])[0]].append(c)
    def k(letters,following,n):
        for a in letters:
            for b in following:
                for l in right[a] or variants[a]:
                    for r in left[b] or variants[b]:
                        kern[l,r]=n

    # The new entries and tails replace the upright's short serifs.
    # Tune below the high, overhanging end of f separately from its top.
    line='adihklmnu'
    round_l='acdeoqæœ'
    ups='vwy'
    stops='.,…'
    k(line,ups,-12)
    k(line,'f',-10)
    k(line,round_l,9 if bold else 6)
    k(line,'s',8)
    k('a','a',12 if bold else 9)
    k(line,'x',2)
    k('obp',ups,-10)
    k('obp','xz',-10)
    k('obp','f',-14)
    k('obp',stops,-11)
    k('esæœc',ups+'f',-7)
    k('c',round_l,-5)
    k('eæœ',round_l,0)
    k('eæœ','s',4)
    k('eæœ','t',6)
    k('r',round_l,-22)
    k('r','gs',-12)
    k('r','vwxy',17 if bold else 11)
    k('r','inmu',3)
    k('r','p',5)
    k('r','r',35 if bold else 9)
    k('r','t',10)
    k('r',stops,-48)
    k('r','-–—',-19)
    k('r','’”',7)
    k('t',round_l,-7)
    k('t','inmpru',-5)
    k('t','s',0)
    k('k',round_l,-11)
    k('k','gs',-5)
    k('k','inmpru',-3)
    k('x',round_l,-18)
    k('x','gs',-10)
    k('x','inmpru',-4)
    k('kxyvw','-–—',-15)
    k('z',round_l,-10)
    k(ups,round_l,-10)
    k(ups,'s',-5)
    k(ups,'inmrpu',-4)
    k(ups,stops,-35)
    k('vwxy','vwxy',4)
    k('vwxy','f',0)
    k('g',round_l,-4)
    k('g','inmpruvwxzy',4)
    k('g','f',14)
    k('g','y',7)
    k('y','i',10)
    k('gjy','j',15)
    k('j','j',5)
    k('f',round_l,-57)
    k('f','gs',-43)
    k('f','nmrup',-38)
    k('f','vwxyz',-34)
    k('f','t',-22)
    k('f','fj',-26)
    k('f','bhk',-15)
    k('f','li',-10 if bold else -19)
    k('f','ß',-25)
    k('f',stops,-82)
    k('f','-–—',-32)
    k('f',':;',-23)
    k('f','‘“',-14)
    k('f',' ',-14)
    k('R','TVW',-16)
    k('R','Y',-27)
    k('RK',round_l,-9)
    k('RK','HIEBDNMPRKL',5)
    k('Y',round_l,-88)
    k('T',round_l,-71)
    k('T','mnpru',-39)
    k('T',ups+'xz',-26)
    k('V',round_l,-61)
    k('W',round_l,-48)
    k('A','W',-79)
    k('V','A',-104)
    k('W','A',-92)
    k('Y','A',-101)
    k('P',round_l,-25)
    k('L',ups,-23)
    k('I','nmpu',-17)
    k('F','sg',-30)
    k('L','T',-69)
    k('W','J',-24)
    k('V','J',-30)
    k('A','T',-73)
    k('VY','vwxy',-13)
    k('‘“',round_l,-23)
    k('‘“','sg',-15)
    k('‘“','inprum',-10)
    k('’',round_l,-25)
    k('’','ts',-13)
    k('’','nmr',-10)
    k('([','aocqe',-10)
    k('ocae',')]',-7)
    k('Q','fjyg',24)
    k('q','j',18)
    k('q([{','y',11)
    k('([{','j',18)
    k('γ','ιοαε',-9)
    k('ν','οαεσ',-13)
    k('οερ','νχγ',-10)
    k('τ','αεο',-16)
    k('кκ','еоасєαοε',-14)
    k('ГТ','аеоєс',-50)
    k('У','аеоєс',-44)
    k('се','у',-9)
    written(kern,chars)
    for a in HOOKS:
        alt=a+'.beforej'
        for b in chars:
            if (b,a) in kern:
                kern[b,alt]=kern[b,a]
    return kern


def written(kern,chars):
    """Cursive г д и п т ц ш щ џ are spaced by the Latin strokes they are made
    of, not by the uprights whose place they take."""
    twins=dict(zip('гдиптцшщџ',['sc','qq','uu','nn','mm','uu','uu','uu','uu']))
    def twin(c,side):
        return twins.get(normalize('NFD',c[0])[0],c*2)[side] if c[0].islower() else c
    for a in chars:
        for b in chars:
            l,r=twin(a,1),twin(b,0)
            if (l,r)!=(a,b):
                kern.pop((a,b),None)
                if (l,r) in kern:
                    kern[a,b]=kern[l,r]
    for lhs,rhs,n in [('г','аое',-5),('д','аоеє',5),('аое','г',-6),
                      ('ТГ','г',-40),('ТГ','д',-52),('укж','д',-15)]:
        for a in lhs:
            for b in rhs:
                kern[a,b]=n


def fit(d,gs,uprights,approved,name):
    chars=sorted(c for c in d.paths if len(c)==1 or c.endswith('.beforej'))
    # The balance line for capitals is higher than for lowercase. Moving
    # the whole group keeps the gap within an all-caps word even.
    d.offset={}
    d.raw=d.widths.copy()
    for c in chars:
        g=gs[name(c)]
        if not g.numberOfContours:
            continue
        base=normalize('NFD',c[0])[0]
        dx=0
        if c.isupper():
            dx=-26 if d.bold else -32
            if base in 'ΑАAΛΔЯЉЛДÆΣΞΩSЅЗ':
                dx=-8
            if base in 'VWYUΥΨ':
                dx=-54
            if base in 'У':
                dx=-26
            if base in 'MNΜΝМНXZΧХΖ':
                dx=-22 if d.bold else -27
            if base in 'JЈ':
                dx=-6
            dx=max(dx,-87-g.xMin)
        elif c[0].islower() and g.xMin>=-8:
            dx=-14
            if base in 'rdliіĳ':
                dx=-18
        elif c.isdecimal():
            dx=-11
        # Centre the small figures nearer their own midline, with some
        # offset left to tuck them over and under the preceding letter.
        elif c in SUP:
            dx=-34
        elif c in SUB:
            dx=23 if c=='₇' else 32
        d.offset[c]=dx
        if dx:
            g.coordinates.translate((dx,0))
            g.recalcBounds(None)
    lhs,rhs=profiles(chars,gs,d.widths,name)
    guard=nearby(rhs,lhs)
    kern=optical(chars,approved,d.bold)
    # Resolve conflicts, especially those between secondary marks.
    for i,a in enumerate(chars):
        for j in np.nonzero(guard[i]>-20)[0]:
            b=chars[j]
            if a==b=='_':
                continue
            kern[a,b]=max(kern.get((a,b),0),int(guard[i,j])+19)
    index={c:i for i,c in enumerate(chars)}
    for (a,b),n in list(kern.items()):
        if a not in index or b not in index:
            del kern[a,b]
        elif n<0:
            kern[a,b]=max(n,int(guard[index[a],index[b]])+19)

    # A Regular quote at the end of an italic run cannot see italic GPOS.
    # Carry the projecting ink in the advance, returning the extra space
    # on the appropriate side only between glyphs of this face.
    opening='([“‘{«‹\'"'
    closing=')]”’}»›!?\',.:;"'
    before=np.vstack([profiles(opening,u,model.widths,name)[1] for model,u in uprights])
    after=np.vstack([profiles(closing,u,model.widths,name)[0] for model,u in uprights])
    lead=nearby(before,lhs).max(axis=0)
    trail=nearby(rhs,after).max(axis=1)
    pads=[defaultdict(list),defaultdict(list)]
    for i,c in enumerate(chars):
        gl=gs[name(c)]
        if not gl.numberOfContours:
            continue
        l,r=0,max(0,gl.xMax-d.widths[c]-86)
        if c[0].isalnum() or category(c[0])=='Sc' or c in '&@%‰!?/⁄':
            # Round ends next to a square bracket need a little extra
            # air, particularly at the very tip of a long descender.
            kind=normalize('NFD',c[0])[0]
            gap=14 if not kind.isalpha() or kind in 'fjypgJјуЈр' else 7
            l=max(0,int(lead[i])+gap)
            r=max(r,int(trail[i])+gap)
        for side,pad in enumerate([l,r]):
            if pad:
                pads[side][(pad+3)//4*4].append(c)
    # A tail reaches into the word space, so half of the room before it stays there.
    for n,seq in pads[0].items():
        for b in seq:
            if normalize('NFD',b[0])[0] in 'fjypgJјуЈрρµμβφχγη':
                for a in ' \u00a0':
                    if a in index:
                        kern[a,b]=kern.get((a,b),0)+n//2
    # The leading allowance of j may exceed a hair space. Keep at
    # least a small positive pen advance even in this combination.
    for n,seq in pads[0].items():
        for a in chars:
            if d.widths[a]<=n+8:
                for b in seq:
                    kern[a,b]=max(kern.get((a,b),0),n+8-d.widths[a])
    return kern,pads


def tabular_edges(kern,chars,gs,widths,name):
    # Only the boundary between text and tabular figures can move.
    # Inside a number preserve the advance of every digit and stop.
    tab=[name(c)+'.tnum' for c in TABULAR]
    tl,tr=profiles(tab,gs,widths,name)
    lhs,rhs=profiles(chars,gs,widths,name)
    for first,last,edges in [(chars,tab,nearby(rhs,tl)),(tab,chars,nearby(tr,lhs))]:
        for i,j in zip(*np.nonzero(edges>-19)):
            kern[first[i],last[j]]=int(edges[i,j])+19


def groups(kern,pads,chars,name):
    rows=['feature kern {','lookupflag IgnoreMarks;']
    for (a,b),n in sorted(kern.items()):
        if n:
            rows.append('pos %s %s %d;'%(name(a),name(b),n))
    def group(seq):
        return '['+' '.join(map(name,sorted(seq)))+']'
    all_chars=group(chars)
    for i,room in enumerate(pads):
        rows.append('lookup margin%d {'%i)
        rows.append('lookupflag IgnoreMarks;')
        for n,letters in sorted(room.items()):
            side=group(letters)
            a,b=(all_chars,side) if i==0 else (side,all_chars)
            rows.append('pos %s %s %d;'%(a,b,-n))
        rows.append('} margin%d;'%i)
    rows.append('} kern;')
    return '\n'.join(rows)
