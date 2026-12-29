"""python3 finish.py - every new font with its names, licence, weight and width, into the family's folder."""
import copy,sys; from fontTools.otlLib.optimize import compact; from pathlib import Path; from fontTools.ttLib import TTFont
H=Path(__file__).resolve().parent; FONTS=H.parents[1]; STY=('Regular','Medium','SemiBold','Bold')
def prune(f):
    """Drop the lookups no feature uses any more."""
    g=f['GPOS'].table if 'GPOS' in f else None
    if g and any(not l.SubTable for l in g.LookupList.Lookup):
        L=g.LookupList; keep=[i for i,l in enumerate(L.Lookup) if l.SubTable]; new={o:n for n,o in enumerate(keep)}
        for r in g.FeatureList.FeatureRecord: r.Feature.LookupListIndex=[new[i] for i in r.Feature.LookupListIndex]; r.Feature.LookupCount=len(r.Feature.LookupListIndex)
        for l in L.Lookup:
            for t in l.SubTable:
                for x in getattr(getattr(t,'ExtSubTable',t),'PosLookupRecord',None) or []: x.LookupListIndex=new[x.LookupListIndex]
        L.Lookup=[L.Lookup[i] for i in keep]; L.LookupCount=len(keep)
def finish(src,parent,family,style,width,version='1.000'):
    """parent is the released font whose licence, permissions and small-size settings the new one takes over."""
    f=TTFont(src); p=TTFont(parent); variable="fvar" in f; prune(f); compact(f,9 if "Exeter" in family else 5) if "GPOS" in f and not variable and ("narrow/build" in str(src) or "Exeter" in family) else None; variable='fvar' in f; it='Italic' in style; w=style.replace('Variable','').replace('Italic','').strip() or 'Regular'; wt=dict(zip(STY,(400,500,600,700)))[w]
    n=f['name']; old={r.nameID:str(r) for r in p['name'].names if r.platformID==3}; n.names=[r for r in n.names if variable and r.nameID>=256]
    full=(w+(' Italic' if it else '')).replace('Regular Italic','Italic'); ps=family.replace(' ','')+'-'+('Variable'+('Italic' if it else '') if variable else full.replace(' ','')); plain=w in('Regular','Bold')
    ids={0:old[0],1:family if plain else f'{family} {w}',2:full if plain else('Italic' if it else 'Regular'),3:f'{version};NONE;{ps}',4:family if full=='Regular' and 'Mono' in family else f'{family} {full}',5:f'Version {version}',6:ps,13:old[13],14:old[14]}
    if not plain: ids|={16:family,17:full}
    if variable: ids|={25:family.replace(' ','')+('Italic' if it else '')}
    for i,v in ids.items(): n.setName(v,i,3,1,0x409)
    o=f['OS/2']; o.version=4; o.fsType=0; o.achVendID='NONE'; o.usWeightClass=wt; o.usWidthClass=width; o.fsSelection=0x80|(1 if it else 0)|(0x20 if w=='Bold' else 0)|(0x40 if w=='Regular' and not it else 0)
    f['head'].macStyle=(1 if w=='Bold' else 0)|(2 if it else 0); f['head'].fontRevision=float(version)
    for t in('gasp','prep'):
        if t in f: del f[t]
        if t in p: f[t]=copy.deepcopy(p[t])
    if 'prep' in p: f['maxp'].maxStackElements=max(f['maxp'].maxStackElements,p['maxp'].maxStackElements)
    f['maxp'].maxSizeOfInstructions=0 if not any(hasattr(g,'program') and g.program.getBytecode() for g in f['glyf'].glyphs.values()) else f['maxp'].maxSizeOfInstructions
    f.recalcTimestamp=False; f['head'].created=f['head'].modified=p['head'].modified
    base,_,narrower=family.rpartition(' '); q=FONTS/base.lower().replace(' ','-')/narrower.lower()/(ps+'.ttf'); f.save(q); return ps,q.stat().st_size
def jobs():
    J=[]; P=H/'narrow/parents'
    for s in STY:
        for i in('','Italic'):
            t=(s+i).replace('RegularItalic','Italic'); k=('' if s=='Regular' else s)+i
            J+=[(H/f'narrow/build/Sans{k}.ttf',P/f'Sans{k}.ttf','Explain Sans Narrow',t,4),(H/f'build/weights/ExplainSansSkinny-{t}.ttf',P/f'Sans{k}.ttf','Explain Sans Skinny',t,3)]
            J+=[(H/f'narrow/build/Exeter{k}.ttf',P/f'Exeter{k}.ttf','Exeter Narrow',t,4),(H/f'build/weights/ExeterSkinny-{t}.ttf',P/f'Exeter{k}.ttf','Exeter Skinny',t,3)]
        k='' if s=='Regular' else s
        J+=[(H/f'build/weights/ExchequerMonoSkinny-{s}.ttf',P/'Mono.ttf','Exchequer Mono Skinny',s,3)]
        if s in('Regular','Bold'): J+=[(H/f'narrow/build/Mono{k}.ttf',P/'Mono.ttf','Exchequer Mono Narrow',s,4)]
    for i in('','Italic'): J+=[(H/f'build/weights/{a}Skinny-Variable{i}.ttf',P/f'{b}{i}.ttf',c,'Variable'+i,3) for a,b,c in(('ExplainSans','Sans','Explain Sans Skinny'),('Exeter','Exeter','Exeter Skinny'))]
    J+=[(H/'build/weights/ExchequerMonoSkinny-Variable.ttf',P/'Mono.ttf','Exchequer Mono Skinny','Variable',3),(H/'narrow/build/Extra.ttf',P/'Extra.ttf','Extra Narrow','Regular',4),(P/'ExtraSkinny.ttf',P/'Extra.ttf','Extra Skinny','Regular',3)]
    return J
if __name__=='__main__':
    from concurrent.futures import ProcessPoolExecutor
    J=[j for j in jobs() if len(sys.argv)<2 or any(a in j[2] for a in sys.argv[1:])]
    with ProcessPoolExecutor(5) as ex:
        for r in ex.map(finish,*zip(*J)): print(f'{r[0]:42}{r[1]/1000:7.0f} KB')
