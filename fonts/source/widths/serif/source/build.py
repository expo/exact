"""Draw the four Exeter Skinny fonts: python3 source/build.py writes them beside source/."""
from pathlib import Path

ROOT=Path(__file__).resolve().parent.parent

from fontTools.fontBuilder import FontBuilder
from fontTools.ttLib import newTable
from fontTools.agl import UV2AGL
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from outline import Design, to_glyphs, rect, cut
from lower import lower
from spacing import TABULAR, tabular
from latin import latin
from signs import signs
from figures import figures
from caps import caps
from slant import vee
from accents import marks
from extended import extended
from indices import indices
from symbols import symbols
from currency import currency
from cyrillic import cyrillic
from greek import greek

REGULAR = ''.join(map(chr,range(32,127))) + '‘’“”–—…•·©°×÷−€£¥áàâäãåçéèêëíìîïñóòôöõøúùûüÿæœßÁÀÂÄÃÅÇÉÈÊËÍÑÓÖØÜÆŒ'


def name(c):
    if len(c)>1:
        return name(c[0])+c[1:] if c[1]=='.' and c[0]!='.' else c
    return UV2AGL.get(ord(c),'uni%04X'%ord(c))


def drawings(bold):
    d=Design(bold)
    lower(d)
    vee(d)
    caps(d)
    figures(d)
    signs(d)
    latin(d,REGULAR)
    assert set(REGULAR)==set(d.paths)
    d.put('.notdef',412,rect(48,0,364,696),cut(rect(96,46,316,650)))
    for c,w,p in tabular(d):
        d.put(name(c)+'.tnum',w,p)
    marks(d)
    extended(d)
    indices(d)
    symbols(d)
    currency(d)
    cyrillic(d)
    greek(d)
    return d


def build():
    masters=drawings(False),drawings(True)
    glyphs={},{}
    metrics={},{}
    assert masters[0].paths.keys()==masters[1].paths.keys()
    order=['.notdef',*REGULAR]+[name(c)+'.tnum' for c in TABULAR]
    order+=sorted(set(masters[0].paths)-set(order))
    for c in order:
        n=name(c)
        try:
            pair=to_glyphs(*(d.paths[c] for d in masters))
        except Exception as exc:
            raise ValueError('Drawing error in '+n) from exc
        for gl,d,gs,hm in zip(pair,masters,glyphs,metrics):
            gs[n]=gl
            hm[n]=d.widths[c],min((pt[0] for pt in gl.coordinates),default=0)
    from italics import prepare
    from repertoire import supplement
    roman=list(zip(masters,glyphs,metrics))
    italic=list(prepare(masters,glyphs,order,name,REGULAR))
    for faces in (roman,italic):
        for face in supplement(faces,roman,name,REGULAR):
            export(face)


def export(face):
    d,glyphs,metrics=face.model,face.glyphs,face.metrics
    italic=face.italic
    bold=d.bold
    cmap={ord(c):name(c) for c in d.widths if len(c)==1}
    fb=FontBuilder(1000,isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=960,descent=-250,lineGap=0)
    family='Exeter Skinny'
    style='Bold' if bold else 'Regular'
    if italic:
        style='Bold Italic' if bold else 'Italic'
    ps='ExeterSkinny-'+style.replace(' ','')
    fb.setupNameTable(dict(familyName=family,styleName=style,
        uniqueFontIdentifier='1.100;'+ps,fullName=family+' '+style,
        psName=ps,version='Version 1.100'))
    fb.setupOS2(sTypoAscender=960,sTypoDescender=-250,sTypoLineGap=0,
        fsType=0,usWinAscent=960,usWinDescent=250,usWidthClass=3,usWeightClass=700 if bold else 400,
        sxHeight=512,sCapHeight=696,fsSelection=(32 if bold else 64)|128,version=4,
        ySubscriptXSize=660,ySubscriptYSize=660,ySubscriptYOffset=145,
        ySuperscriptXSize=660,ySuperscriptYSize=660,ySuperscriptYOffset=340,
        yStrikeoutSize=46,yStrikeoutPosition=278,achVendID='NONE')
    fb.font['OS/2'].recalcCodePageRanges(fb.font)
    if 0x1b0 not in cmap:
        fb.font['OS/2'].ulCodePageRange1 &= ~(1<<8)
    # Match Exeter's request for smooth rasterization without grid fitting.
    gasp=fb.font['gasp']=newTable('gasp')
    gasp.version=1
    gasp.gaspRange={65535:10}
    fb.font['head'].macStyle=int(bold)
    fb.font['head'].fontRevision=1.1
    fb.setupPost(underlinePosition=-106,underlineThickness=d.v(46,60))
    fb.setupMaxp()
    if italic:
        from italics import finish
        finish(d,fb)
    from attachments import features
    addOpenTypeFeaturesFromString(fb.font,features(face))
    # Give closed releases a stable timestamp for byte-for-byte rebuilds.
    fb.font.recalcTimestamp=False
    fb.font['head'].created=fb.font['head'].modified=3881347200
    filename=('bold-italic.ttf' if bold else 'italic.ttf') if italic else (
        'bold.ttf' if bold else 'font.ttf')
    fb.save(ROOT/filename)


if __name__=='__main__':
    build()
