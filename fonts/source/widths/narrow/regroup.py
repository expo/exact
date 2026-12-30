"""python3 regroup.py SLACK LIGHT BOLD - pack the pair spacing of two matching fonts into classes they share. No value moves by more than half of SLACK."""
import sys,io; import blend as B,layout as Y
from fontTools.ttLib import TTFont
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString as add
def pack(fonts,slack):
    N=[n for n in fonts[0].getGlyphOrder() if n!='.notdef']; assert all(f.getGlyphOrder()==fonts[0].getGlyphOrder() for f in fonts); rows={}
    for i,f in enumerate(fonts):
        k=B.pairs(f)
        for x in N:
            for y in N:
                if (v:=k(x,y)): rows.setdefault(x,{})[i,y]=v
    cols=sorted({c for r in rows.values() for c in r}); L=Y.group(rows,cols,slack/2); ys=sorted({y for _,y in cols}); turned={y:{(i,q):r[q,y] for i,(_,r) in enumerate(L) for q in range(len(fonts)) if r.get((q,y))} for y in ys}; turned={y:r for y,r in turned.items() if r}
    R=Y.group(turned,[(i,q) for i in range(len(L)) for q in range(len(fonts))],slack/2); out=[]
    for q,f in enumerate(fonts):
        t='feature kern {\n lookupflag IgnoreMarks;\n'+'\n'.join(f" pos [{' '.join(xs)}] [{' '.join(zs)}] {v[i,q]};" for i,(xs,_) in enumerate(L) for zs,v in R if any(v[i,z] for z in range(len(fonts))))+'\n} kern;'
        g=f['GPOS']; del f['GPOS']; add(f,t,tables=['GPOS']); new=f['GPOS'].table.LookupList.Lookup; f['GPOS']=g; idx=Y.order(f,'GPOS','kern'); LL=g.table.LookupList.Lookup
        real=[i for i in idx if Y.real(LL[i].SubTable[0]).LookupType==2]; assert len(new)==1
        LL[real[0]]=new[0]
        for i in real[1:]:                              # the values of these are in the first now
            e=[Y.real(s) for s in LL[i].SubTable]; LL[i].LookupType=2; LL[i].SubTable=[]
        for r in g.table.FeatureList.FeatureRecord:
            if r.FeatureTag=='kern': r.Feature.LookupListIndex=[i for i in r.Feature.LookupListIndex if i not in real[1:]]; r.Feature.LookupCount=len(r.Feature.LookupListIndex)
        out.append(f)
    return out,(len(L),len(R))
if __name__=='__main__':
    s=int(sys.argv[1]); P=sys.argv[2:]; F=[TTFont(p) for p in P]; K=[B.pairs(TTFont(p)) for p in P]; F,size=pack(F,s)
    for p,f,k in zip(P,F,K):
        b=io.BytesIO(); f.save(b); g=TTFont(io.BytesIO(b.getvalue())); m=B.pairs(g); N=g.getGlyphOrder(); w=max((abs(k(x,y)-m(x,y)),x,y) for x in N for y in N); print(p,size,'GPOS',len(TTFont(p).reader['GPOS']),'->',len(g.reader['GPOS']),'largest change',w); g.save(p)
