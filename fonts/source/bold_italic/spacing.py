"""Kerning in reading order. Base pairs are shared by related shapes."""
from unicodedata import normalize
from drawing import art
from european import HEADS, LETTERS, TAILS, give_room
from scripts import HEADS as OTHER_HEADS, TAILS as OTHER_TAILS, kern_scripts, script

def pairs():
    left={}
    right={}
    for ch in art:
        if len(ch)!=1:
            continue
        base=normalize('NFD',ch)[0]
        head={'ø':'o','Ø':'O','æ':'a','Æ':'A','œ':'o','Œ':'O','ß':'b',**HEADS}.get(ch,OTHER_HEADS.get(ch,OTHER_HEADS.get(base,base)))
        tail={'ø':'o','Ø':'O','æ':'e','Æ':'E','œ':'e','Œ':'E','ß':'o',**TAILS}.get(ch,OTHER_TAILS.get(ch,OTHER_TAILS.get(base,base)))
        left.setdefault(tail,[]).append(ch)
        right.setdefault(head,[]).append(ch)
    k={}
    def exact(first,second,value):
        for a in first:
            for b in second:
                k[a,b]=value
    def adjust(first,second,value):
        for a in first:
            for b in second:
                exact(left[a],right[b],value)

    # Lowercase. The one-storey a and g begin with the same bowl as d and q,
    # so they join the rounds. a d i l u end alike in the short turned foot.
    round_l='bop'
    round_r='acdegoq'
    foot='adilu'
    low='.,…'
    high='’”\'"'
    opening='‘“\'"'
    dashes='-–—'
    adjust(round_l,'vwy',-17)
    adjust(round_l,'x',-25)
    adjust(round_l,'z',-11)
    adjust('e','vwy',-14)
    adjust('e','x',-8)
    adjust('c','khlb',6)
    adjust('f','bhklp',-11)
    adjust('f','ij',-13)
    adjust('f','vwxzy',-6)
    adjust('f','ft',3)
    adjust(round_l,'f',-8)
    adjust('f','mnrsu',-26)
    adjust('f',round_r,-51)
    adjust('f',low,-65)
    adjust('f',dashes,-42)
    adjust('f',' ',-7)
    adjust('f',high+'!?',30)
    adjust('f',')]}',40)
    # The foot reaches under a neighbour's arm but not into another foot.
    adjust(foot,'mnrp',6)
    # Upright neighbours without an arch need a little more, as in ill and all.
    adjust(foot,'bhkl',11)
    adjust(foot,'vwy',-9)
    adjust(foot,'x',39)
    adjust(foot,'z',23)
    adjust(foot,'s',12)
    adjust(foot,'f',4)
    adjust(foot,'j',10)
    adjust('g','f',9)
    adjust('q','f',26)
    adjust('il',round_r,-14)
    adjust('il','u',-9)
    adjust('il','f',-7)
    adjust('il','t',-9)
    adjust('il','vwy',-18)
    adjust('il','s',6)
    adjust('il','bhkl',5)
    adjust('gqy','g',6)
    adjust('k',round_r,-35)
    adjust('k','ftvwy',17)
    adjust('k','s',-10)
    adjust('k',dashes,-36)
    adjust('r',round_r,-6)
    adjust('r','vwy',35)
    adjust('r','x',22)
    adjust('r','z',15)
    adjust('r','r',2)
    adjust('r',dashes,-34)
    adjust('r',low,-62)
    adjust('r',high,13)
    adjust('s','t',9)
    adjust('t','tf',24)
    adjust('t','vwy',18)
    adjust('t',round_r,-16)
    adjust('t',high,15)
    adjust('vwy',round_r,-16)
    adjust('vwy','s',-8)
    adjust('vy','vwyx',32)
    adjust('w','vwyx',30)
    adjust('vy',low,-57)
    adjust('w',low,-46)
    adjust('vwy',dashes,-18)
    adjust('x',round_r,-32)
    adjust('x','ftvwy',33)
    adjust('x',dashes,-29)
    adjust('z',round_r,-14)

    adjust('k','x',31)
    adjust('x','x',30)
    adjust('x','z',11)
    adjust('k','z',8)
    adjust('qg','j',34)
    adjust('j','j',14)
    adjust('c','tf',8)
    adjust('vwy','z',9)
    adjust('z','x',15)
    adjust('z','ftvy',8)
    adjust('t','x',36)
    adjust('t','sz',17)
    adjust('r','ft',45)
    adjust('w','ft',36)
    adjust('vy','ft',35)
    adjust('cg','x',9)
    exact('ç','j',23)

    # Capitals and initials.
    bowl='CGOQ'
    for a,b,value in [
        ('A',bowl,-27),('A','U',-16),('A','T',-128),('A','V',-150),
        ('A','W',-88),('A','Y',-148),('A','J',18),('A','A',18),
        ('A',round_r,-13),('A','t',-27),('A','vwy',-52),('A','u',-7),
        ('A','f',-12),('A','j',20),
        ('B','ATXY',-13),('B','VW',-14),('B','vwy',-6),
        ('C',bowl,-8),('C',round_r,-9),
        ('DO','A',-21),('DO','T',-38),('DO','VWX',-27),('DO','Y',-43),
        ('DO','Z',-12),('DO','J',-16),('DO','x',-10),
        ('E','A',9),('E','t',-8),('E','vwy',-11),
        ('F','A',-68),('F','J',-84),('F',bowl,-12),
        ('F',round_r,-32),
        ('F','mnprsu',-22),('F','vwyx',-22),
        ('G','TY',-17),('G','VW',-9),
        ('I','J',22),('I','TVWXY',12),
        ('J','A',-12),('J',round_r,-6),
        ('K',bowl,-52),('K','U',-8),
        ('K',round_r,-42),('K','u',-25),('K','vwy',-36),
        ('K','t',-19),
        ('L',bowl,-48),('L','U',-12),('L','T',-112),('L','V',-126),
        ('L','W',-96),('L','Y',-134),('L','A',17),('L','J',24),
        ('L',round_r,-22),('L','vwy',-57),('L','t',-32),('L','u',-10),
        ('P','A',-68),('P','J',-76),('P','XY',-16),
        ('P',round_r,-26),('P','s',-9),
        ('P','mnru',-8),
        ('Q','TY',-21),('Q','VW',-19),
        ('R',bowl,-20),('R','TY',-29),('R','VW',-25),
        ('R',round_r,-37),('R','u',-18),('R','t',-8),
        ('R','vwy',-14),('R','A',16),
        ('S','TY',-12),('S','VW',-8),
        ('T','A',-128),('T',bowl,-38),('T','J',-66),('T','S',-9),
        ('T','TWVY',22),('T','I',12),
        ('T',round_r,-132),
        ('T','s',-113),('T','u',-96),('T','mnpr',-95),
        ('T','vwyxz',-91),('T','ft',-12),
        ('U','A',-20),('U','J',-11),
        ('V','A',-153),('W','A',-89),('VW',bowl,-25),
        ('VW','J',-40),('VW','S',-10),('VW','VWY',22),('VW','T',19),
        ('VW','I',12),('V',round_r,-85),('W',round_r,-62),
        ('V','s',-64),('W','s',-49),
        ('V','mnpru',-42),('W','mnpru',-32),('VW','vwyxz',-18),
        ('VW','ft',-8),('VW','hklib',-10),
        ('X',bowl,-47),('X','S',-10),('X',round_r,-40),
        ('X','vwy',-29),('X','u',-22),
        ('Y','A',-149),('Y',bowl,-50),('Y','J',-69),
        ('Y','S',-21),('Y','VWYT',30),('Y','I',12),
        ('Y',round_r,-127),('Y','s',-110),
        ('Y','mnpru',-84),('Y','vwyxz',-47),('Y','ft',-18),
        ('Z',bowl,-23),('Z',round_r,-19),('Z','vwy',-15)
    ]:
        adjust(a,b,value)

    adjust('P','ft',24)
    adjust('P','vy',12)
    adjust('Q','f',30)
    adjust('Q','y',5)
    adjust('R','xX',24)
    adjust('R','J',16)
    adjust('C','J',32)
    adjust('c','J',36)
    adjust('t','I',10)
    adjust('t','Z',13)
    adjust('X','z',14)
    adjust('T','X',17)
    adjust('FVWY','X',15)
    adjust('f','TVWY7',28)
    adjust('f','XZ',13)
    adjust('f','¥',18)
    adjust('f','\\',29)
    adjust('txk','A',29)
    adjust('txk','X',32)
    adjust('AKLX','x',29)
    adjust('AKLX','X',29)
    adjust(foot,'I',17)
    adjust('Q','j',49)
    # Allow room for facing tips at the cap line and baseline.
    adjust('KX'+foot,'A',34)
    adjust(foot,'XZ',35)
    adjust(foot+'KXkxt','J',41)
    adjust(foot,'235',14)
    adjust(foot,'1',24)
    adjust('KX','VWYT',23)
    adjust('F','VWYT7',24)
    adjust('Y','7¥',29)
    adjust('TVW','7¥',21)
    adjust('¥7','VTY',26)
    adjust('¥','¥',15)
    exact('KX&1ltkxzadiuàáâãäåùúûü','Æ',40)
    exact('adiluàáâãäåùúûü','£',16)

    # Stops, quotation and separators.
    adjust('A',high,-81)
    adjust('A',dashes,-18)
    adjust(opening,'A',-80)
    adjust('L',high,-98)
    adjust('L',dashes,-43)
    adjust('K',dashes,-34)
    adjust('F',low,-99)
    adjust('P',low,-111)
    adjust('JUDO',low,-24)
    adjust('VTY',low,-86)
    adjust('W',low,-70)
    adjust('TY',':;',-50)
    adjust('VW',':;',-21)
    adjust('TY',dashes,-69)
    adjust('VW',dashes,-34)
    adjust('TVWY',high,18)
    adjust(opening,'TVWY',18)
    adjust('X',dashes,-34)
    adjust(dashes,'ATVWXY',-23)
    adjust('oepb','’”',-27)
    adjust('’‘“',round_r,-30)
    adjust('’‘“','s',-16)
    adjust(low,'’”',-78)
    adjust('bop',low,-11)
    adjust(foot,'.,;:…',20)
    adjust(foot,'!',22)
    adjust(foot,')]}',8)
    adjust(foot,'»›',42)
    adjust('t','»›',30)
    adjust('g','.,',6)
    adjust('Q','.,',20)
    adjust('YTV','/',-57)
    adjust('/','A',-38)
    adjust('/',round_r,-27)
    adjust('([{','j',46)
    adjust('[{','f',28)
    adjust('_','f',52)
    # The tails of f and j reach back into the word space.
    adjust(' ','fj',21)
    adjust(']','j',30)
    adjust('_','j',58)
    # Centre runs of underscores between letters. The ends clear the
    # descending hooks even where the application turns kerning off.
    adjust('([{','_',54)
    adjust(']¡','_',24)
    adjust('Q','_',55)
    adjust('ABCDEFGHIJKLMNOPRSTUVWXYZ0123456789','_',33)
    adjust('abcdefhiklmnoprstuvwxz','_',33)
    adjust('_','ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789',-33)
    adjust('_','abcdehiklmnopqrstuvwxz',-33)
    adjust('_',')]}',-9)
    adjust('_','gy',9)
    adjust('_','/',14)
    adjust('gjy','_',62)
    adjust('q','_',35)
    adjust('\\','_',34)
    adjust('/','Y\\',14)
    adjust('\\','/',-22)
    adjust('Y','\\',14)

    adjust('‚„','TVWY',-60)
    adjust('‚„','j',60)
    adjust('‚„','f',46)
    adjust('¡','jf',60)
    adjust('¿','jf',46)
    adjust('¿','y',-14)
    adjust('¿','ABCDEFGHIJKLMNOPQRSTUVWXYZ',-37)
    adjust('¿','abcdeghiklmnopqrstuvwxz',-34)

    adjust('\\','f',17)
    adjust('\\','y',-20)
    adjust('¿','_',44)
    adjust('¿','/',9)
    adjust('¿','}',-24)
    adjust(foot+'t','¿',29)
    adjust('xX','¿',14)
    adjust('/','`',18)
    adjust('°™*?','ftvy',25)
    adjust('°™*?','wx',16)
    adjust('ª«‹‘“','ft',31)
    adjust('«‹','J',22)
    adjust('€','J',34)
    adjust('tX','£',18)
    adjust('&','xXAJ',36)
    adjust('&','z¿',15)
    adjust('7FTKXVW/','¥',34)
    adjust('TVYFW7','™',18)
    adjust('rvywx','ªº',32)
    adjust('rvywx','%9',17)
    adjust('TF7?*','ªº',22)
    adjust('j','?',10)
    adjust(']','f',14)
    adjust('(','f',33)
    adjust('\\','j',36)

    # No kerning between tabular figures or against tabular punctuation.
    adjust('02589','1',13)
    adjust('1','1',18)
    adjust('1','3',14)
    adjust('568','4',7)
    adjust('4','4',14)
    adjust('1','7',-31)
    adjust('2','7',-21)
    adjust('1','2',10)
    adjust('1','4',-8)
    adjust('2','4',-20)
    adjust('3','7',-12)
    adjust('4','7',-39)
    adjust('4','1',-9)
    adjust('6','7',-18)
    adjust('7','06',-21)
    adjust('7','4',-46)
    adjust('7','2',-8)
    adjust('7','3',-12)
    adjust('7','1',25)
    adjust('7','7',18)
    adjust('7','.,',-74)
    adjust('8','7',-17)
    adjust('9','.,',-32)
    adjust('0','.,',-11)
    adjust('.,','0',-19)
    adjust('.,','7',-49)
    adjust('.,','1',13)
    adjust('1','.,',18)
    adjust('¥','1',28)

    adjust('TVFW','1',35)
    adjust('ZIrvywx?™','1',17)
    adjust('1','JxXA',21)
    adjust('2','Jx',19)
    adjust('6','1',8)
    adjust('7','WX',16)
    adjust('7','¥',27)
    adjust('0','7',-12)
    adjust('9','7',-12)
    adjust('9','23',-10)
    adjust('.,','6',-12)
    adjust('.,','9',-14)
    adjust('1','5',9)
    adjust('3','4',10)
    adjust('4','9',-12)
    adjust('¥','04689',-25)
    adjust('£','06',-15)
    adjust('£','4',-18)
    adjust('€','23',13)

    # The accent of a narrow letter can reach into its neighbours.
    exact('T','àâäåèêëòôö',-53)
    exact('T','ãñõÿ',-34)
    exact('T','ùûü',-48)
    exact('YŸ','àäãèëñòöõ',-49)
    exact('YŸ','âåêô',-65)
    exact('YŸ','ùûü',-39)
    exact('VW','ãñõ',-19)
    exact('V','àäèëòö',-37)
    exact('TVWYŸF','ìîï',46)
    exact('f','ìîï',55)
    exact('/','ìîï',34)
    exact('íîï','\\',30)
    exact('îï','TVWY',32)
    exact('îï','17¥',24)
    exact('îï','*°}%?]',16)
    exact('7¥','ìï',33)
    exact('€?[{*°','îï',16)
    exact('íîï','bhklß',12)
    exact('íîï','ij',30)
    exact('ij','ìîï',30)
    exact('íîï','ìîï',69)

    exact('í','VWYT',30)
    exact('í',')]}¥`',21)
    exact('([{','ì',21)
    exact('í','7',17)
    exact('î','1',38)
    exact('7','î',25)
    exact('KXCÇ','ìï',26)
    exact('IÍ','ï',18)
    exact('ï','IÍX',18)
    exact('ï','’”',10)
    exact('ï',')]}',15)
    exact('([{','ï',15)

    exact('ÌÍÎÏ','ÌÍÎÏ',36)
    exact('fíîï','ÌÍÎÏ',30)
    exact('ÌÍÎÏ','ìîï',36)

    exact('Î','Îì',48)
    exact('Í','Ì',45)
    exact('Î','\\`',31)
    exact('/','Î',18)
    exact('IÍZ™','î',22)
    exact('™','ï',20)
    exact('î','ªº',24)
    exact('R','Æ',22)
    exact('KX','ø',-13)
    exact('cç','Æ',16)


    # The room f is given for the Regular's sake is not wanted here.
    for b in art:
        if b!='.notdef':
            k['f',b]=k.get(('f',b),0)-32

    letters={c:g for c,g in art.items() if len(c)==1 and c!=' ' and script(c) in ('Latin',None)}
    give_room(k,letters,LETTERS); give_room(k,letters,'ŢŤŦȚ',40)
    kern_scripts(k,art,True)
    return {key:v for key,v in k.items() if v}
