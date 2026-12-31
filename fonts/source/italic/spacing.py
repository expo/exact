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
    adjust(round_l,'vwy',-11)
    adjust(round_l,'x',-17)
    adjust(round_l,'z',-8)
    adjust('e','vwy',-9)
    adjust('e','x',-10)
    adjust('c','khlb',4)
    adjust('f','bhijklpvwxzy',-4)
    adjust('f','mnrsu',-22)
    adjust('f',round_r,-42)
    adjust('f',low,-56)
    adjust('f',dashes,-34)
    adjust('f',' ',-12)
    adjust('f',high+'!?',30)
    adjust('f',')]}',40)
    # The foot reaches under a neighbour's arm but not into another foot.
    adjust(foot,'mnrp',4)
    # Upright neighbours without an arch need a little more, as in ill and all.
    adjust(foot,'bhkl',10)
    adjust(foot,'vwy',-6)
    adjust(foot,'x',26)
    adjust(foot,'z',18)
    adjust(foot,'s',4)
    adjust(foot,'f',6)
    adjust(foot,'j',8)
    adjust('gq','f',12)
    adjust('gqy','g',5)
    adjust('k',round_r,-16)
    adjust('k','ftvwy',17)
    adjust('k','s',-5)
    adjust('k',dashes,-23)
    adjust('r',round_r,-10)
    adjust('r','ftvwy',30)
    adjust('r','x',22)
    adjust('r','z',15)
    adjust('r','r',-4)
    adjust('r',dashes,-28)
    adjust('r',low,-53)
    adjust('r',high,13)
    adjust('s','t',6)
    adjust('t','tf',18)
    adjust('t','vwyx',19)
    adjust('t',round_r,-8)
    adjust('t',high,15)
    adjust('vwy',round_r,-10)
    adjust('vwy','s',-6)
    adjust('vy','vwyftx',26)
    adjust('w','vwyftx',20)
    adjust('vy',low,-47)
    adjust('w',low,-37)
    adjust('vwy',dashes,-12)
    adjust('x',round_r,-16)
    adjust('x','ftvwy',15)
    adjust('x',dashes,-19)
    adjust('z',round_r,-8)

    adjust('k','x',31)
    adjust('x','x',26)
    adjust('x','z',11)
    adjust('k','z',8)
    adjust('qg','j',30)
    adjust('j','j',15)
    adjust('c','tf',5)
    adjust('tvwy','z',9)
    adjust('z','x',13)

    # Capitals and initials.
    bowl='CGOQ'
    for a,b,value in [
        ('A',bowl,-21),('A','U',-16),('A','T',-122),('A','V',-138),
        ('A','W',-79),('A','Y',-135),('A','J',18),('A','A',14),
        ('A','oecqd',-9),('A','t',-18),('A','vwy',-37),('A','u',-7),
        ('A','f',-12),('A','j',20),
        ('B','ATXY',-13),('B','VW',-14),('B','vwy',-6),
        ('C',bowl,-8),('C','oecqd',-10),
        ('DO','A',-21),('DO','T',-38),('DO','VWX',-20),('DO','Y',-34),
        ('DO','Z',-12),('DO','J',-16),('DO','x',-8),
        ('E','A',9),('E','t',-8),('E','vwy',-11),
        ('F','A',-62),('F','J',-73),('F',bowl,-12),
        ('F',round_r,-35),
        ('F','mnprsu',-18),('F','vwyx',-19),
        ('G','TY',-17),('G','VW',-9),
        ('I','J',22),('I','TVWXY',12),
        ('J','A',-12),('J',round_r,-6),
        ('K',bowl,-30),('K','U',-8),
        ('K',round_r,-25),('K','u',-15),('K','vwy',-20),
        ('K','t',-9),
        ('L',bowl,-37),('L','U',-12),('L','T',-95),('L','V',-114),
        ('L','W',-89),('L','Y',-119),('L','A',17),('L','J',24),
        ('L',round_r,-26),('L','vwy',-47),('L','t',-23),('L','u',-10),
        ('P','A',-72),('P','J',-76),('P','XY',-16),
        ('P',round_r,-38),('P','s',-13),
        ('P','mnru',-8),
        ('Q','TY',-21),('Q','VW',-19),
        ('R',bowl,-12),('R','TY',-29),('R','VW',-25),
        ('R',round_r,-28),('R','u',-14),('R','t',-8),
        ('R','vwy',-14),('R','A',8),
        ('S','TY',-12),('S','VW',-8),
        ('T','A',-122),('T',bowl,-38),('T','J',-66),('T','S',-9),
        ('T','TWVY',19),('T','I',12),
        ('T',round_r,-122),
        ('T','s',-107),('T','u',-87),('T','mnpr',-85),
        ('T','vwyxz',-95),('T','ft',-12),
        ('U','A',-16),('U','J',-11),
        ('V','A',-138),('W','A',-79),('VW',bowl,-20),
        ('VW','J',-40),('VW','S',-10),('VW','VWY',22),('VW','T',19),
        ('VW','I',12),('V',round_r,-78),('W',round_r,-61),
        ('V','s',-58),('W','s',-46),
        ('V','mnpru',-42),('W','mnpru',-32),('VW','vwyxz',-18),
        ('VW','ft',-8),('VW','hklib',-15),
        ('X',bowl,-23),('X','S',-10),('X',round_r,-22),
        ('X','vwy',-21),('X','u',-12),
        ('Y','A',-135),('Y',bowl,-34),('Y','J',-69),
        ('Y','S',-21),('Y','VWYT',30),('Y','I',12),
        ('Y',round_r,-112),('Y','s',-100),
        ('Y','mnpru',-82),('Y','vwyxz',-38),('Y','ft',-18),
        ('Z',bowl,-14),('Z',round_r,-10),('Z','vwy',-15)
    ]:
        adjust(a,b,value)

    adjust('f','TVWY7',25)
    adjust('f','XZ',13)
    adjust('f','¥',18)
    adjust('f','\\',29)
    adjust('txk','A',21)
    adjust('txk','X',19)
    adjust('AKLX','x',17)
    adjust('AKLX','X',16)
    adjust(foot,'I',10)
    adjust('Q','j',79)
    adjust('Q','_',30)
    # Allow room for facing tips at the cap line and baseline.
    adjust('KX'+foot,'A',26)
    adjust(foot,'XZ',24)
    adjust(foot+'KXkxt','J',27)
    adjust(foot,'235',10)
    adjust(foot,'1',24)
    adjust('KX','VWYT',20)
    adjust('F','VWYT7',19)
    adjust('Y','7¥',22)
    adjust('TVW','7¥',14)
    adjust('¥7','VTY',21)
    adjust('¥','¥',15)
    exact('KX&1ltkxzadiuàáâãäåùúûü','Æ',40)
    exact('adiluàáâãäåùúûü','£',16)

    # Stops, quotation and separators.
    adjust('A',high,-71)
    adjust('A',dashes,-18)
    adjust(opening,'A',-70)
    adjust('L',high,-83)
    adjust('L',dashes,-35)
    adjust('K',dashes,-34)
    adjust('F',low,-86)
    adjust('P',low,-95)
    adjust('JUDO',low,-19)
    adjust('VTY',low,-75)
    adjust('W',low,-60)
    adjust('TY',':;',-44)
    adjust('VW',':;',-21)
    adjust('TY',dashes,-61)
    adjust('VW',dashes,-34)
    adjust('TVWY',high,18)
    adjust(opening,'TVWY',18)
    adjust('X',dashes,-27)
    adjust(dashes,'ATVWXY',-23)
    adjust('oepb','’”',-23)
    adjust('’‘“',round_r,-24)
    adjust('’‘“','s',-16)
    adjust(low,'’”',-68)
    adjust('bop',low,-11)
    adjust(foot,'.,;:…',18)
    adjust(foot,'!',18)
    adjust(foot,')]}',8)
    adjust(foot,'»›',42)
    adjust('t','»›',30)
    adjust('g','.,',6)
    adjust('Q','.,',37)
    adjust('YTV','/',-57)
    adjust('/','A',-38)
    adjust('/',round_r,-27)
    adjust('([{','j',65)
    adjust('([{','f',24)
    adjust('_','f',96)
    # The tails of f and j reach back into the word space.
    adjust(' ','fj',16)
    adjust(']','j',15)
    adjust('\\','j',63)
    adjust('_','j',101)
    adjust('([{','_',18)
    adjust('_',')]}',18)
    adjust('_','gy',21)
    adjust('_','/',38)
    adjust('gjy','_',30)
    adjust('\\','_',34)
    adjust('/','Y\\',14)
    adjust('\\','/',14)
    adjust('Y','\\',14)

    adjust('‚„','TVWY',-60)
    adjust('‚„','j',60)
    adjust('‚„','f',40)
    adjust('¡','jf',60)
    adjust('¿','jf',100)
    adjust('¿','y',25)

    # No kerning between tabular figures or against tabular punctuation.
    adjust('02589','1',10)
    adjust('1','1',15)
    adjust('1','3',11)
    adjust('34568','4',11)
    adjust('4','4',16)
    adjust('1','7',-27)
    adjust('2','7',-19)
    adjust('1','2',7)
    adjust('1','4',-8)
    adjust('2','4',-14)
    adjust('3','7',-12)
    adjust('4','7',-32)
    adjust('4','1',-15)
    adjust('6','7',-13)
    adjust('7','06',-21)
    adjust('7','4',-34)
    adjust('7','2',-8)
    adjust('7','3',-12)
    adjust('7','1',17)
    adjust('7','7',15)
    adjust('7','.,',-65)
    adjust('8','7',-11)
    adjust('9','.,',-24)
    adjust('0','.,',-11)
    adjust('.,','0',-11)
    adjust('.,','7',-42)
    adjust('.,','1',13)
    adjust('1','.,',13)
    adjust('¥','1',28)

    # The accent of a narrow letter can reach into its neighbours.
    exact('T','àâäåèêëòôö',-58)
    exact('T','ãñõÿ',-41)
    exact('T','ùûü',-48)
    exact('YŸ','àäãèëñòöõ',-45)
    exact('YŸ','âåêô',-65)
    exact('YŸ','ùûü',-39)
    exact('VW','ãñõ',-24)
    exact('V','àäèëòö',-37)
    exact('TVWYŸF','ìîï',46)
    exact('f','ìîï',56)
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

    exact('ÌÍÎÏ','ÌÍÎÏ',30)
    exact('fíîï','ÌÍÎÏ',30)
    exact('ÌÍÎÏ','ìîï',30)


    # The room f is given for the Regular's sake is not wanted here.
    for b in art:
        if b!='.notdef':
            k['f',b]=k.get(('f',b),0)-32

    letters={c:g for c,g in art.items() if len(c)==1 and c!=' ' and script(c) in ('Latin',None)}
    give_room(k,letters,LETTERS); give_room(k,letters,'ŢŤŦȚ',40)
    kern_scripts(k,art,True)
    return {key:v for key,v in k.items() if v}
