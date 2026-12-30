"""Draw Exterm Narrow: python3 source/build.py, from the folder above source/."""
from fontTools.fontBuilder import FontBuilder
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.O_S_2f_2 import Panose

import fitting
import shaping
import strikes
from design import Face
from extend import extend, name, names_of
from fit import install
from pen import pair


def drawings():
    """Both weights of every character, and the ones whose points differ."""
    a,b=Face(False),Face(True)
    order=['.notdef',*sorted(c for c in a.paths if len(c)==1),'zero.dot']
    regular,bold,odd={},{},[]
    for c in order:
        regular[c],bold[c],same=pair(a.paths[c],b.paths[c],a.radius.get(c,11))
        if not same: odd.append(c)
    return regular,bold,odd


def build(glyphs,bold):
    face=Face(bold)
    names=names_of(glyphs)
    cmap={ord(ch):key for ch,key in names.items() if len(ch)==1}
    drawings={name(c):g for c,g in glyphs.items()}
    fb=FontBuilder(1000,isTTF=True)
    fb.setupGlyphOrder(list(drawings))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(drawings)
    fb.setupHorizontalMetrics({key:(500,getattr(g,'xMin',0)) for key,g in drawings.items()})
    fb.setupHorizontalHeader(ascent=960,descent=-250,lineGap=0)
    family='Exterm Narrow'
    style='Bold' if bold else 'Regular'
    ps='ExtermNarrow-'+style
    version='3.000'
    fb.setupNameTable(dict(familyName=family,styleName=style,psName=ps,
                           fullName=family+' '+style,version='Version '+version,
                           uniqueFontIdentifier=version+';'+ps))
    panose=Panose()
    panose.__dict__.update(bFamilyType=2,bSerifStyle=11,bWeight=8 if bold else 5,
        bProportion=9,bContrast=2,bStrokeVariation=2,bArmStyle=3,bLetterForm=2,
        bMidline=2,bXHeight=4)
    fb.setupOS2(sTypoAscender=960,sTypoDescender=-250,sTypoLineGap=0,
                usWinAscent=960,usWinDescent=250,sxHeight=500,sCapHeight=714,
                usWeightClass=700 if bold else 400,usWidthClass=4,
                fsSelection=128+(32 if bold else 64),version=4,fsType=0,
                panose=panose,achVendID='NONE',usBreakChar=32,
                yStrikeoutPosition=292,yStrikeoutSize=face.h,
                ySubscriptXSize=650,ySubscriptYSize=625,ySubscriptYOffset=140,
                ySuperscriptXSize=650,ySuperscriptYSize=625,ySuperscriptYOffset=355,
                ulCodePageRange1=1,ulCodePageRange2=0)
    fb.setupPost(isFixedPitch=1,underlinePosition=-116,underlineThickness=face.h)
    f=fb.font
    f['head'].fontRevision=3.0
    f['OS/2'].recalcCodePageRanges(f)
    f['head'].macStyle=1 if bold else 0
    f['head'].created=f['head'].modified=3881260800  # 28 Dec 2026
    f['head'].lowestRecPPEM=10
    f.recalcTimestamp=False
    f['gasp']=newTable('gasp')
    f['gasp'].gaspRange={65535:10}
    shaping.install(f,names,bold)
    install(f,{c:name(c) for c in face.paths},bold)
    fitting.install(f,names,glyphs.keys()-face.paths.keys(),bold)
    strikes.install(f,names)
    fb.save('bold.ttf' if bold else 'font.ttf')


if __name__=='__main__':
    regular,bold,odd=drawings()
    extend(regular,bold)
    build(regular,False)
    build(bold,True)
    print('points differ:',' '.join(odd) or 'none')
