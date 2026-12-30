"""Extend the two sides of a pair independently. The original optical
exceptions take precedence over the pair on the unaccented letter.
"""
from collections import defaultdict
from unicodedata import normalize
from accents import HOOKS
from cyrillic import SAME as CYR
from greek import SAME as GRK
from indices import SUP, SUB
from spacing import pairs


def sides(c):
    letter=normalize('NFD',c[0])[0]
    b=CYR.get(letter,GRK.get(letter,letter))
    return {
        'Đ':'DD','Ð':'DD','đ':'dd','Ł':'LL','ł':'ll','ħ':'hh','Ħ':'HH','Ŧ':'TT',
        'ŧ':'tt','Þ':'HP','þ':'bp','ð':'oo','ı':'ii','Ŀ':'LL','ŀ':'l·','ſ':'ff',
        'ĸ':'kk','Ə':'OO','ə':'oo','Ŋ':'NN','ŋ':'nn','Ĳ':'IJ','ĳ':'ij','ẞ':'HB',
        'µ':'uu','‐':'--','‑':'--','‚':',,','„':',,','\xa0':'  ',
        'Δ':'AA','Λ':'AA','Θ':'OO','Ω':'OO','Ψ':'VV','Π':'HH','Г':'HF','Я':'ЯH',
        'Ф':'OO','Ю':'HO','Б':'HB','У':'УУ','Ж':'XK','З':'SB','Э':'SO','Є':'CC',
        'И':'HH','Ц':'HЦ','Ш':'HH','Щ':'HЦ','Ч':'ЧH','Ь':'HЬ','Ъ':'ЪЬ','Ы':'HH',
        'Л':'ЛH','Љ':'ЛЬ','Њ':'HЬ','Ћ':'HH','Ђ':'HЂ','Џ':'HH','Ґ':'HF',
        'н':'nn','м':'mm','п':'nn','в':'nв','ж':'xk','к':'kk','и':'nn','ц':'nц',
        'ш':'nn','щ':'nц','ч':'чn','ь':'nь','ъ':'ъь','ы':'nn','л':'лn','я':'яn',
        'з':'sз','э':'so','є':'cc','ю':'no','љ':'ль','њ':'nь','ћ':'hn','ђ':'hj',
        'џ':'nn','ґ':'nг','г':'nг','ф':'oo','б':'бo',
        'α':'oα','ε':'oc','δ':'δo','η':'nn','θ':'δo','ι':'it','κ':'kk',
        'ν':'vν','π':'πt','ρ':'ρo','ς':'oς','σ':'oσ','τ':'πt','υ':'υo',
        'φ':'oo','χ':'χx','ω':'oo',
    }.get(b,b*2)


def extend(keys,approved,bold):
    v=lambda a,b:b if bold else a
    old=pairs(approved,bold)
    ends,starts=defaultdict(list),defaultdict(list)
    for c in keys:
        l,r=sides(c)
        starts[l].append(c)
        ends[r].append(c)
    # A common shape has just one entry in the spacing table while we
    # work. Expand its aliases only when writing the final GPOS lookup.
    same={**CYR,**GRK,'Ϊ':'Ï','Ϋ':'Ÿ','Ї':'Ï','ї':'ï','Ё':'Ë','ё':'ë',
          'Ѐ':'È','ѐ':'è','Đ':'Ð','·':'·',';':';','‐':'-','‑':'-'}
    copies=defaultdict(list)
    for c in keys:
        copies[same.get(c,c)].append(c)
    def pair(a,b):
        return same.get(a,a),same.get(b,b)
    kern={}
    # Copy the side of the plain form. In particular, accents on the
    # first letter must not undo an existing exception on the second.
    for (l,r),n in old.items():
        for a in ends.get(l,[l]):
            for b in starts.get(r,[r]):
                kern[pair(a,b)]=old.get((a,b),old.get((l,b),old.get((a,r),n)))

    def k(lhs,rhs,n):
        for l in lhs:
            for r in rhs:
                for a in ends.get(l,[l]):
                    for b in starts.get(r,[r]):
                        kern[pair(a,b)]=n

    # Additional round sides, cut-in capitals and quotation marks.
    k('A','»›',-12)
    k('A','«‹',-32)
    k('»›','A',-23)
    k('VYT','«‹',-45)
    k('W','«‹',-31)
    k('T','»›',-25)
    k('vwy','«‹',-14)
    k('«‹','vwy',8)
    k('T','«‹',-50)
    k('A','™',-45)
    k('L','™',-55)

    # Big diagonals, open bowls, and the low left side of Л / Д.
    k('A','Ч',-56)
    k('A','Ъ',-48)
    k('A','ДЛ',14)
    k('A','У',-9)
    k('L','У',-12)
    k('R','У',7)
    k('O','У',-15)
    k('XVTWY','У',14)
    k('TF','ЛД',-43)
    k('P','ЛД',-44)
    k('YV','ЛД',-59)
    k('O','ЛД',-18)
    k('BK','ЛД',7)
    k('У','A',-76)
    k('У','O',-24)
    k('У','ЛД',-60)
    k('У','Я',-40)
    k('У','aосеэз',-53)
    k('У','дл',-61)
    k('У','пмя',-30)
    k('У','чъу',-14)
    k('У','.,…',-75)
    k('У','-',-43)
    k('У','Т',13)
    k('У','б',-16)
    k('ХКЖ','Ч',-14)
    k('КЖ','Я',6)
    k('Ь','Т',-49)
    k('Ь','Ч',-32)
    k('Ь','YV',-37)
    k('Ь','X',-12)
    k('Ь','A',-9)
    k('Ь','Ъ',-29)
    k('Ь','О',-8)
    k('Ь','у',-15)
    k('Ь','т',-22)
    k('ТГ','Я',-27)
    k('ТГ','ЗЭ',-15)
    k('Т','дл',-48)
    k('Т','я',-47)
    k('Т','ч',-18)
    k('Т','б',-9)
    k('Г','A',-76)
    k('Г','ЛД',-55)
    k('Г','О',-18)
    k('Г','аоесзэя',-62)
    k('Г','лд',-69)
    k('Г','нмв',-36)
    k('Г','б',-14)
    k('Г','.,…',-89)
    k('Г','-',-52)

    # Small Cyrillic text. Some pairs share only the leading serif.
    k('аовьз','т',-18)
    k('кж','у',-10)
    k('кж','сое',-14)
    k('кж','а',-6)
    k('кж','б',-8)
    k('бов','лд',-14)
    k('вьз','х',-10)
    k('вз','у',-11)
    k('ь','у',-20)
    k('ь','ч',-18)
    k('ь','ъ',-10)
    k('ь','т',-31)
    k('ь','л',-9)
    k('у','лд',-28)
    k('у','я',-17)
    k('у','з',-12)
    k('у','б',-5)
    k('т','а',-16)
    k('т','ое',-25)
    k('т','я',-24)
    k('т','з',-11)
    k('т','дл',-36)
    k('т','.,…',-40)
    k('т','-',-24)
    k('т','ху',12)
    k('г','а',-16)
    k('г','ое',-24)
    k('г','я',-24)
    k('г','дл',-37)
    k('г','.,…',-56)
    k('г','-',-24)
    k('г','ух',14)
    k('дц','у',10)
    k('ь','Т',-12)
    k('я','ч',-8)

    # Greek. Allow for the lower projecting strokes of chi and gamma.
    k('Α','γνπτυχ',-20)
    k('ΤΥΓ','πυγ',-15)
    k('ΤΥΓ','ρ',-46)
    k('ΤΥΓ','χ',-23)
    k('ΚΧ','υπγ',-21)
    k('σ','αοωε',-6)
    k('ν','ρ',-15)
    k('ν','.,…',-36)
    k('χ','αοε',-15)
    k('α','γπν',-8)
    k('ο','γχπ',-11)
    k('ρ','ντ',-13)
    k('γ','αο',-19)
    k('λ','ουεα',-24)
    k('λ','γνπτ',-31)
    k('κ','αο',-16)
    k('κ','υπ',-13)
    k('ψ','χ',-5)

    # Local adjustments, applied after the general side mappings.
    def tune(lhs,rhs,n):
        for a in lhs:
            for b in rhs:
                kern[pair(a,b)]=n
    elevated='bhklþĥħķĺļľŀłſ'
    highT='TŢŤŦȚΤТ'
    highV='VYÝŶŸỲWŴẀẂẄΥΧХУЎ'
    iwide='ĩīĭïîĵї'
    following='jĵј'
    tune('ďľ','mnpqrsuvwxyząęůúáéíóýňıŋ',v(-17,-25))
    tune('ďľ','acdegoæœə',v(-25,-32))
    tune('ďľ',elevated+highT+highV+'X\\¥₩',v(57,69))
    tune('ďľ','ijĳį’”*іј',v(20,28))
    for z,off in [('ď',0),('ľ',-10)]:
        tune(z,[c for c in keys if c.isupper() and sides(c)[0] in 'BDEFHIJKLMNPRUZ'],v(50,59)+off)
        tune(z,'řĭī',v(56,75)+off)
        tune(z,'šžìïĩїϊΐ',v(41,56)+off)
        tune(z,'č¯¨λ΅№™¹²³⁵⁷⁸⁹⅞₦₪₽₿',v(39,54)+off)
        tune(z,'ΞΠΣΨΫЂЋЊЏПЧЪҐћђ',v(57,70)+off)
        tune(z,'"\'7[',v(26,34)+off)
        tune(z,')]}`',v(46,58)+off)
    tune('ť',highV+'XΫ',v(9,14))
    tune('ſ','JMNUXZĲĴĹŇÜ\\¥¨¯¹²³⁷⁸⁹ΐϊ΅ΖΜΝΠΣΨΫЈМПЧЪђћ₩₪№™⅞)]}`',30)
    tune('ſ','ÑÙÚÛŃŅŊŨŪŬŮŰŲŹŻŽ',26)
    tune('ť',elevated+iwide,v(11,18))
    tune(highT,'řěčšĕğĝŏō',-37)
    tune(highT,'ő',-45)
    tune(highT,'ūŭűũů',-22)
    tune(highV,'ěčšřĕğĝŏōő',-26)
    tune(highT+'FX'+highV,iwide,21)
    tune('f',iwide,v(28,34))
    tune('ſ',elevated+iwide,v(52,59))
    tune('ſ',highT+highV,v(40,49))
    tune(iwide,elevated+iwide,16)
    tune('ïї','f',7)
    tune('ïї','ïї',19)
    tune('ĨĪÏЇ','ÏĨĪЇ',17)
    tune('ÏΪЇ','ĥ',21)
    tune(highV+'ΎΫ','ăĕё',-12)
    tune('ΧХ','ř',-11)
    tune('ģļĻķŅņŖŗȘșȚțţŞş',following,v(32,45))
    tune('ĄĮįĘąų',following,v(97,119))
    tune('ĄĮįĘąų','JĴЈ',v(49,61))
    tune('ĄįĘ','yýÿŷỳуў',v(28,38))
    tune('ąųĮ','yýÿŷỳуў',v(19,28))
    tune('ĄĮįĘąų','_',v(21,29))
    tune('ĄĮįĘą','gģĝğġŋђ',21)
    tune('ęŲ',following,20)
    tune('ţ','jĵј',v(45,64))
    tune('Ą','/_]}₁₂į',29)
    tune('Į','/',17)
    tune('Ą','JĴЈ',v(65,82))
    tune('¡¿¦ςζξηή',following,v(29,39))
    tune('¶¸',following,v(50,70))
    tune('¸Д','JĴЈ',25)
    tune('ΔΛΑΆА','УЎ',-6)
    tune('QĄqĮį([\\_{','χ',28)
    tune('χ',following,v(78,91))
    tune('χ','JĴЈ',31)
    tune('_','₁₃₅',12)
    tune('ЦЩДцщд','jĵј',v(45,63))
    tune('цщд','уў',v(13,21))
    tune('ДЦЩ','УЎ',7)
    tune('ГҐ','А',-75)
    tune('ГҐ','ОФС',-20)
    tune('ГҐ','аоеёєсэя',-55)
    tune('ГҐ','лд',-63)
    tune('ГҐ','ЛД',-50)
    tune('ГҐ','уў',v(-16,-12))
    tune('ГҐ','т',v(-11,-8))
    tune('ГҐ','ч',-26)
    tune('ГҐ','б',-8)
    tune('ГҐ','нмвшщцы',-34)
    tune('ГҐ','.,…',-85)
    tune('Т','УЎ',10)
    tune('ТГҐ','ё',-46)
    tune('оерб','т',-18)
    tune('т','оесє',-24)
    tune('т','т',10)
    tune('гт','уў',12)
    tune('БВЬЪЉЊ','Т',-26)
    tune('БВЬЪЉЊ','УЎ',-24)
    tune('ОФЮ','Т',-20)
    tune('УЎ','аоесэя',-48)
    tune('УЎ','т',-19)
    tune('УЎ','рнкпшщциьюывм',-27)
    tune('УЎ','Ч',13)
    tune('ГҐ','р',-35)
    tune('Ѓ','аоесэя',-55)
    tune('Ѓ','А',-75)
    tune('гѓґ','оесє',-24)
    tune('КЖ','уў',-20)
    tune('УЎ','ОФС',-23)
    tune('Л','УЎ',10)
    tune('ΑΛΔΆ','Ψ',-55)
    tune('Ψ','ΑΛΔ',-58)
    tune('ΤΥΓ','άέήίόύώϊϋ',-17)
    tune('ΑΛΔΆ','Τ',-65)
    tune('Τ','ΑΛΔ',-65)
    tune('ΑΛΔΆ','ΥΎΫ',-84)
    tune('ΥΎΫ','ΑΛΔ',-85)
    tune('Γ','ΑΛΔ',-69)
    tune('Γ','ΟΘΩ',-17)
    tune('Γ','αεοσω',-56)
    tune('ΚΧ','αοεωάόέώ',-19)
    tune('ΤΥΓ','ιηκμ',-31)
    tune('ΤΥΓ','θδ',5)
    tune('ΤΥΓ','λ',8)
    tune('γ','λ',-9)
    tune('σ','τ',-12)
    tune('αά','ν',-9)
    tune('λ','όά',-13)
    tune('ν','άόέώ',-22)
    tune('τπ','άόέώ',-12)
    tune('Τ','αεοσω',-58)
    tune('ΥΎΫ','αεοσω',-70)
    tune('ν','αοε',-24)
    tune('ρ','τ',-13)
    tune('οπρ','χ',-12)
    tune('τπ','αοε',-13)

    # Left-hand tonos occupies the space over the slope of alpha.
    tune([a for a in keys if a.isupper()],'Ά',8)
    tune('“‘"\'','Ά',7)
    tune(highT,'ΌΏ',-4)
    for i,num in enumerate('0123456789'):
        tune(num,'⁄',(-42,-12,-12,-34,-13,-34,-36,-88,-33,-61)[i])
        tune('⁄',num,(-42,-25,-20,-25,-108,-21,-74,-8,-33,-32)[i])
        tune(SUP[i],'⁄',(-187,-129,-138,-167,-139,-166,-173,-213,-172,-202)[i])
        tune('⁄',SUB[i],(-215,-188,-190,-196,-264,-192,-231,-177,-207,-205)[i])
    tune('⁷','⁴',-17)
    tune('₇','₄',-17)
    tune('₁₂₄','jĵј',v(78,99))
    tune('₃₅₆₈','jĵј',v(34,48))
    tune('₺','127',-35)
    tune('₺','38',-19)
    tune('₹₽','4',-35)
    tune('₹','06',-10)
    tune('₽','56',-14)
    tune('₩₦','1',-15)
    tune('₫','46',-14)
    tune('17','¢',-23)
    tune('1','¼½¾⅓⅔⅛⅜⅝',-14)
    tune('7','¼½¾⅓⅔⅛⅜⅝⅞',8)

    # Keep the caron clear of k even without pair positioning. Return
    # the added width wherever the following character has its own fit.
    for c in copies:
        if c.isalpha() or ('ľ',c) in kern:
            kern['ľ',c]=kern.get(('ľ',c),0)-v(34,40)
    # Preserve incoming pairs on the contextual forms. Their hooks end
    # earlier, so the j is able to sit closer than after a full ogonek.
    for c in HOOKS:
        alt=c+'.beforej'
        for l in copies:
            if (l,c) in kern:
                kern[l,alt]=kern[l,c]
        tune([alt],following,v(29,45) if c!='į' else v(40,54))
    tune('ΥΎΫ','ϊ',24)
    tune(highT,'îï',14)
    tune('ď','Ж¾⁰⅔⅜',18)
    tune('ť','Ψ',16)
    tune('ſ',[c for c in keys if c.isupper() and sides(c)[0] in 'BDEFHIKLPR'],23)
    tune('QĄ','Д',15)
    tune('ŋ₀',following,18)
    tune('YÝŶŸΎΥΫỲ','ā',-44)
    tune('χ','χ_',8)
    tune('_','₂',12)
    tune('αά','ЛЉлљ',7)
    tune('Ą','_χ',46)
    tune('Д',following,v(64,80))
    tune('QĄ_',['į.beforej'],v(66,76))
    tune('ĮįχДд\\₁₂₄',['į.beforej'],v(51,63))
    tune('([{qąĘųţЦЩцщ¸¿₃₅₈₫',['į.beforej'],v(33,46))
    tune('gĝğġģς₆¶',['į.beforej'],14)
    kern.update(old)
    return {(a,b):n for (l,r),n in kern.items() if n
            for a in copies[l] for b in copies[r]}
