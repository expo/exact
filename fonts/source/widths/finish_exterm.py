"""python3 finish_exterm.py [regular narrow skinny] - Exterm's fonts with their names and licence, into ../../exterm. They keep their own small-size instructions."""
import sys; from pathlib import Path; from fontTools.ttLib import TTFont
H=Path(__file__).resolve().parent; old={r.nameID:str(r) for r in TTFont(H/'narrow/parents/Mono.ttf')['name'].names if r.platformID==3}
for k,(family,width) in {'regular':('Exterm',5),'narrow':('Exterm Narrow',4),'skinny':('Exterm Skinny',3)}.items():
    if len(sys.argv)>1 and k not in sys.argv[1:]: continue
    for src,style,wt in(('font','Regular',400),('bold','Bold',700)):
        f=TTFont(H/f'exterm/{k}/{src}.ttf',recalcTimestamp=False); n=f['name']; ps=family.replace(' ','')+'-'+style; n.names=[]
        for i,v in {0:'Copyright 2026 The Exterm Project Authors (https://github.com/expo/exact)',1:family,2:style,3:f'1.000;NONE;{ps}',4:family if style=='Regular' else f'{family} {style}',5:'Version 1.000',6:ps,10:'A smooth drawing after 9x15 and 7x14, the public-domain terminal fonts of the X Window System.',13:old[13],14:old[14]}.items(): n.setName(v,i,3,1,0x409)
        o=f['OS/2']; o.version=4; o.fsType=0; o.achVendID='NONE'; o.usWeightClass=wt; o.usWidthClass=width; o.fsSelection=0x80|(0x20 if wt==700 else 0x40); f['head'].macStyle=1 if wt==700 else 0; f['head'].fontRevision=1.0
        if 'GlyphOrder' in f and f.reader and 'GlyphOrder' in f.reader.tables: del f['GlyphOrder']
        q=H.parents[1]/'exterm'/('' if k=='regular' else k)/(ps+'.ttf'); f.save(q)
        w={f['hmtx'][x][0] for x in f.getBestCmap().values()}; print(ps,len(f.getBestCmap()),'widths',w,q.stat().st_size)
