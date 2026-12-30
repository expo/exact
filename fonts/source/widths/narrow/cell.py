"""The characters that must meet across cells, fitted from the skinny cell to a wider one. Strokes keep their weight."""
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
BLOCKS=(*range(0x2580,0x25a0),*range(0x1fb00,0x1fb3c),*range(0xe0b0,0xe0b4),0x2571,0x2572,0x2573,*range(0x2504,0x2506),*range(0x2508,0x250a),0x254c,0x254d)
LINES=tuple(c for c in range(0x2500,0x2580) if c not in BLOCKS); DOTS=tuple(range(0x2800,0x2900))
def contours(value):
    out=[]
    for op,p in value:
        if op=='moveTo': out.append([])
        out[-1].append((op,p))
    return out
def fit(font,skinny,width):
    """Replace the cell characters of font. All strokes of a line drawing lie within 110 units of the middle or reach an edge."""
    cs,cf=skinny.getBestCmap(),font.getBestCmap(); gs=skinny.getGlyphSet(); old=gs[cs[0x2500]].width; k=width/old; mid=old/2; done=0
    def line(p):
        x,y=p; a=mid-110
        if abs(x-mid)<=110: return x+width/2-mid,y
        return (x*(a+width/2-mid)/a,y) if x<mid else (width-(old-x)*(a+width/2-mid)/a,y)
    for c in(*BLOCKS,*LINES,*DOTS):
        if c not in cs or c not in cf: continue
        r=DecomposingRecordingPen(gs); gs[cs[c]].draw(r); pen=TTGlyphPen(None)
        for con in contours(r.value):
            if c in DOTS: xs=[q[0] for _,p in con for q in p if q]; m=(min(xs)+max(xs))/2; move=lambda p:(p[0]+m*(k-1),p[1])
            else: move=line if c in LINES else lambda p:(p[0]*k,p[1])
            for op,p in con: getattr(pen,op)(*[q if q is None else tuple(round(v) for v in move(q)) for q in p])
        n=cf[c]; g=pen.glyph(); font['glyf'][n]=g; g.recalcBounds(font['glyf']); font['hmtx'][n]=(round(width),getattr(g,'xMin',0)); done+=1
    return done
