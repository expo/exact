"""Kerning for the added letters.

A side that looks like that of one of the first letters is kerned like it.
TAILS names the letter whose right side a letter shares, for when it comes
first in a pair, and HEADS the one whose left side it shares, for when it
comes second. None stands for a side that has nothing to give. Sides that
are new here go by one of their own letters, and get pairs in `rules`.
"""
from functools import cache
from unicodedata import normalize


def sides(*rows):
    """Rows of `letters=key`, where the key may be left out for None."""
    out = {}
    for row in rows:
        for word in row.split():
            letters, _, key = word.partition('=')
            out.update(dict.fromkeys(letters, key or None))
    return out


TAILS = sides(
    # Latin. The apostrophes of d, l, t and L keep the next letter off.
    'đĳŀĦŊĿ= ðə=o ħ=h ı=i ł=l ŋ=n þ=p ĐÐ=D Ĳ=J Ł=L Ŧ=T ŧ=t Þ=Þ ẞ=B Ə=O ď=ď ľ=ľ ťĽ=',
    # Greek
    'ΑΔΛ=A Β=B Γ=Г Ε=E Ζ=Z ΗΠΜΝΞ= ΘΟΦ=O Ι=I Κ=K Ρ=P Σ=Σ Τ=T Υ=Y Χ=X Ψ=Ψ Ω=Ω',
    'αιπ=α βδθουφψω=o γ=y ε=c ζξς=ζ η=n κ=k λ=λ μµ= ν=v ρ=p σ=σ τ=τ χ=x',
    # Cyrillic
    'А=A Б=Б ВЗ=B ГҐ=Г ДЦЩИЛМНПЧШЫЯЋЏ= Е=E ЖК=K ОФЭЮ=O Р=P С=C Є=C Т=T У=У Х=X ЬЪЉЊЂ=Ь Ѕ=S І=I Ј=J',
    'а=a бофэю=o вз=в гґ=г дцщилмнпчшыяџ= е=e жк=k р=p сє=c т=т у=y х=x ьъљњ=ь ђћ=h ѕ=s і=i ј=j',
    '‚„=, ‹«=« ›»=» ₴₽=€',
    # Those of source/more. Letters that are made of others and marks go by the first of these.
    'ĸƙ=k ŉ=n ſƒ=f ƁƐ=B Ɔ=O ƉƊ=D Ƒ=F Ƙ=K ƔҲ=X Ʋ=O ƳҮҰ=Y ƴɣ=y ɓɔʋ=o ɖɗ=d ɛ=s',
    'Ғ=Г ҖҚ=K Ө=O Ә=O ғ=г җқ=k ң=n үұ=v ҳ=x һ=h әө=o ӯ=y ӣ=n ӢҢҶҷҺ=',
    '\u00ad‐‑=- ¢₡₦₩₪₫₱₲₵₸₹₺₾₿=€')
HEADS = sides(
    'đ=d ð=o ħ=h ı=n ĳ=i łŀ=l ŋ=n þ=b ə=a ĐÐĦŁŊÞẞ= Ĳ=I Ŧ=T ŧ=t Ə=O',
    'ΑΔΛ=A ΒΓΕΗΙΚΜΝΠΡΞΣΩ= Ζ=Z ΘΟΦ=O Τ=T Υ=Y Χ=X Ψ=Ψ ΆΈΉΊΌΎΏ=',
    'ασςοδθφω=o β= γν=v ε=s ζξ=ζ ηικμµ=n λ=λ πτ=т ρ=p υψ=u χ=x',
    'А=A Д=Д ЛЉ=Л Ж=X ЗЭ=З ОСФЄ=O ТЂЋ=T Ъ=Ъ У=У Х=X Ч=Ч Я=Я Ѕ=S Ј=J БВГҐЕИКМНПРЦШЩЫЬЮЊЏІ=',
    'а=a б=o вгґийкнпцшщыьюњџм=n р=p д=д лљ=л ж=x зэ=s еосєф=o тъ=т у=y х=x ч=ч я=я ђћ=h ѕ=s і=i ј=j',
    '‚„=, ‹«=« ›»=»',
    'ĸ=n ſƒ=f ɓ=h ƙ=k ɔɛ=s ɖɗ=d ʋ=u ƴɣ=y ƔҲҖ=X ƳҮҰ=Y ƆƐ=S Ʋ=U ƁƉƊƑƘŉ=',
    'ӨӘ=O Ҷ=Ч Ӯ=У ө=o ә=a үұ=v ғқңӣ=n җҳ=x ҷ=ч һ=h ӯ=y ҒҚҢҺӢ=',
    '\u00ad‐‑=-')
for c, like in {'\u00a0': ' ', '\u037e': ';', '\u0387': '·'}.items():
    TAILS[c] = HEADS[c] = like


def seen(table, c):
    if c in table:
        return table[c]
    base = normalize('NFD', c)[0]
    return table.get(base, base)


@cache
def tail(c):
    return seen(TAILS, c)


@cache
def head(c):
    return seen(HEADS, c)


def rules(k):
    """Pairs for the new sides, in units: Regular, then an optional Bold value."""
    rounds, tips, stops, high = 'cdegoqøœ', 'vwy', '.,…', '’”\'"“‘'
    flat = 'mnpru'

    # Under the tick of d and l there is room for a low letter.
    k('ď',rounds+'aæs'+flat+'z',-26,-24)
    k('ľ',rounds+'aæs'+flat+'z',-16,-14)

    # The arms of ge and te, and what fits below them.
    for a, by in ('г',0), ('т',4), ('τ',10), ('σ',14):
        k(a,rounds,-20+by,-16+by)
        k(a,'aæ',-14+by*.6,-10+by*.6)
        k(a,'лλ',-38+by*2,-32+by*2)
        k(a,'д',-34+by*2,-28+by*2)
        k(a,'я',-10+by*.6)
        k(a,'s',-6+by*.4)
        k(a,stops,-50+by*2,-44+by*2)
        k(a,'-',-26+by)
    # Round sides, then the open top of the soft sign.
    for a in 'bopø', 'в':
        k(a,'т',-9)
        k(a,'ч',-6)
        k(a,'л',-8)
        k(a,'д',-6)
        k(a,'я',-6)
        k(a,'λ',-6)
    k('в',tips,-9)
    k('в','x',-10)
    k('в',stops,-9)
    k('ь','т',-40,-34)
    k('ь','ч',-28,-24)
    k('ь',tips,-34,-30)
    k('ь','x',-18)
    k('ь','я',-10)
    k('ь','s',-7)
    k('ь','л',-5)
    k('ь',stops,-13)
    k('ь',high,-46,-40)
    k('aec','т',-7)
    k('aec','ч',-8)
    k('k','т',-5)
    k('k','ч',-10)
    k('x','ч',-8)
    k('vwy','лд',-26,-22)
    k('vwy','я',-12)
    k('vwy','λ',-14)
    k('n','ч',-4)
    # The foot of alpha and iota runs under the next letter.
    k('αλ',tips,-12)
    k('αλ',rounds,-6)
    k('αλ','т',-7)
    k('ζ',rounds,-6)
    k('ζ','т',-6)

    # Capitals with an arm, or with arms that open upwards.
    k('Г',rounds,-66,-58)
    k('Г','aæ',-60,-52)
    k('Г','s',-50,-44)
    k('Г',flat,-34,-30)
    k('Г','AÆ',-60,-54)
    k('Г',tips+'xz',-32,-28)
    k('Г','т',-32,-28)
    k('Г','ч',-30,-26)
    k('Г',stops,-78,-68)
    k('Г',':;',-34)
    k('Г','-«»',-48,-42)
    k('Г','OCGQ',-14)
    for a, by in ('T',0), ('Г',0), ('У',6), ('Y',-4), ('V',18), ('W',30), ('P',36):
        k(a,'лд',-72+by,-62+by)
        k(a,'я',-54+by,-48+by)
        k(a,'λ',-34+by*.6,-28+by*.6)
        k(a,'ЛД',-46+by*.6,-40+by*.6)
    k('T','т',-42,-36)
    k('T','ч',-44,-38)
    k('У',rounds,-46,-40)
    k('У','aæ',-46,-40)
    k('У','s',-38,-34)
    k('У',flat,-26,-22)
    k('У','AÆ',-68,-62)
    k('У','OCGQ',-18)
    k('У','т',-18)
    k('У','ч',-16)
    k('У',tips,-8)
    k('У',stops,-72,-64)
    k('У',':;',-26)
    k('У','-«»',-34,-30)
    k('Y','т',-26,-22)
    k('A','У',-52,-46)
    k('A','Ъ',-36,-32)
    k('A','Ч',-46,-40)
    k('A','т',-24,-20)
    k('A','ч',-28,-24)
    k('A','Ψ',-20)
    k('KX','т',-22,-18)
    k('KX','ч',-26,-22)
    k('KX','Ч',-18)
    k('L','Ч',-40,-36)
    k('DOQØ','ЛД',-18,-16)
    k('DOQØ','У',-18)
    k('DOQØ','Ч',-7)
    k('DOQØ','Я',-7)
    k('DOQØ','З',-6)
    k('B','У',-14)
    k('B','Ч',-8)
    k('B','ЛД',-6)
    k('C','Ч',-10)
    k('C','т',-10)
    k('Ь','T',-54,-48)
    k('Ь','Ъ',-34,-30)
    k('Ь','VWY',-44,-38)
    k('Ь','У',-50,-44)
    k('Ь','Ч',-40,-36)
    k('Ь','X',-24)
    k('Ь','Я',-12)
    k('Ь','З',-10)
    k('Ь','ЛД',-6)
    k('Ь',high,-54,-48)
    k('Ь',stops,-20)
    k('Б','TУY',-16)
    k('Б','X',-16)
    k('Б','AЛД',-10)
    k('Б','Ч',-10)
    k('Б',stops,-14)
    k('Þ','TVY',-24,-20)
    k('Þ','AÆ',-30,-26)
    k('Þ',stops,-44,-38)
    k('Σ',rounds+tips,-9)
    k('Σ','OCGQ',-10)
    k('Ψ','AÆ',-30,-26)
    k('Ψ',stops,-36,-32)
    k('Ψ',rounds,-9)
    k('Ω','TVY',-14)

    # Quotation marks that point, and low ones before a capital.
    k('»«','TY',-40,-34)
    k('»«','УЧV',-28,-24)
    k('»«','W',-14)
    k('»«','X',-14)
    k('TYV','«»',-36,-30)
    k('W','«»',-16)
    k('KX','«',-18)
    k(stops,'УЧ',-40,-34)
    k('-','УЧ',-22)
    k('-','т',-16)
    k('-','лд',-14)
    k('-','ЛД',-12)


def lookup(single, plain, chars, name):
    """The kern feature. `plain` is the table of all pairs. Letters with the same pairs form a class;
    what the clearance of accents asks for on top is in `single`, written ahead of the classes."""
    def classes(table, tag):
        found = {}
        for i, row in enumerate(table):
            if row.any():
                found.setdefault(row.tobytes(), []).append(i)
        return [(f'@{tag}{i}', cs) for i, cs in enumerate(found.values())]

    left, right = classes(plain, 'L'), classes(plain.T, 'R')
    lines = [f"{tag} = [{' '.join(name(chars[i]) for i in cs)}];" for tag, cs in left+right]
    lines += ['feature kern {', 'lookupflag IgnoreMarks;']
    lines += [f'pos {name(a)} {name(b)} {v};' for (a,b), v in sorted(single.items())]
    for l, first in left:
        for r, second in right:
            v = plain[first[0],second[0]]
            if v:
                lines.append(f'pos {l} {r} {v};')
    return lines+['} kern;']
