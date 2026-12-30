"""Inspect spacing at the closest point of approach, and flag outline errors."""
import sys
from fontTools.ttLib import TTFont
from fontTools.pens.basePen import BasePen
import uharfbuzz as hb
import numpy as np


class Profile(BasePen):
    def __init__(self, font, ch):
        super().__init__(None)
        self.ch=ch
        self.xmin=np.full(610, 3000)
        self.xmax=np.full(610,-3000)
        self.errors=[]
        gs=font.getGlyphSet()
        glyph=gs[font.getBestCmap()[ord(ch)]]
        glyph.draw(self)
        self.right=glyph.width-self.xmax
        self.left=self.xmin

    def _moveTo(self,pt):
        self.start=pt
        self.last=pt

    def _lineTo(self,b,closing=False):
        a=self.last
        if a==b and not closing:
            self.errors.append(('duplicate point',b))
        cnt=int(max(abs(b[0]-a[0]),abs(b[1]-a[1])))+2
        self.sample(np.linspace(a[0],b[0],cnt),np.linspace(a[1],b[1],cnt))
        self.last=b

    def _qCurveToOne(self,h,b):
        a=self.last
        for x,y,z in zip(a,h,b):
            if y < min(x,z) or y > max(x,z):
                self.errors.append(('extremum',a,h,b))
        if a==h or b==h or a==b:
            self.errors.append(('degenerate',a,h,b))
        cnt=int(max(abs(b[0]-a[0]),abs(b[1]-a[1])))*2+3
        t=np.linspace(0,1,cnt)
        self.sample(*((1-t)**2*x + 2*t*(1-t)*y + t**2*z for x,y,z in zip(a,h,b)))
        self.last=b

    def sample(self,x,y):
        rows=((y+250)/2).round().astype(int)
        np.minimum.at(self.xmin,rows,np.floor(x).astype(int))
        np.maximum.at(self.xmax,rows,np.ceil(x).astype(int))

    def _closePath(self):
        self._lineTo(self.start,True)

    def near(self,r):
        # Minimum right margin available to an adjacent glyph with clearance r
        half=r//2
        extended=np.pad(self.right,(half,half),constant_values=3000)
        return np.minimum.reduce([extended[half+i:half+i+len(self.right)] -
                                  int((r*r-4*i*i)**.5) for i in range(-half,half+1)])


def profiles(tt, chars=None):
    if chars is None:
        chars="".join(map(chr,tt.getBestCmap()))
    return {c:Profile(tt,c) for c in chars}


def pairs(filename,radius,chars=None):
    ft=TTFont(filename)
    pf=profiles(ft,chars)
    print(filename, len(pf),'glyphs')
    for k,v in pf.items():
        if v.errors:
            print(k,v.errors)
    font=hb.Font(hb.Face(open(filename,'rb').read()))
    chars=list(pf)
    left=np.array([v.left for v in pf.values()])
    result=[]
    for a in chars:
        if a==' ':
            continue
        clear=(pf[a].near(radius)+left).min(axis=1)
        buf=hb.Buffer()
        buf.add_str(''.join(a+b+' ' for b in chars))
        buf.guess_segment_properties()
        hb.shape(font,buf,{'kern':True})
        w=ft['hmtx'][ft.getBestCmap()[ord(a)]][0]
        kern=[g.x_advance-w for g in buf.glyph_positions[::3]]
        for j,b in enumerate(chars):
            if clear[j]+kern[j]<0:
                result.append((int(clear[j]+kern[j]),a+b,kern[j]))
    print(len(result),'tight pairs at',radius)
    if any(s=='__' for _,s,_ in result):
        print('Consecutive underscores intentionally form a continuous rule.')
    print(' '.join(f'{s}:{d}({k})' if k else f'{s}:{d}' for d,s,k in sorted(result)))


if __name__=='__main__':
    for path in ('font.ttf','bold.ttf'):
        pairs(path,int(sys.argv[1]) if len(sys.argv)>1 else 32)

