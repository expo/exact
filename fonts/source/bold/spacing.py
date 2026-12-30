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

    # Open sides next to stems. These need no help in the Regular.
    adjust('ahimnu','x',-7)
    adjust('ahimnu','vy',-12)
    adjust('s','vwy',-14)
    adjust('s','x',-20)
    # Lowercase. Leave daylight at the tops of the branching pairs.
    round_l='bop'
    round_r='cdeoq'
    low='.,…'
    high='’”\'"'
    opening='‘“\'"'
    dashes='-–—'
    adjust(round_l,'vwy',-23)
    adjust(round_l,'x',-37)
    adjust(round_l,'z',-10)
    adjust('e','vwy',-19)
    adjust('e','x',-23)
    adjust('c','khlb',1)
    # A little separation at the bar ends in coffee, often and letters.
    adjust('f','ft',39)
    adjust('f','bhijklp',11)
    adjust('f','vwxzy',22)
    adjust('f','a',-15)
    adjust('f',round_r,-17)
    adjust('f',low,-36)
    adjust('f',high+'!?',48)
    adjust('f',')]}',41)
    # Tuck rounds into the space below the short ear.
    adjust('g',round_r,-26)
    adjust('g','a',-14)
    adjust('g','bhklmnpru',-9)
    adjust('g','tf',10)
    adjust('g','vwxy',17)
    adjust('k',round_r,-48)
    adjust('k','a',-26)
    adjust('k','ftvwy',2)
    adjust('k','s',-16)
    adjust('k',dashes,-23)
    adjust('kx','inlu',-5)
    adjust('l','bhikmnpru',-7)
    adjust('l','ag',4)
    adjust('l',round_r,-18)
    adjust('l','s',-7)
    adjust('l','t',-26)
    adjust('l','vwy',-39)
    adjust('l','j',9)
    adjust('l','l',-3)
    adjust('r',round_r,-8)
    adjust('r','a',-9)
    adjust('r','ft',31)
    adjust('r','vwy',22)
    adjust('r','x',18)
    adjust('r','z',14)
    adjust('r','g',12)
    adjust('r','r',12)
    adjust('r','nmh',8)
    adjust('r',dashes,-28)
    adjust('r',low,-53)
    adjust('r',high,13)
    adjust('s','t',-6)
    adjust('t','tf',29)
    adjust('t','hr',7)
    adjust('t','vwyx',16)
    adjust('t',round_r,-14)
    adjust('t',high,15)
    adjust('vwy',round_r,-22)
    adjust('vwy','a',-20)
    adjust('vwy','s',-10)
    adjust('vy','vwyftx',25)
    adjust('w','vwyftx',23)
    adjust('vy',low,-51)
    adjust('w',low,-37)
    adjust('vwy',dashes,-12)
    adjust('x',round_r,-43)
    adjust('x','ftvwy',1)
    adjust('x','a',-25)
    adjust('x',dashes,-19)
    adjust('z',round_r,-15)

    adjust('k','x',24)
    adjust('x','x',19)
    adjust('x','z',4)
    adjust('l','x',12)
    adjust('k','z',3)
    adjust('q','j',47)
    adjust('g','j',34)
    adjust('j','j',23)
    adjust('c','tf',-1)
    adjust('tvwy','z',9)
    adjust('z','za',-6)
    adjust('z','x',7)

    # Capitals and initials.
    bowl='CGOQ'
    for a,b,value in [
        ('A',bowl,-37),('A','U',-30),('A','T',-130),('A','V',-156),
        ('A','W',-95),('A','Y',-155),('A','J',14),('A','A',16),
        ('A','oecqd',-25),('A','t',-36),('A','vwy',-59),('A','u',-18),
        ('A','f',-17),('A','j',18),
        ('B','ATXY',-24),('B','VW',-29),
        ('B','vwy',-2),
        ('C',bowl,-17),('C','oecqd',-18),
        ('DO','A',-32),('DO','T',-31),('DO','VWX',-38),('DO','Y',-58),
        ('DO','Z',-17),('DO','J',-24),('DO','x',-17),
        ('E','A',4),('E','t',-9),('E','vwy',-18),
        ('F','A',-74),('F','J',-100),('F',bowl,-16),
        ('F','a',-20),('F','g',-28),('F',round_r,-40),
        ('F','mnprsu',-23),('F','vwyx',-14),
        ('G','TY',-31),('G','VW',-23),
        ('I','J',22),('I','TVWXY',16),
        ('J','A',-28),('J','oaceg',-16),
        ('K',bowl,-62),('K','U',-27),
        ('K',round_r,-52),('K','u',-42),('K','vwy',-46),
        ('K','a',-28),('K','t',-28),
        ('L',bowl,-43),('L','U',-21),('L','T',-121),('L','V',-134),
        ('L','W',-99),('L','Y',-150),('L','A',15),('L','J',17),
        ('L',round_r,-28),('L','a',-6),('L','vwy',-65),('L','t',-38),('L','u',-19),
        ('P','A',-86),('P','J',-105),('P','XY',-33),
        ('P','a',-38),('P',round_r,-39),('P','gs',-11),
        ('P','mnru',-8),
        ('Q','TY',-32),('Q','VW',-31),
        ('R',bowl,-25),('R','TY',-45),('R','VW',-45),
        ('R',round_r,-47),('R','u',-29),('R','t',-16),
        ('R','vwy',-19),('R','a',-23),('R','A',7),
        ('S','TY',-19),('S','VW',-16),
        ('T','A',-131),('T',bowl,-37),('T','J',-87),('T','S',-1),
        ('T','TWVY',19),('T','I',20),
        ('T','a',-116),('T',round_r,-138),('T','g',-114),
        ('T','s',-111),('T','u',-82),('T','mnpr',-79),
        ('T','vwyxz',-66),('T','ft',-9),
        ('U','A',-28),('U','J',-20),
        ('V','A',-156),('W','A',-100),('VW',bowl,-37),
        ('VW','J',-67),('VW','S',-17),('VW','VWY',17),('VW','T',20),
        ('VW','I',15),('V',round_r,-94),('W',round_r,-74),
        ('V','a',-78),('W','a',-62),('V','gs',-64),('W','gs',-51),
        ('V','mnpru',-52),('W','mnpru',-39),('VW','vwyxz',-21),
        ('VW','ft',-14),('VW','hklib',-20),
        ('X',bowl,-56),('X','S',-18),('X',round_r,-50),
        ('X','vwy',-50),('X','u',-34),
        ('Y','A',-160),('Y',bowl,-62),('Y','J',-105),
        ('Y','S',-34),('Y','VWYT',23),('Y','I',13),
        ('Y',round_r,-138),('Y','a',-122),('Y','gs',-117),
        ('Y','mnpru',-93),('Y','vwyxz',-47),('Y','ft',-28),
        ('Z',bowl,-23),('Z',round_r,-18),('Z','vwy',-14)
    ]:
        adjust(a,b,value)

    adjust('TY','ij',-8)
    adjust('f','TVWY7',69)
    adjust('f','XZ',55)
    adjust('f','I',48)
    adjust('f','¥',40)
    adjust('f','\\',51)
    adjust('f','`',24)
    adjust('txk','A',16)
    adjust('txk','X',11)
    adjust('AKLX','x',12)
    adjust('AKLX','X',26)
    adjust('Q','j',89)
    adjust('Q','_',30)
    # Allow room for facing tips at the cap line and baseline.
    adjust('KXl','A',19)
    adjust('l','X',16)
    adjust('KXlkxt','J',11)
    adjust('KX','VWYT',4)
    adjust('F','VWYT7',16)
    adjust('Y','7¥',22)
    adjust('TVW','7¥',14)
    adjust('¥7','VTY',21)
    adjust('¥','¥',15)
    exact('KX&1ltkxz','Æ',31)

    # Stops, quotation and separators.
    adjust('A',high,-77)
    adjust('A',dashes,-18)
    adjust(opening,'A',-76)
    adjust('L',high,-89)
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
    adjust('a','’”',-13)
    adjust('’‘“',round_r+'a',-26)
    adjust('’‘“','s',-16)
    adjust(low,'’”',-68)
    adjust('bop',low,-11)
    adjust('g','.,',6)
    adjust('Q','.,',37)
    adjust('YTV','/',-57)
    adjust('/','A',-38)
    adjust('/','acdeo',-29)
    adjust('([{','j',65)
    adjust(']','j',15)
    adjust('\\','j',63)
    adjust('_','j',101)
    adjust('([{','_',18)
    adjust('_',')]}',18)
    adjust('_','gy',21)
    adjust('_','/',38)
    adjust('gj','_',33)
    adjust('\\','_',34)
    adjust('/','Y\\',14)
    adjust('\\','/',14)
    adjust('Y','\\',14)

    adjust('‚„','TVWY',-60)
    adjust('‚„','j',40)
    adjust('¿¡','j',60)

    # No kerning between tabular figures or against tabular punctuation.
    adjust('1','05689',-5)
    adjust('09','7',-6)
    adjust('14','%',-10)
    adjust('0279','%',4)
    adjust('rvy','%',8)
    adjust('€','17',8)
    adjust('¥','7',11)
    adjust('02589','1',9)
    adjust('1','1',13)
    adjust('1','3',9)
    adjust('34568','4',12)
    adjust('4','4',21)
    adjust('1','7',-30)
    adjust('2','7',-9)
    adjust('1','2',9)
    adjust('1','4',-9)
    adjust('2','4',3)
    adjust('3','7',-9)
    adjust('4','7',-43)
    adjust('4','1',-21)
    adjust('6','7',-14)
    adjust('7','06',-24)
    adjust('7','4',-45)
    adjust('7','2',2)
    adjust('7','3',-7)
    adjust('7','1',22)
    adjust('7','7',18)
    adjust('7','.,',-69)
    adjust('8','7',-10)
    adjust('9','.,',-24)
    adjust('0','.,',-11)
    adjust('.,','0',-11)
    adjust('.,','7',-47)
    adjust('.,','1',9)
    adjust('1','.,',9)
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
    exact('f','ìîï',78)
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
    exact('Í','j',34)
    exact('RkVWY','X',24)
    exact('KXI','IÍ',10)
    exact('IÍ','ï',18)
    exact('ï','IÍX',18)
    exact('ï','’”',10)
    exact('ï',')]}',15)
    exact('([{','ï',15)

    exact('ÌÍÎÏ','ÌÍÎÏ',30)
    exact('fíîï','ÌÍÎÏ',30)
    exact('ÌÍÎÏ','ìîï',30)

    letters={c:g for c,g in art.items() if len(c)==1 and c!=' ' and script(c) in ('Latin',None)}
    give_room(k,letters,LETTERS); give_room(k,letters,'ŢŤŦȚ',40)
    kern_scripts(k,art)
    return {key:v for key,v in k.items() if v}
