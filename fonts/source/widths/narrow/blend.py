"""python3 blend.py A.ttf B.ttf T OUT.ttf NAME  - a font between two others whose outlines have different points.

Corners and the outermost points of curves are matched in order round each contour. Between two matched points both outlines
are read at equal shares of their length and averaged, and clean curves are fitted to the result."""
import sys,math
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.cu2quPen import Cu2QuPen
TOL=1.5
def sub(a,b): return a[0]-b[0],a[1]-b[1]
def ln(v): return math.hypot(*v)
def unit(v): n=ln(v); return (v[0]/n,v[1]/n) if n else (0.,0.)
def mix(a,b,t): return a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t
def turn(a,b): return abs(math.atan2(a[0]*b[1]-a[1]*b[0],a[0]*b[0]+a[1]*b[1]))
def segments(value):
    """Contours as lists of Bezier segments (tuples of 2, 3 or 4 points)."""
    out=[]; cur=None
    for op,p in value:
        if op=='moveTo': segs=[]; cur=start=p[0]
        elif op=='lineTo':
            if p[0]!=cur: segs.append((cur,p[0]))
            cur=p[0]
        elif op=='curveTo': segs.append((cur,)+tuple(p)); cur=p[-1]
        elif op=='qCurveTo':
            if p[-1] is None:
                q=list(p[:-1]); start=cur=mix(q[-1],q[0],.5); p=tuple(q)+(cur,); segs=[]
            q=list(p)
            for i,c in enumerate(q[:-1]):
                e=q[-1] if i==len(q)-2 else mix(c,q[i+1],.5); segs.append((cur,c,e)); cur=e
        elif op in('closePath','endPath'):
            if cur!=start: segs.append((cur,start))
            if len(segs)>1: out.append(segs)
    return out
def at(s,t):
    u=1-t; n=len(s)
    if n==4: a,b,c,d=u*u*u,3*u*u*t,3*u*t*t,t*t*t; return a*s[0][0]+b*s[1][0]+c*s[2][0]+d*s[3][0],a*s[0][1]+b*s[1][1]+c*s[2][1]+d*s[3][1]
    if n==3: a,b,c=u*u,2*u*t,t*t; return a*s[0][0]+b*s[1][0]+c*s[2][0],a*s[0][1]+b*s[1][1]+c*s[2][1]
    s=list(s)
    while len(s)>1: s=[mix(a,b,t) for a,b in zip(s,s[1:])]
    return s[0]
def path(segs):
    """Points, running length, and the corners and extremes as (index, incoming direction, outgoing direction)."""
    P=[]; ends=[]
    for s in segs:
        ends.append(len(P)); n=1 if len(s)==2 else 24
        P+=[at(s,i/n) for i in range(n)]
    n=len(P); D=[unit(sub(P[(i+1)%n],P[i])) for i in range(n)]
    def tan(s,end): 
        s=[q for q in s]; k=unit(sub(s[-1],s[-2])) if end else unit(sub(s[1],s[0]))
        return k if k!=(0,0) else unit(sub(s[-1],s[0]))
    K={}
    for j,i in enumerate(ends):
        a,b=tan(segs[j-1],1),tan(segs[j],0)
        if turn(a,b)>.2: K[i]=(a,b)
        else:                                           # a long straight line runs into a curve
            u,v=segs[j-1],segs[j]; lu,lv=len(u)==2,len(v)==2
            if lu!=lv and ln(sub(*(u if lu else v)))>55: K[i]=(a,a) if lu else (b,b)
    for i in range(n):                                  # extremes of curves
        a,b=D[i-1],D[i]
        for ax in (0,1):
            if a[ax]*b[ax]<=0 and (abs(a[ax])>1e-6 or abs(b[ax])>1e-6) and turn(a,b)<.5 and i not in K and not any((i+d)%n in K for d in (-3,-2,-1,1,2,3)):
                if abs(b[ax])<1e-6 and turn(a,b)<1e-6: continue
                t=[0,0]; t[1-ax]=math.copysign(1,a[1-ax]+b[1-ax]); K[i]=(tuple(t),tuple(t))
    L=[0]
    for i in range(n): L.append(L[-1]+ln(sub(P[(i+1)%n],P[i])))
    return P,L,sorted((i,)+k for i,k in K.items())
def box(P): x=[p[0] for p in P]; y=[p[1] for p in P]; return min(x),min(y),max(max(x)-min(x),1),max(max(y)-min(y),1)
def match(a,b,ba,bb):
    """Pairs of key points of two contours, in order round both. ba and bb are the boxes of the whole glyphs."""
    PA,LA,KA=a; PB,LB,KB=b
    if not KA or not KB: return []
    def pos(P,i,B,s=1): return (P[i][0]-B[0])/B[2],(P[i][1]-B[1])/B[3]
    ca,cb=box(PA),box(PB)
    def cost(u,v):
        g=ln(sub(pos(PA,u[0],ba),pos(PB,v[0],bb))); c=ln(sub(pos(PA,u[0],ca),pos(PB,v[0],cb)))
        return 2*g+c+.45*(turn(u[1],v[1])+turn(u[2],v[2]))+.25*abs(turn(u[1],u[2])-turn(v[1],v[2]))
    SK=.42; best=None; m=len(KA)
    for r in range(len(KB)):
        kb=KB[r:]+KB[:r]; n=len(kb); C=[[0]*(n+1) for _ in range(m+1)]
        for i in range(m+1): C[i][0]=i*SK
        for j in range(n+1): C[0][j]=j*SK
        for i in range(1,m+1):
            for j in range(1,n+1): C[i][j]=min(C[i-1][j-1]+cost(KA[i-1],kb[j-1]),C[i-1][j]+SK,C[i][j-1]+SK)
        if best is None or C[m][n]<best[0]-1e-9: best=(C[m][n],kb,C)
    c,kb,C=best; i,j=m,len(kb); M=[]
    while i and j:
        if abs(C[i][j]-C[i-1][j-1]-cost(KA[i-1],kb[j-1]))<1e-9: M.append((KA[i-1],kb[j-1])); i-=1; j-=1
        elif abs(C[i][j]-C[i-1][j]-SK)<1e-9: i-=1
        else: j-=1
    return M[::-1]
def read(P,L,i,j,n):
    """n+1 points at equal shares of the length from point i round to point j."""
    T=L[-1]; s=L[i]; e=L[j]; e+=T if e<=s else 0; out=[]; k=i; N=len(P)
    for q in range(n+1):
        w=s+(e-s)*q/n
        while k<i+N and L[k%N+1]+(T if k>=N else 0)<w-1e-9: k+=1
        lo=L[k%N]+(T if k>=N else 0); d=L[k%N+1]-L[k%N]; out.append(mix(P[k%N],P[(k+1)%N],min(1,max(0,(w-lo)/d)) if d else 0))
    out[-1]=P[j]; return out
def fit(Q,t0,t1,tol,deep=0):
    """Cubic curves through the points Q with the given directions at both ends."""
    a,b=Q[0],Q[-1]; c=ln(sub(b,a)); d=[0]
    for p,q in zip(Q,Q[1:]): d.append(d[-1]+ln(sub(q,p)))
    if d[-1]<1e-6: return []
    u=[x/d[-1] for x in d]; chord=unit(sub(b,a))
    if c and max(abs((p[0]-a[0])*chord[1]-(p[1]-a[1])*chord[0]) for p in Q)<.35: return [(a,b)]
    for rep in range(9):
        A11=A12=A22=X1=X2=0
        for p,t in zip(Q,u):
            s=1-t; B0,B1,B2,B3=s**3,3*s*s*t,3*s*t*t,t**3; v=(p[0]-a[0]*(B0+B1)-b[0]*(B2+B3),p[1]-a[1]*(B0+B1)-b[1]*(B2+B3))
            A11+=B1*B1; A22+=B2*B2; A12-=B1*B2*(t0[0]*t1[0]+t0[1]*t1[1]); X1+=B1*(v[0]*t0[0]+v[1]*t0[1]); X2-=B2*(v[0]*t1[0]+v[1]*t1[1])
        det=A11*A22-A12*A12; al,be=((X1*A22-X2*A12)/det,(A11*X2-A12*X1)/det) if abs(det)>1e-12 else (c/3,c/3)
        if al<c*.02 or be<c*.02 or al>3*c or be>3*c: al=be=c/3
        S=(a,(a[0]+al*t0[0],a[1]+al*t0[1]),(b[0]-be*t1[0],b[1]-be*t1[1]),b); E=[ln(sub(at(S,t),p)) for p,t in zip(Q,u)]
        for i in range(1,len(u)-1):
            t=u[i]; q=at(S,t); d1=at([(3*(S[k+1][0]-S[k][0]),3*(S[k+1][1]-S[k][1])) for k in range(3)],t); g=d1[0]**2+d1[1]**2
            if g: u[i]=min(1,max(0,t-((q[0]-Q[i][0])*d1[0]+(q[1]-Q[i][1])*d1[1])/g))
    w=max(range(len(E)),key=E.__getitem__)
    if E[w]<tol or len(Q)<18 or deep>3: return [S]
    w=min(max(w,8),len(Q)-9); t=unit(sub(Q[w+5],Q[w-5])); return fit(Q[:w+1],t0,t,tol,deep+1)+fit(Q[w:],t,t1,tol,deep+1)
def blend(ca,cb,ba,bb,t):
    a,b=path(ca),path(cb); M=match(a,b,ba,bb)
    if len(M)<2:                                        # small leaning shapes: pair the points that reach furthest four ways
        far=lambda P:[max(range(len(P)),key=lambda i:P[i][0]*x+P[i][1]*y) for x,y in((1,1),(-1,1),(-1,-1),(1,-1))]; dirs=lambda P,i:(unit(sub(P[i],P[i-1])),unit(sub(P[(i+1)%len(P)],P[i]))); I,J=far(a[0]),far(b[0]); M=[]
        if area(a[0])<0: I,J=I[::-1],J[::-1]
        for i,j in zip(I,J):
            if all(i!=u[0] and j!=v[0] for u,v in M): M.append(((i,)+dirs(a[0],i),(j,)+dirs(b[0],j)))
        if len(M)<2: raise ValueError('no match')
    out=[]; loose=(len(a[2])-len(M),len(b[2])-len(M))
    if all(len(x)==2 for x in ca+cb):                   # polygons: every corner of one goes to a corner of the other
        n=len(b[2]); ia={id(k):i for i,k in enumerate(a[2])}; ib={id(k):i for i,k in enumerate(b[2])}; R=[]
        for q,((u,v),(u2,v2)) in enumerate(zip(M,M[1:]+M[:1])):
            R.append((a[0][u[0]],b[0][v[0]])); i=ia[id(u)]; j=ib[id(v)]
            X=[]; Y=[]
            while (i:=(i+1)%len(a[2]))!=ia[id(u2)]: X.append(a[0][a[2][i][0]])
            while (j:=(j+1)%n)!=ib[id(v2)]: Y.append(b[0][b[2][j][0]])
            near=lambda p,o,r,o2,r2: r if ln(sub(p,o))<ln(sub(p,o2)) else r2
            if X and Y: k=max(len(X),len(Y)); R+=[(X[min(z,len(X)-1)],Y[min(z,len(Y)-1)]) for z in range(k)]
            else: R+=[(p,near(p,a[0][u[0]],b[0][v[0]],a[0][u2[0]],b[0][v2[0]])) for p in X]+[(near(p,b[0][v[0]],a[0][u[0]],b[0][v2[0]],a[0][u2[0]]),p) for p in Y]
        P=[mix(p,q,t) for p,q in R]; return [(p,q) for p,q in zip(P,P[1:]+P[:1]) if ln(sub(p,q))>.5],(0,0)
    for (u,v),(u2,v2) in zip(M,M[1:]+M[:1]):
        A=read(a[0],a[1],u[0],u2[0],60); B=read(b[0],b[1],v[0],v2[0],60); Q=[mix(p,q,t) for p,q in zip(A,B)]
        out+=fit(Q,unit(mix(u[2],v[2],t)),unit(mix(u2[1],v2[1],t)),TOL)
    return out,loose
def tidy(c):
    """Make a join of less than 20 degrees smooth: a curve follows the straight line it meets, and two curves share a direction."""
    c=[list(s) for s in c]
    for a,b in zip(c,c[1:]+c[:1]):
        if len(a)==2 and len(b)==2: continue
        j=a[-1]; u,v=unit(sub(j,a[-2])),unit(sub(b[1],j)); k=turn(u,v)
        if not .004<k<.35: continue
        la,lb=ln(sub(j,a[-2])),ln(sub(b[1],j))
        d=u if len(a)==2 else v if len(b)==2 else unit((u[0]*la+v[0]*lb,u[1]*la+v[1]*lb))
        if len(a)>2: a[-2]=(j[0]-d[0]*la,j[1]-d[1]*la)
        if len(b)>2: b[1]=(j[0]+d[0]*lb,j[1]+d[1]*lb)
    return [tuple(s) for s in c]
def area(P): return sum(p[0]*q[1]-q[0]*p[1] for p,q in zip(P,P[1:]+P[:1]))/2
def clockwise(S):
    """The contours, all turned round if the largest one runs anticlockwise."""
    if not S: return S
    big=max((area([p for s in c for p in s[:-1]]) for c in S),key=abs); return [[tuple(s[::-1]) for s in c[::-1]] for c in S] if big>0 else S
def glyph(va,vb,t):
    A,B=clockwise(segments(va)),clockwise(segments(vb))
    if len(A)!=len(B): raise ValueError(f'{len(A)} and {len(B)} contours')
    if not A: return [],0
    ba=box([p for s in A for q in s for p in q]); bb=box([p for s in B for q in s for p in q]); left=list(range(len(B))); out=[]; bad=0
    def mid(c,B_): x,y,w,h=box(path(c)[0]); return ((x+w/2-B_[0])/B_[2],(y+h/2-B_[1])/B_[3]),(w/B_[2],h/B_[3])
    for c in A:
        m=mid(c,ba); s=area(path(c)[0])>0
        j=min(left,key=lambda k:(ln(sub(m[0],mid(B[k],bb)[0]))+.5*ln(sub(m[1],mid(B[k],bb)[1]))+5*((area(path(B[k])[0])>0)!=s))); left.remove(j)
        o,l=blend(c,B[j],ba,bb,t); out.append(o); bad=max(bad,*l)
    return out,bad
def draw(contours,pen):
    for c in contours:
        c=tidy(c)
        r=lambda p:(round(p[0],1),round(p[1],1)); pen.moveTo(r(c[0][0]))
        for k,s in enumerate(c):
            if len(s)==2:
                if k<len(c)-1: pen.lineTo(r(s[1]))
            else: pen.curveTo(*map(r,s[1:]))
        pen.closePath()
def pairs(f):
    """Horizontal kerning as a function of two glyph names."""
    if 'GPOS' not in f: return lambda a,b:0
    g=f['GPOS'].table; idx=sorted({i for r in g.FeatureList.FeatureRecord if r.FeatureTag=='kern' for i in r.Feature.LookupListIndex}); T=[]
    for i in idx:
        l=[]
        for s in g.LookupList.Lookup[i].SubTable:
            if s.LookupType==9: s=s.ExtSubTable
            if s.LookupType==2: l.append((s,{n:k for k,n in enumerate(s.Coverage.glyphs)},{} if s.Format==2 else [{r.SecondGlyph:(r.Value1.XAdvance if r.Value1 and hasattr(r.Value1,'XAdvance') else 0) for r in p.PairValueRecord} for p in s.PairSet]))
        T.append(l)
    def k(a,b):
        v=0
        for l in T:
            for s,cov,ps in l:
                if a not in cov: continue
                if s.Format==1:
                    if b in ps[cov[a]]: v+=ps[cov[a]][b]; break
                else:
                    r=s.Class1Record[s.ClassDef1.classDefs.get(a,0)].Class2Record[s.ClassDef2.classDefs.get(b,0)].Value1; v+=getattr(r,'XAdvance',0) if r else 0; break
        return v
    return k
def forms(f):
    """Other forms of a character: {(feature, character): glyph}, and the glyphs that call for a form in context."""
    if 'GSUB' not in f: return {},[]
    g=f['GSUB'].table; cm={n:c for c,n in f.getBestCmap().items()}; L=g.LookupList.Lookup; out={}; after=[]
    def one(i,tag):
        for s in L[i].SubTable:
            s=getattr(s,'ExtSubTable',s)
            if s.LookupType==1: out.update({(tag,cm[a]):b for a,b in s.mapping.items() if a in cm})
            elif s.LookupType==6:
                if tag=='ccmp' and s.LookAheadCoverage: after.extend(s.LookAheadCoverage[0].glyphs)
                for r in s.SubstLookupRecord: one(r.LookupListIndex,tag)
    for r in g.FeatureList.FeatureRecord:
        for i in r.Feature.LookupListIndex: one(i,r.FeatureTag)
    return out,sorted(set(after))
def make(fa,fb,t,out,name,own='',more={}):
    """own: characters that keep the kerning of A. more: kerning to add, by pair of characters."""
    from fontTools.fontBuilder import FontBuilder; import layout as Y
    A,B=TTFont(fa),TTFont(fb); ca,cb=A.getBestCmap(),B.getBestCmap(); C=sorted(set(ca)&set(cb)); sa,sb=A.getGlyphSet(),B.getGlyphSet(); G={}; W={}; rep=[]
    src,none=Y.partners(A,B); used={y for v in Y.edges(A).values() for y in v}; rep+=[(n,'has no partner') for n in none if n in used]; cm={c:ca[c] for c in C}
    e=TTGlyphPen(None); G['.notdef']=e.glyph(); W['.notdef']=(500,0); say={n:chr(c) for c,n in cm.items()}
    for n in A.getGlyphOrder():
        if n not in src or n=='.notdef': continue
        m=src[n]; r=DecomposingRecordingPen(sa); sa[n].draw(r); q=DecomposingRecordingPen(sb); sb[m].draw(q); wa,wb=A['hmtx'][n][0],B['hmtx'][m][0]
        try: o,bad=glyph(r.value,q.value,t)
        except ValueError as x: rep.append((say.get(n,n),str(x))); o=segments(q.value); bad=0
        if bad>3: rep.append((say.get(n,n),f'{bad} loose points'))
        p=TTGlyphPen(None); draw(o,Cu2QuPen(p,1.0,reverse_direction=False)); G[n]=p.glyph(); W[n]=(round(wa+(wb-wa)*t),0)
    one={w for n,(w,_) in W.items() if n!='.notdef' and w}; mono=len(one)==1
    if mono: W['.notdef']=(*one,0)
    f=FontBuilder(1000,isTTF=True); f.setupGlyphOrder(list(G)); f.setupCharacterMap(cm); f.setupGlyf(G); g=f.font['glyf']
    f.setupHorizontalMetrics({n:(w,getattr(g[n],'xMin',0) or 0) for n,(w,_) in W.items()}); h=B['hhea']; f.setupHorizontalHeader(ascent=h.ascent,descent=h.descent); f.setupNameTable({'familyName':name,'styleName':'Regular'}); o=B['OS/2']; oa=A['OS/2']
    f.setupOS2(sTypoAscender=h.ascent,sTypoDescender=h.descent,sTypoLineGap=0,usWinAscent=max(o.usWinAscent,oa.usWinAscent),usWinDescent=max(o.usWinDescent,oa.usWinDescent),sxHeight=o.sxHeight,sCapHeight=o.sCapHeight); f.setupPost(isFixedPitch=int(mono),italicAngle=A['post'].italicAngle); f.font['OS/2'].panose.bProportion=9 if mono else 0
    f.font['hhea'].caretSlopeRise,f.font['hhea'].caretSlopeRun=A['hhea'].caretSlopeRise,A['hhea'].caretSlopeRun
    ka,kb=pairs(A),pairs(B); K={}; o_={ca[ord(c)] for c in own}; ad={(ca[ord(p[0])],ca[ord(p[1])]):v for p,v in more.items()}; ink=[x for x in src]
    for x in ink:
        r={y:round(ka(x,y)*.9 if x in o_ or y in o_ else ka(x,y)*(1-t)+kb(src[x],src[y])*t)+ad.get((x,y),0) for y in ink}; r={y:v for y,v in r.items() if v}
        if r: K[x]=r
    head='languagesystem DFLT dflt;\n'+''.join(f'languagesystem {x} dflt;\n' for x,c in(('latn',65),('grek',0x3b1),('cyrl',0x430)) if c in cm); ml=[]
    mk=Y.marks(A,B,src,t,'mark',ml); mm=Y.marks(A,B,src,t,'mkmk',ml); kern,size=Y.kerning(K,G)
    if mono: kern=kern.replace('  lookupflag IgnoreMarks;\n','')
    f.addOpenTypeFeatures(head+'\n'.join(ml)+'\n'+kern+mk+mm)
    gs=Y.rules(A,set(src)|{'.notdef'})
    if gs is not None: f.font['GSUB']=gs
    f.save(out); return rep,size,len(cm),len(G)
if __name__=='__main__': a,b,t,o,n=sys.argv[1:6]; print(o,*make(a,b,float(t),o,n))
