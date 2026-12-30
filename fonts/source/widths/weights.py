"""python3 weights.py FAMILY REGULAR BOLD OUTDIR [italic] - Medium, SemiBold and one variable font between two skinny fonts whose outlines match."""
import sys,copy
from fontTools.ttLib import TTFont
from fontTools.designspaceLib import DesignSpaceDocument
from fontTools.varLib import build
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.otlLib.builder import buildStatTable
from fontTools.otlLib.optimize.gpos import COMPRESSION_LEVEL
W={'Regular':400,'Medium':500,'SemiBold':600,'Bold':700}
def rename(f,family,style,weight,italic,variable=False):
    """style is Regular, Medium, SemiBold or Bold. Names 16 and 17 group the weights a four-style menu cannot hold."""
    n=f['name']; keep=[r for r in n.names if r.nameID in(0,7,8,9,10,11,12,13,14)]; n.names=keep; sl=' Italic' if italic else ''; full=(style+sl).replace('Regular Italic','Italic'); ps=family.replace(' ','')+'-'+(('Variable'+sl.strip()) if variable else full.replace(' ',''))
    ribbi=style in('Regular','Bold'); one=family if ribbi else f'{family} {style}'; two=full if ribbi else (sl.strip() or 'Regular')
    ids={1:one,2:two,3:'1.100;'+ps,4:f'{family} {full}',5:'Version 1.100',6:ps}
    if not ribbi: ids|={16:family,17:full}
    if variable: ids|={25:family.replace(' ','')+sl.strip()}
    for i,v in ids.items(): n.setName(v,i,3,1,0x409)
    o=f['OS/2']; o.version=max(o.version,4); o.usWeightClass=weight; o.fsSelection=0x80|(1 if italic else 0)|(0x20 if style=='Bold' else 0)|(0x40 if style=='Regular' and not italic else 0); f['head'].macStyle=(1 if style=='Bold' else 0)|(2 if italic else 0); f['head'].fontRevision=1.1
def variable(family,a,b,italic,wc):
    A,B=TTFont(a),TTFont(b)
    for f in(A,B):
        for t in('prep','gasp','cvt ','fpgm'):
            if t in f and t!='gasp' and t!='prep': del f[t]
    B['GSUB']=copy.deepcopy(A['GSUB'])                    # a rule may name a letter in one weight only
    for i,(l,m) in enumerate(zip(A['GPOS'].table.LookupList.Lookup,B['GPOS'].table.LookupList.Lookup)):   # a nudge for an accent may be one step larger in one weight
        for s,t in zip(l.SubTable,m.SubTable):
            s,t=getattr(s,'ExtSubTable',s),getattr(t,'ExtSubTable',t)
            for x,y in zip(getattr(s,'PosLookupRecord',None) or [],getattr(t,'PosLookupRecord',None) or []):
                if x.LookupListIndex!=y.LookupListIndex:
                    v=lambda f,n:[(q.Value.__dict__ if q.Value else None) for q in [getattr(z,'ExtSubTable',z) for z in f['GPOS'].table.LookupList.Lookup[n].SubTable] if hasattr(q,'Value')]
                    print('  step',[c.glyphs[:3] for c in getattr(t,'InputCoverage',[])],v(A,x.LookupListIndex),v(B,y.LookupListIndex)); y.LookupListIndex=x.LookupListIndex
    d=DesignSpaceDocument(); d.addAxisDescriptor(name='Weight',tag='wght',minimum=400,default=400,maximum=700)
    for f,w in((A,400),(B,700)): d.addSourceDescriptor(font=f,location={'Weight':w})
    for s,w in W.items(): d.addInstanceDescriptor(styleName=(s+(' Italic' if italic else '')).replace('Regular Italic','Italic'),location={'Weight':w})
    A.cfg[COMPRESSION_LEVEL]=9; f,_,_=build(d); rename(f,family,'Regular',400,italic,True); f['OS/2'].usWidthClass=wc
    buildStatTable(f,[dict(tag='wght',name='Weight',values=[dict(value=w,name=s,**({'flags':2,'linkedValue':700} if w==400 else {})) for s,w in W.items()]),dict(tag='ital',name='Italic',values=[dict(value=1,name='Italic') if italic else dict(value=0,name='Roman',flags=2,linkedValue=1)])]); f.recalcTimestamp=False
    return f
if __name__=='__main__':
    fam,a,b,out=sys.argv[1:5]; it='italic' in sys.argv[5:]; import os; os.makedirs(out,exist_ok=True); wc=TTFont(a)['OS/2'].usWidthClass; base=out+'/'+fam.replace(' ','')
    v=variable(fam,a,b,it,wc); sl='Italic' if it else ''; v.save(f'{base}-Variable{sl}.ttf'); sizes=[]
    for s,w in W.items():
        if w in(400,700): f=TTFont(a if w==400 else b)
        else: f=instantiateVariableFont(TTFont(f'{base}-Variable{sl}.ttf'),{'wght':w}); 
        for t in('STAT','MVAR'):
            if t in f: del f[t]
        rename(f,fam,s,w,it); f['OS/2'].usWidthClass=wc; f.recalcTimestamp=False; p=f'{base}-{(s+sl).replace("RegularItalic","Italic")}.ttf'; f.save(p); sizes.append((s,os.path.getsize(p)))
    print(fam,sl,'width class',wc,sizes,'variable',os.path.getsize(f'{base}-Variable{sl}.ttf'))
