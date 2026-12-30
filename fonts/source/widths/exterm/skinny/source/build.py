"""Draw Exterm Skinny: python3 source/build.py, from the folder above source/.

The first 194 characters are made here; extend.py adds the later ones."""
from fontTools.fontBuilder import FontBuilder
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.ttLib.tables.O_S_2f_2 import Panose
from fontTools.agl import UV2AGL
from fontTools.ttLib import newTable
import pathops as po
from ink import box,cut
from pair import outlines
from design import draw

CHARS=(''.join(map(chr,range(32,127)))+'\u00a0'+
         '‘’“”«»–—…•·¡¿§¶©®°±×÷−≈≠≤≥¬µμ€£¥¢←↑→↓✓'+
         'áàâäãåçéèêëíìîïñóòôöõøúùûüýÿæœßÁÀÂÄÃÅÇÉÈÊËÍÌÎÏÑÒÓÔÖÕØÚÙÛÜÝÆŒ')

def compile_outlines():
    """Glyphs by name for Regular and Bold, and the names that do not match."""
    pair=draw(False),draw(True)
    for art in pair:
        art[' ']=art['\u00a0']=po.Path()
        art['.notdef']=cut(box(56,0,374,714),box(105,49,325,665))
    cmap={i:UV2AGL.get(i,'uni%04X'%i) for i in sorted(map(ord,CHARS))}
    cmap[0xa0]='uni00A0'
    glyphs={},{}
    for name,key in [('.notdef','.notdef'),*((n,chr(i)) for i,n in cmap.items()),('zero.dot','zero.dot')]:
        for g,o in zip(glyphs,outlines(pair[0][key],pair[1][key],key)): g[name]=o
    return cmap,glyphs

def build(cmap,glyphs,bold):
    fb=FontBuilder(1000,isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({n:(430,getattr(g,'xMin',0)) for n,g in glyphs.items()})
    fb.setupHorizontalHeader(ascent=960,descent=-250,lineGap=0)
    style='Bold' if bold else 'Regular'
    family='Exterm Skinny'
    full=family+' '+style
    ps='ExtermSkinny-'+style
    fb.setupNameTable(dict(familyName=family,styleName=style,fullName=full,psName=ps,
                           uniqueFontIdentifier='2.000;NONE;'+ps,version='Version 2.000'))
    fb.setupOS2(version=4,
                ySubscriptXSize=650,ySubscriptYSize=625,ySubscriptYOffset=140,
                ySuperscriptXSize=650,ySuperscriptYSize=625,ySuperscriptYOffset=355,
                ulCodePageRange1=1,ulCodePageRange2=0,
                sTypoAscender=960,sTypoDescender=-250,sTypoLineGap=0,
                usWinAscent=960,usWinDescent=250,usWeightClass=700 if bold else 400,
                fsSelection=160 if bold else 192,fsType=0,usWidthClass=3,
                sxHeight=500,sCapHeight=714,yStrikeoutSize=79 if bold else 58,
                yStrikeoutPosition=292,achVendID='NONE',usMaxContext=1,
                panose=Panose(bFamilyType=2,bSerifStyle=11,bWeight=8 if bold else 5,
                              bProportion=9,bContrast=2,bStrokeVariation=2,bArmStyle=3,
                              bLetterForm=2,bMidline=2,bXHeight=4))
    fb.setupPost(isFixedPitch=1,underlinePosition=-116,underlineThickness=78 if bold else 57)
    font=fb.font
    font['head'].macStyle=int(bold)
    font['head'].fontRevision=2.0
    font['head'].flags |= 4
    font['head'].created=font['head'].modified=3870806400
    font.recalcTimestamp=False
    addOpenTypeFeaturesFromString(font,'feature zero { sub zero by zero.dot; } zero;')
    font['gasp']=newTable('gasp')
    from fit import install
    chars={n:chr(k) for k,n in cmap.items()}
    chars['zero.dot']='0'
    install(font,chars,bold)
    return fb

if __name__=='__main__':
    cmap,glyphs=compile_outlines()
    builders=[build(cmap,glyphs[bold],bold) for bold in (False,True)]
    from extend import extend
    extend(builders)
    for fb,name in zip(builders,('font.ttf','bold.ttf')): fb.save(name)
