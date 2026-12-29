"""Pairs in design units. Give priority to the shape facing the gap.

The ordinary GPOS pairs are set in groups first. A final minimum-distance
check protects accents, punctuation and overhangs at unusual boundaries.
The letters added later take part through the sides named in kinship.py.
"""
from functools import cache
import numpy as np
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from inspect_type import profiles
from kinship import head, tail, rules, lookup


def fit(tt,name,bold,first,later,change=None):
    """Kern every pair of the font. `first` holds the first letters, whose pairs are settled.
    `later` knows the characters of source/more.
    `change` may go over the pairs before accents and overhangs get their room."""
    chars=[c for c in map(chr,tt.getBestCmap()) if later.kerned(c)]
    sides={side: [(c,side(c) or '\n') for c in chars] for side in (tail,head)}
    @cache
    def group(g,side):
        return [c for c,like in sides[side] if c in g or like in g]

    values={}
    def k(left,right,reg,dark=None):
        val=dark if bold and dark is not None else reg
        for a in group(left,tail):
            for b in group(right,head):
                values[a,b]=val

    def added(left,right,reg,dark=None):
        val=round(dark if bold and dark is not None else reg)
        for a in group(left,tail):
            for b in group(right,head):
                if a not in first or b not in first:
                    values[a,b]=val

    # Lowercase
    round_in="cdegoqøœ"
    round_out="bopø"
    tip="vwy"
    stops='.,…'
    quotes='’”\'"'
    k('a',tip,-8)
    k('ae', 'j',-4)
    k('e','bghklmnpru',-5)
    k('e','aæ',-6)
    k('e',tip,-14)
    k('e','tf',-7)
    k('e','x',-7)
    k('c',round_in,-9)
    k('c','lui',-4)
    k('f',round_in,-14)
    k('f','aæ',-7)
    k('f','i',8,16)
    k('f','blhkß',7,13)
    k('f','f',12,9)
    k('f','t',12,8)
    k('f',stops,-28)
    k('f','?!',14)
    k('f',quotes,22)
    k('q','j',35)
    k(' ','j',12)
    k('hmn',tip,-8)
    k('k',round_in,-27,-23)
    k('k','aæ',-13)
    k('k','u',-7)
    k('k','-',-29)
    k('l','cdegoqøœ',-9)
    k('l',tip,-18)
    k('l','tf',-9)
    k('l','s',5)
    k('l','l',2)
    k(round_out,tip,-16,-15)
    k(round_out,'x',-20)
    k(round_out,'tz',-6)
    k(round_out,stops,-13)
    k(round_out,quotes,-19)
    k('r',round_in,-19)
    k('r','aæ',-10)
    k('r','s',-4)
    k('r','nmp',8,6)
    k('r','r',4)
    k('r',tip,16,14)
    k('r','tf',24,19)
    k('r','x',10)
    k('r','z',6)
    k('r','-',-28)
    k('r',stops,-47,-40)
    k('s',tip,-4)
    k('t',round_in,-9)
    k('t','s',5)
    k('t','t',9,5)
    k('t','f',7,5)
    k('t','x',13)
    k('t','-',-12)
    k(tip,round_in,-17,-15)
    k(tip,'aæ',-17,-14)
    k(tip,'s',-8)
    k(tip,'ft',13)
    k(tip,tip,7,8)
    k(tip,'-',-14)
    k(tip,stops,-36)
    k('w',stops,-29)
    k('x',round_in,-21)
    k('x','aæ',-9)
    k('x','-',-23)
    k('z',round_in,-10)

    # Initials, abbreviations and capitals
    bowls="CGOQØŒ"
    after="DOQØ"
    k('A',bowls,-23)
    k('A','U',-13)
    k('A','T',-56,-52)
    k('A','V',-84)
    k('A','W',-55,-51)
    k('A','Y',-76)
    k('A',round_in,-8)
    k('A','u',-9)
    k('A','t',-15)
    k('A','vy',-36)
    k('A','w',-29)
    k('A','-',-16)
    k('A',quotes,-66)
    k('A','?',-28)
    k('B','A',-8)
    k('B','TYV',-15)
    k('B','W',-10)
    k('C',bowls,-17)
    k('C',round_in,-8)
    k('C',tip,-21)
    k(after,'AÆ',-23)
    k(after,'T',-22)
    k(after,'V',-24)
    k(after,'W',-16)
    k(after,'YX',-28)
    k(after,'Z',-13)
    k(after,stops,-34)
    k(after,quotes,-18)
    k('EÆŒ',bowls,-11)
    k('EÆŒ',tip,-10)
    k('F','AÆ',-47)
    k('F','J',-38)
    k('F','aæ',-26)
    k('F',round_in,-14)
    k('F','mnpurs',-12)
    k('F',stops,-63)
    k('G','TY',-7)
    k('I','J',13)
    k('I',round_in,-7)
    k('J','AÆ',-13)
    k('J',stops,-17)
    k('KX',bowls,-33)
    k('KX',round_in,-24)
    k('KX','aæ',-8)
    k('KX','u',-13)
    k('KX',tip,-31)
    k('KX','t',-17)
    k('KX','-',-26)
    k('L',bowls,-18)
    k('L','T',-60)
    k('L','V',-57)
    k('L','W',-40)
    k('L','Y',-68)
    k('L',tip,-25)
    k('L',quotes,-68)
    k('L','-',-19)
    k('P','AÆ',-46)
    k('P','J',-42)
    k('P',round_in,-15)
    k('P','aæ',-16)
    k('P',stops,-76)
    k('P','Y',-16)
    k('P','T',-9)
    k('R',bowls,-12)
    k('R','TV',-17)
    k('R','W',-10)
    k('R','Y',-23)
    k('R',round_in,-15)
    k('R','aæ',-8)
    k('R','u',-11)
    k('R','-',-18)
    k('S',tip,-13)
    k('T','AÆ',-56,-52)
    k('T',bowls,-23)
    k('T','J',-45)
    k('T','S',-9)
    k('T',round_in,-76,-69)
    k('T','aæ',-72,-65)
    k('T','s',-60,-58)
    k('T','mnpru',-52,-48)
    k('T','vwxyz',-46)
    k('T','.-,…',-58)
    k('T',':;',-39)
    k('T','t',-11)
    k('U','AÆ',-14)
    k('U',stops,-15)
    k('V','AÆ',-84)
    k('V',bowls,-24)
    k('V','J',-40)
    k('V','S',-14)
    k('V',round_in,-39)
    k('V','aæ',-42)
    k('V','s',-31)
    k('V','mnpru',-22)
    k('V','-',-32)
    k('V',stops,-57)
    k('V',':;',-24)
    k('W','AÆ',-55,-51)
    k('W',bowls,-16)
    k('W','J',-27)
    k('W','S',-9)
    k('W',round_in,-27,-25)
    k('W','aæ',-30,-26)
    k('W','s',-19)
    k('W','mnpru',-14)
    k('W','-',-19)
    k('W',stops,-43)
    k('W',':;',-17)
    k('Y','AÆ',-76)
    k('Y',bowls,-30)
    k('Y','J',-47)
    k('Y','S',-19)
    k('Y',round_in,-61)
    k('Y','aæ',-60)
    k('Y','mnpru',-38)
    k('Y','s',-49)
    k('Y','vwy',-20)
    k('Y','t',-16)
    k('Y','-',-51)
    k('Y',stops,-68)
    k('Y',':;',-38)
    k('Z',bowls,-17)
    k('Z',round_in,-10)
    k('Z',tip,-11)

    # Punctuation and proportional figures only. Tabular figures have
    # their own glyphs, so no digit pair can disturb column alignment.
    k('‘“\'"','AÆ',-59)
    k('‘“\'"',round_in,-17)
    k('‘“\'"','aæs',-13)
    k('‘“\'"',bowls,-16)
    k('’\'','s',-16)
    k('’\'','t',-5)
    k('’\'','lvrm',-8)
    k(stops,quotes,-35)
    k(stops,'YVT',-51)
    k(stops,'W',-35)
    k(stops,tip,-23)
    k(stops,bowls,-13)
    k('-','ATVWXY',-14)
    k('-','TY',-45)
    k('-','V',-26)
    k('-',tip,-13)
    k('-','x',-23)
    k('1','12',6)
    k('1',stops+':;',10)
    k(stops,'1',8)
    k('l','1',14)
    k('gq','1',8)
    k('I','1',6)
    k('l','I',10)
    k('1','47',-16)
    k('2','4',-23)
    k('4','4',10)
    k('4','1',4,8)
    k('$€£¥#','1',4,10)
    k('4','7',-17)
    k('7','06',-17)
    k('7','4',-39)
    k('7',stops,-48)
    k('9',stops,-14)
    k('0',stops,-11)
    k(stops,'7',-28)
    k('/','A',-29)
    k('/',round_in+'aæs',-19)

    rules(added)
    later.pairs(added)
    if change:
        change(values,chars,bold)
    plain=np.array([[values.get((a,b),0) for b in chars] for a in chars])

    # Clip only as needed for the specific accent or overhang. Distances
    # include the nearest diagonal, e.g. between a dot and a hooked f.
    ink=profiles(tt,chars)
    left=np.array([ink[b].left for b in chars])
    gap=34 if bold else 40
    single={}
    for a,row in zip(chars,plain):
        minimum=-(left+ink[a].near(gap)).min(axis=1)
        later.clearance(a,chars,minimum,ink,left)
        for i in np.flatnonzero(row<minimum):
            b=chars[i]
            if a+b!='__':
                v=later.clear(a,b,int(row[i]),int(minimum[i]))
                if v!=row[i]:
                    values[a,b]=single[a,b]=v

    # A colon between figures is raised to their middle, and spaced as before.
    digits='0123456789'
    timed={(a if a!=':' else 'colon.time',b if b!=':' else 'colon.time'):v
           for (a,b),v in values.items() if a+b!='::' and ((a==':' and b in digits) or (a in digits and b==':'))}
    figures=' '.join(name(d) for d in digits), ' '.join(f'digit{d}.tab' for d in digits)
    features=["languagesystem DFLT dflt;", "languagesystem latn dflt;",
              "languagesystem grek dflt;", "languagesystem cyrl dflt;",
              f"@proportional = [{figures[0]}];", f"@tabular = [{figures[1]}];",
              "@figures = [@proportional @tabular];",
              "feature tnum {", "sub @proportional by @tabular;", "} tnum;",
              "feature calt {", "sub @figures colon' @figures by colon.time;", "} calt;"]
    features+=later.features
    features+=lookup({**single,**timed},plain,chars,name)
    addOpenTypeFeaturesFromString(tt,"\n".join(features))
