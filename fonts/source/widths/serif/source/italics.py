"""Draw two compatible italics in the Exeter Skinny family."""
from penhand import Hand, LEAN, ANGLE, text_hand, running
from penroman import roman_hand, capitals
from penlatin import additions, marks
from penscripts import cyrillic, greek
from spacing import tabular
from outline import flip, shift

ARROWS='←↑→↓'


def sketch(model,name):
    d=Hand(model.bold)
    d.paths=model.paths.copy()
    d.widths=model.widths.copy()
    text_hand(d)
    running(d)
    roman_hand(d)
    capitals(d)
    additions(d)
    marks(d,model)
    cyrillic(d)
    greek(d)
    # Keep the more compact set of the wide family's italic capitals.
    # This is the last change to their proportions before applying slope.
    scale=d.v(.993,.986)
    for c in list(d.paths):
        if len(c)==1 and c.isupper():
            d.put(c,round(d.widths[c]*scale),flip(d.paths[c],scale,1))
    # Keep the tops of 5 and 7 clear of an upright closing quote
    # without increasing the fixed advance of a column of figures.
    for c,w,p in tabular(d):
        if c=='5':
            p=flip(p,d.v(.98,.955),1,d.v(-3,-8))
        if c=='7':
            p=shift(p,d.v(-20,-30))
        if c==',':
            p=shift(p,8)
        d.put(name(c)+'.tnum',w,p)
    d.widths['\u00a0']=d.widths[' ']
    assert d.paths.keys()==model.paths.keys()
    return d


def prepare(models,glyphs,order,name,approved):
    from incline import draw
    from italicspace import fit,tabular_edges
    uprights=list(zip(models,glyphs))
    masters=[sketch(d,name) for d in models]
    shapes={},{}
    for c in order:
        try:
            # Arrows point the same way in every style.
            a,b=draw(*(d.paths[c] for d in masters),0 if c in ARROWS else LEAN)
        except Exception as e:
            raise ValueError('Italic drawing error in '+name(c)) from e
        for gl,gs in zip((a,b),shapes):
            gs[name(c)]=gl
            gl.recalcBounds(None)
    for d,gs in zip(masters,shapes):
        kern,pads=fit(d,gs,uprights,approved,name)
        for i,side in enumerate(pads):
            for pad,seq in side.items():
                for c in seq:
                    d.widths[c]+=pad
                    if not i:
                        gs[name(c)].coordinates.translate((pad,0))
        metrics={}
        for c in order:
            gl=gs[name(c)]
            gl.recalcBounds(None)
            metrics[name(c)]=d.widths[c],getattr(gl,'xMin',0)
        chars=[c for c in order if len(c)==1 or c.endswith('.beforej')]
        tabular_edges(kern,chars,gs,d.widths,name)
        d.kern,d.pads=kern,pads
        yield d,gs,metrics


def finish(d,fb):
    f=fb.font
    f['head'].macStyle=int(d.bold)|2
    f['OS/2'].fsSelection=129+32*int(d.bold)
    f['post'].italicAngle=-ANGLE
    h=f['hhea']
    h.caretSlopeRise=1000
    h.caretSlopeRun=round(1000*LEAN)
    h.caretOffset=round(-256*LEAN)
