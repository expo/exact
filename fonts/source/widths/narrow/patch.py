"""python3 patch.py - the characters blend.py cannot make: the g of Explain Sans, which has another form in Skinny, and the Å of Extra."""
import os,blend as B
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.cu2quPen import Cu2QuPen
def rec(f,c): s=f.getGlyphSet(); r=DecomposingRecordingPen(s); n=f.getBestCmap()[ord(c)]; s[n].draw(r); return B.segments(r.value),f['hmtx'][n][0]
def put(f,c,cont,w):
    p=TTGlyphPen(None); B.draw(cont,Cu2QuPen(p,1.0)); n=f.getBestCmap()[ord(c)]; f['glyf'][n]=p.glyph(); f['glyf'][n].recalcBounds(f['glyf']); f['hmtx'][n]=(round(w),f['glyf'][n].xMin)
def mean(a,b): o=B.blend(a,b,B.box(B.path(a)[0]),B.box(B.path(b)[0]),.5); return o[0] if isinstance(o,tuple) else o
def bend(cont,fn): return [[tuple(fn(p) for p in s) for s in c] for c in cont]
def narrow(cont,s,d):
    """Scale to s in width and give the upright strokes back the d units they lose."""
    out=[]
    for c in cont:
        P,L,K=B.path(c); n=len(P); T=[B.unit(B.sub(P[(i+1)%n],P[i-1])) for i in range(n)]; sg=1 if B.area(sum([B.path(x)[0] for x in cont if abs(B.area(B.path(x)[0]))==max(abs(B.area(B.path(z)[0])) for z in cont)],[]))>0 else -1
        ks={k[0]:k for k in K}
        def nx(t): return t[1]*sg
        Q=[]; tot=L[-1]; far=[(L[i],(nx(ks[i][1])+nx(ks[i][2]))/2) for i in ks if B.turn(ks[i][1],ks[i][2])>.2]
        for i in range(n):
            m=(nx(ks[i][1])+nx(ks[i][2]))/2 if i in ks else nx(T[i])
            for l,v in far:                             # near a corner the shift runs smoothly into the corner's own
                g=min(abs(L[i]-l),tot-abs(L[i]-l))/90
                if g<1: g=g*g*(3-2*g); m=v+(m-v)*g
            Q.append((P[i][0]*s+m*d/2,P[i][1]))
        o=[]; I=sorted(ks)
        for i,j in zip(I,I[1:]+I[:1]):
            k=i; q=[Q[i]]
            while k!=j: k=(k+1)%n; q.append(Q[k])
            sc=lambda t:B.unit((t[0]*s,t[1])); o+=B.fit(q,sc(ks[i][2]),sc(ks[j][1]),1.2)
        out.append(o)
    return out
for w,t in(('Sans',0),('SansMedium',1/3),('SansSemiBold',2/3),('SansBold',1)):
    if not os.path.exists(f'build/{w}.ttf'): continue
    f=TTFont(f'build/{w}.ttf'); wide=TTFont(f'parents/{w}.ttf'); k=TTFont('parents/'+w.replace('Sans','SansSkinny')+'.ttf'); at=lambda x,y:x+(y-x)*t
    N,wn=rec(wide,'g'); s=.865; G=bend(narrow(N,s,(1-s)*at(96,155)*.8),lambda p:(p[0]+at(3,7),p[1])); put(f,'g',G,wn*s+4+at(8,14)); G,wg=rec(f,'g')
    high=lambda f_:[c for c in rec(f_,ch)[0] if B.box(B.path(c)[0])[1]>540]
    for ch in 'ĝğġģ':
        y=lambda c:(B.box(B.path(c)[0])[1],B.box(B.path(c)[0])[0]); n,m=sorted(high(wide),key=y),sorted(high(k),key=y); assert len(n)==len(m),(w,ch,len(n),len(m)); o=[mean(p,q) for p,q in zip(n,m)]
        mn=B.box([p for c in n for p in B.path(c)[0]]); an=(mn[0]+mn[2]/2)/wn; now=B.box([p for c in o for p in B.path(c)[0]]); put(f,ch,G+bend(o,lambda p:(p[0]+an*wg-now[0]-now[2]/2,p[1])),wg)
    f.save(f'build/{w}.ttf'); print(w,'g',round(wg))
f=TTFont('build/Extra.ttf'); A,wA=rec(f,'A'); ring=rec(f,'å')[0][2:]; bx=B.box(B.path(ring[0])[0]); ab=B.box(B.path(A[0])[0]); dx=ab[0]+ab[2]/2-bx[0]-bx[2]/2; dy=738-bx[1]
put(f,'Å',A+bend(ring,lambda p:(p[0]+dx,p[1]+dy)),wA); f['OS/2'].usWinAscent=max(990,f['OS/2'].usWinAscent); f.save('build/Extra.ttf'); print('Extra Å')
