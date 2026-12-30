"""Optical pairs. Groups here enumerate code points, not glyph names.
Compose into one pair lookup per face. Later, more specific rows win.
"""
import unicodedata
from outline import line as P, shift, parts


TABULAR="0123456789.,:"


def tabular(d):
    # The tabular one has a longer entry stroke and a wider base.
    # Give times and amounts a common grid even across changes of weight.
    for c in TABULAR:
        width=444 if c.isdigit() else 222
        if c=='1':
            p=d.v(P((64,541),(64,571),(119,590,193,625,243,666),(259,666),
                    (259,109),(259,49,275,37,358,29),(358,0),(80,0),(80,29),
                    (166,38,184,47,184,104),(184,493),(184,532,175,541,140,541)),
                  P((57,531),(57,568),(115,589,205,628,259,666),(283,666),
                    (283,114),(283,59,299,47,379,37),(379,0),(74,0),(74,37),
                    (151,46,168,53,168,107),(168,489),(168,524,158,531,122,531)))
            p=shift(p,d.v(8,-6))
        elif c==':':
            # Centre the dots on the lining figures for 07:40 and 11:11.
            dot=shift(d.paths['.'],(width-d.widths['.'])//2)
            p=parts(shift(dot,0,d.v(133,118)),shift(dot,0,d.v(435,420)))
        else:
            p=shift(d.paths[c],round((width-d.widths[c])/2))
        yield c,width,p


def pairs(chars,bold):
    kern={}
    def k(lhs,rhs,n):
        for a in lhs:
            for b in rhs:
                if a in chars and b in chars:
                    kern[a,b]=n
    def group(s):
        return ''.join(c for c in chars if unicodedata.normalize('NFD',c)[0] in s)
    A=group('A')
    O=group('CGOQØŒ')
    round_l=group('cdeoqøœ')
    a=group('aæ')
    u=group('u')
    y=group('vwy')
    period='.,…'
    close='’”\'"'
    # From the headline proofs.
    k(A,'T',-65)
    k(A,'V',-94)
    k(A,'W',-67 if bold else -72)
    k(A,'Y',-84)
    k(A,O,-22)
    k(A,group('U'),-14)
    k(A,y,-20)
    k(A,close,-54)
    k(A,'t',-10)
    k(A,'-',-20)
    k(A,'XxÆ'+A,17)
    k(A,'fßzZ',9 if bold else 6)
    k(A,'MNÑ',8 if bold else 5)
    k('F',A+'Æ',-49)
    k('F','J',-16)
    k('F','TVWXYî',10)
    k('F',period,-79)
    k('F',a+round_l+'sg',-21)
    k('F','mnñr'+u,-12)
    k('F',O,-10)
    k('K',O,-26)
    k('K',round_l,-18)
    k('K',y,-20)
    k('K',u,-12)
    k('L','T',-60)
    k('L','V',-62)
    k('L','W',-52)
    k('L','Y',-80)
    k('L',O,-16)
    k('L',close,-61)
    k('L',y,-15)
    k('L','t',-9)
    k('L','-',-18)
    k('P',A+'Æ',-56)
    k('P',period,-86)
    k('P','J',-66)
    k('P',round_l,-11)
    k('P',a,-13)
    k('P','T',-10)
    k('R','T',-19)
    k('R','VW',-22)
    k('R','Y',-31)
    k('R',O,-14)
    k('R',round_l,-10)
    k('R',y,-7)
    k('R',a,3)
    k('S','T',-9)
    k('T',A+'Æ',-65)
    k('T',O,-24)
    k('T',a,-55)
    k('T',round_l,-61)
    k('T','s',-49)
    k('T','g',-39)
    k('T','mnñpr'+u,-31)
    k('T','vwxyÿ',11 if bold else 6)
    k('T','z',-8)
    k('T','J',-21)
    k('T','-',-55)
    k('T',period,-68)
    k('T',':;',-31)
    k('T','S',-10)
    k('V',A+'Æ',-94)
    k('V',O,-30)
    k('V',a,-40)
    k('V',round_l,-50)
    k('V','gs',-34)
    k('V','mnñpr'+u,-18)
    k('V','-',-43)
    k('V','J',-8)
    k('V',period,-70)
    k('W',A+'Æ',-67 if bold else -74)
    k('W',O,-23)
    k('W',a,-37)
    k('W',round_l,-38)
    k('W','gs',-23)
    k('W','mnñpr'+u,-12)
    k('W','J',-6)
    k('W','-',-24)
    k('W',period,-57)
    k('X',O,-21)
    k('X',round_l,-17)
    k('X',y,-14)
    k('Y',A+'Æ',-85)
    k('Y',O,-36)
    k('Y',a,-69)
    k('Y',round_l,-78)
    k('Y','gs',-52)
    k('Y','mnñpr'+u,-32)
    k('Y','vwxy',-14)
    k('Y','J',-7)
    k('Y',period,-85)
    k('Y','-',-62)
    k('Y',':;',-34)
    k('VWY','S',-8)
    k('VWXY','TVWXY',17)
    k('T','TVWXY',10)
    k('VWXY','ïìî',16)
    k('VWXY',group('U')+'bhkl',9)
    k(group('U'),'VWXY',8)
    # Clear the left dot, wave or tip without giving up the fit
    # of an acute or grave and its base.
    k('T','äâ',-38)
    k('T','ëêöô',-46)
    k('T','ã',-26)
    k('T','õ',-39)
    k('VWY','äã',-25)
    k('VWY','ëöõ',-32)
    k('VWY','ï',22)
    k('T','îï',14)
    k('F','ï',11)
    k('KkRXx',A+'XxÆ',18)
    k('D'+group('OØ'),'TVWX'+A,-20)
    k('D'+group('OØ'),'Y',-32)
    k(group('U'),A,-11)
    k(group('U'),period,-22)
    k('B','TY',-12)
    k('J',A,-10)
    k('J',period,-25)
    k('‘“\'"',A+'Æ',-60)

    # Lowercase sidebearings first, then specific combinations.
    k('cç',a,12)
    k('cç','s',9)
    k('cç',u,5)
    k(group('eœæ'),'s',6)
    k(group('eœæ'),a,7)
    k('f','bhkl',20)
    k('f','j',6)
    k('f','îïì',23)
    k('f','TVWXY',25)
    k('f','BDEFHIKLMNPRUÜ]}',13)
    k('f',round_l,-21)
    k('f',a,-11)
    k('f',period,-27)
    k('f',close,14)
    k('g',y,12)
    k('g','j',52 if bold else 39)
    k('g','x',9)
    k('k',round_l,-12)
    k('k','-',-19)
    k('k','hlifmrn',8)
    k('r',round_l,-20 if bold else -21)
    k('r',a,-16)
    k('r','nm'+u,9 if bold else 3)
    k('r','r',2 if bold else -3)
    k('r',y+'x',4 if bold else 3)
    k('r','s',-9)
    k('r',group('i')+'l',-5 if bold else -7)
    k(group('y'),' ',12 if bold else 15)
    k('r','t',9)
    k('r','-',-22)
    k('r',period,-43)
    k('t',a+'s',9)
    k(group('oø')+'bp',y,-14)
    k(group('oø')+'bp','x',-12)
    k(a,y,-17)
    k('vx'+group('y'),round_l,-17)
    k('w',round_l,-17)
    k('v',group('e'),-28)
    k(y,a,-14)
    k(y,'-',-15)
    k(y,period,-39)
    k(y+'x',y+'xt',19)
    k(y,'f',11)
    k('x','f',15)
    k('x','mnñpr'+u,8)
    k(y,'mnpr'+u,8)
    k('s',y,-8)
    k('z',round_l,-7)
    k('ï','ï',19)
    k('ï','VWXY',9)
    k('vxwyÿ','j',10)
    k('j','j',18 if bold else 10)
    k(group('au')+'d',A+'ÆXx',10 if bold else 7)
    k('‘“','J',-20)
    k('‘“',a+round_l,-22)
    k('‘“','s',-12)
    k('’','s',-17)
    k('’',round_l,-27)
    k('’','t',-11)
    k('’','rnm',-9)
    k('’','d',0)
    k('s',a,4)
    k(period,close,-27)
    k('7',period,-44)
    k('7','4',-19)
    k('1','1',-9)
    k('4','1',-8)
    # Low-reaching shapes and projecting tails.
    k('Q','g/]}',24)
    k('Q','_',49)
    k('Q',')p',18)
    k('Q','yÿ',36)
    k('Q','j',118)
    k('Q','J',60)
    k('q([{','j',92 if bold else 82)
    k('q([{','yÿ',13 if bold else 8)
    k('_','j',112 if bold else 92)
    k('_','yÿ',33 if bold else 22)
    k('[{','_',16)
    k('_',']}',16)
    k('q([{','J',36)
    k('_','J',58 if bold else 44)
    k('\\','j',92)
    k('\\','J',44)
    k(']ç|','j',53 if bold else 39)
    k('_','/g',24)
    k('¥','¥ï',16)
    k('\\','_yÿ',14)
    k('f','\\¥',11)
    k('VWXY','¥',17)
    k('¥','VWXY',17)
    k('\\','/',13)
    k('/','\\',13)
    k('&',A+'XxÆ',9)
    return kern


def substitutions(name):
    from accents import HOOKS
    data=['languagesystem %s dflt;'%tag for tag in ('DFLT','latn','grek','cyrl')]
    data.append('feature ccmp {')
    for c in HOOKS:
        data.append("sub %s' [j %s %s] by %s;" %
                    (name(c),name('ĵ'),name('ј'),name(c+'.beforej')))
    data.append('} ccmp;')
    data.append('feature tnum {')
    data.extend('sub %s by %s.tnum;'%(name(c),name(c)) for c in TABULAR)
    data.append('} tnum;')
    return data


def features(design,approved,name):
    from kerning import extend
    chars={c for c in design.paths if len(c)==1 or c.endswith('.beforej')}
    data=substitutions(name)
    data.append('feature kern {')
    for (a,b),n in sorted(extend(chars,approved,design.bold).items()):
        if n:
            data.append('pos %s %s %d;'%(name(a),name(b),n))
    data.append('} kern;')
    return '\n'.join(data)
