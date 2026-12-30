"""The layout rules of a font between two others: which unencoded glyphs belong together, kerning in classes, and marks on their letters."""
import copy
from fontTools import subset
from fontTools.pens.boundsPen import BoundsPen
def real(s): return getattr(s,'ExtSubTable',s)
def lookups(f,t): return f[t].table.LookupList.Lookup if t in f and f[t].table.LookupList else []
def order(f,t,tag): return sorted({i for r in f[t].table.FeatureList.FeatureRecord if r.FeatureTag==tag for i in r.Feature.LookupListIndex}) if t in f else []
def edges(f):
    """{(feature, glyph): the glyphs that single substitutions of the feature turn it into, in order}, contexts followed."""
    if 'GSUB' not in f: return {}
    L=lookups(f,'GSUB'); out={}
    def nested(o,seen):                                 # every rule in a contextual lookup, whatever its format
        if isinstance(o,(list,tuple)): 
            for x in o: nested(x,seen)
        elif hasattr(o,'__dict__'):
            if type(o).__name__=='SubstLookupRecord': seen.append(o.LookupListIndex); return
            for v in list(vars(o).values()): nested(v,seen)
    def walk(i,tag,deep=0):
        for s in L[i].SubTable:
            s=real(s)
            if s.LookupType==1:
                for a,b in s.mapping.items():
                    v=out.setdefault((tag,a),[]); b in v or v.append(b)
            elif s.LookupType in(5,6) and deep<4: 
                seen=[]; nested(s,seen); [walk(j,tag,deep+1) for j in dict.fromkeys(seen)]
    for r in f['GSUB'].table.FeatureList.FeatureRecord:
        for i in r.Feature.LookupListIndex: walk(i,r.FeatureTag)
    return out
def partners(A,B):
    """{glyph of A: glyph of B} for all that both have, and the glyphs of A that found none."""
    ca,cb=A.getBestCmap(),B.getBestCmap(); m={}
    for c in sorted(set(ca)&set(cb)): m.setdefault(ca[c],cb[c])
    nb=set(B.getGlyphOrder()); enc=set(ca.values()); encb=set(cb.values()); ea,eb=edges(A),edges(B); sa,sb=A.getGlyphSet(),B.getGlyphSet()
    def bx(s,n): p=BoundsPen(s); s[n].draw(p); return p.bounds or (0,0,0,0)
    for _ in range(4):
        for (tag,s),ts in ea.items():
            if s not in m: continue
            us=eb.get((tag,m[s]),[])
            for k,t in enumerate(ts):
                if t in m: continue
                if t in nb and t not in encb: m[t]=t; continue
                if us: b=bx(sa,t); m[t]=us[k] if len(us)==len(ts) else min(us,key=lambda u:abs(bx(sb,u)[1]-b[1])+abs(bx(sb,u)[3]-b[3]))
    for n in A.getGlyphOrder():
        if n not in m and n not in enc and n!='.notdef' and n in nb and n not in encb: m[n]=n
    return m,[n for n in A.getGlyphOrder() if n not in m and n!='.notdef' and n not in enc]
def rules(A,keep):
    """The substitutions of A for the glyphs in keep."""
    if 'GSUB' not in A: return None
    f=copy.deepcopy(A); o=subset.Options(); o.glyph_names=True; o.layout_features=['*']; o.layout_closure=False; o.drop_tables=[t for t in f.keys() if t not in('GSUB','GDEF','glyf','loca','head','hhea','hmtx','maxp','cmap','post','OS/2','name')]; o.notdef_outline=True
    z=subset.Subsetter(o); z.populate(glyphs=[g for g in f.getGlyphOrder() if g in keep]); z.subset(f); return f['GSUB'] if 'GSUB' in f else None
def anchors(f,t):
    """{(base, mark): (anchor on the base, anchor on the mark, class)}, the last lookup that joins them deciding, as in shaping."""
    out={}; kind={'mark':4,'mkmk':6}[t]
    for i in order(f,'GPOS',t):
        done=set()
        for s in lookups(f,'GPOS')[i].SubTable:
            s=real(s)
            if s.LookupType!=kind: continue
            M,Bs,RM,RB=(s.MarkCoverage,s.BaseCoverage,s.MarkArray.MarkRecord,[r.BaseAnchor for r in s.BaseArray.BaseRecord]) if kind==4 else (s.Mark1Coverage,s.Mark2Coverage,s.Mark1Array.MarkRecord,[r.Mark2Anchor for r in s.Mark2Array.Mark2Record])
            for m,r in zip(M.glyphs,RM):
                for b,an in zip(Bs.glyphs,RB):
                    a=an[r.Class]
                    if a is not None and (b,m) not in done: done.add((b,m)); out[b,m]=((a.XCoordinate,a.YCoordinate),(r.MarkAnchor.XCoordinate,r.MarkAnchor.YCoordinate),(i,r.Class))
    return out
def marks(A,B,src,t,tag,lines):
    """Feature code that seats every mark of A halfway between its seats in A and B. Marks that share all their seats share a class."""
    a,b=anchors(A,tag),anchors(B,tag); mix=lambda p,q:(p[0]+(q[0]-p[0])*t,p[1]+(q[1]-p[1])*t); S={}
    for (g,m),(P,Q,_) in a.items():
        if g not in src or m not in src: continue
        k=b.get((src[g],src[m])); d=(P[0]-Q[0],P[1]-Q[1])
        if k is None: 
            if (g,src[m]) and tag=='mkmk': continue
            continue
        e=(k[0][0]-k[1][0],k[0][1]-k[1][1]); S.setdefault(m,{})[g]=mix(d,e)
    own={}                                              # the mark's own anchor, so that marks of one class differ only there
    for (g,m),(P,Q,c) in a.items():
        if m in S and g in S[m]: q=b[src[g],src[m]][1]; own.setdefault(m,mix(Q,q))
    cl={}
    for m,v in S.items():
        key=tuple(sorted((g,round(d[0]+own[m][0]),round(d[1]+own[m][1])) for g,d in v.items())); hit=None
        for k in cl:                                    # within a unit is the same seat
            if len(k)==len(key) and all(x[0]==y[0] and abs(x[1]-y[1])<=1 and abs(x[2]-y[2])<=1 for x,y in zip(k,key)): hit=k; break
        cl.setdefault(hit or key,[]).append(m)
    out=[]; word='base' if tag=='mark' else 'mark'
    for i,(k,ms) in enumerate(cl.items()):
        c=f'@{tag}{i}'
        for m in ms: lines.append(f'markClass [{m}] <anchor {round(own[m][0])} {round(own[m][1])}> {c};')
        out.append(f'  lookup {tag}{i} {{\n'+'\n'.join(f'    pos {word} {g} <anchor {x} {y}> mark {c};' for g,x,y in k)+f'\n  }} {tag}{i};')
    return f'feature {tag} {{\n'+'\n'.join(out)+f'\n}} {tag};\n' if out else ''
def group(rows,cols,slack):
    """Rows whose values differ nowhere by more than slack share one row, the mean of theirs."""
    G=[]
    for x,r in sorted(rows.items(),key=lambda e:-len(e[1])):
        v=[r.get(c,0) for c in cols]
        for g in G:
            if all(hi-a<=slack and a-lo<=slack for a,lo,hi in zip(v,g[1],g[2])): g[0].append(x); g[1]=[min(a,b) for a,b in zip(v,g[1])]; g[2]=[max(a,b) for a,b in zip(v,g[2])]; break
        else: G.append([[x],v,v])
    return [(g[0],{c:round((a+b)/2) for c,a,b in zip(cols,g[1],g[2])}) for g in G]
def kerning(rows,names,slack=8):
    """rows: {left glyph: {right glyph: value}}. One table of classes; a value moves by at most half of slack, a quarter of a pixel in type of 60 px."""
    if not rows: return '',(0,0)
    cols=sorted({y for r in rows.values() for y in r}); L=group(rows,cols,slack); turned={y:{i:r[y] for i,(_,r) in enumerate(L) if r[y]} for y in cols}; R=group(turned,list(range(len(L))),slack)
    out=[f"  pos [{' '.join(xs)}] [{' '.join(ys)}] {v[i]};" for i,(xs,_) in enumerate(L) for ys,v in R if v[i]]
    return 'feature kern {\n  lookupflag IgnoreMarks;\n'+'\n'.join(out)+'\n} kern;\n',(len(L),len(R))
