"""Kerning of the Greek and Cyrillic letters. Most take the pairs of the Latin letter that they are
shaped like, and only letters of one script are kerned with each other."""
from european import give_room


def table(text):
    return {c: like for like, letters in (row.split(':') for row in text.split()) for c in letters}


# The Latin letter that the left and the right side of each resembles. A dot stands for none.
HEADS = table('''
    A:АΑΛΔ J:ДЛЉЈ T:ГҐТЪЂЋΤ H:БВЕЖИКМНПРЦШЩЫЬЮЊЏІЇΒΓΕΗΙΚΜΝΠΡΆΈΉΊΌΎΏ O:ОСФЄΘΟΦ S:ЗЭЅ U:ЧΨ X:ХΧ Y:УΥ .:ЯΞΣΩ Z:Ζ
    a:аα o:оебсфєδθοσςφω n:вгґикмнпрцшщыьюњџіїηικμβπρυψ .:гтъдзэѕлљжчяζξλτε h:ђћ x:хχ y:уγ v:ν j:ј''')
TAILS = table('''
    A:АΑΛΔ T:ГҐТΓΤ H:ДИЛМНПЦЧШЩЫЯЏІЇЂЋΗΙΜΝΠ O:ОФЭЮΘΟΦ B:ВЗБЪЬЉЊΒ E:ЕΕΞΣ C:СЄ K:ЖКΚ X:ХΧ P:РΡ Y:УΥ J:Ј S:Ѕ U:Ψ .:Ω Z:Ζ
    o:бвоъьэюфљњрδθοσρφωβυψε a:аα e:е c:сєς k:жкκ n:дилмнпцчшщыяџђћімηιμπτλ r:гґт x:хχ y:уγ v:ν z:зζξ s:ѕ j:ј''')

# (first, second, value) where no Latin pair is like them.
MORE = [
    ('ТГҐЃΤΓ', 'длљ', -84), ('ТГҐЃ', 'ДЛЉ', -44), ('ТГҐЃΤΓ', 'чъ', -60), ('УЎ', 'длљ', -52),
    ('ЪЬЉЊ', 'ТЧЪУЎЋЂ', -58), ('БВЗ', 'ЧЪТ', -14), ('ъьљњ', 'тъчуў', -26), ('ъьљњ', 'х', -14),
    ('гґѓт', 'длљ', -26), ('гґѓт', 'оесєфбаё', -14), ('гґѓ', '.,…', -58), ('т', '.,…', -44),
    ('оебэюё', 'длљя', -8), ('уў', 'длљ', -20), ('жкќ', 'тъч', -8), ('бръь', 'жх', -10),
    ('Θ', 'ΛΔ', -20), ('ΛΔ', 'ΤΥΨ', -90), ('ΤΥ', 'ΛΔ', -90), ('Σ', 'ΟΘΦ', -14), ('τγνχ', 'οσαδςφω', -12),
    ('τ', '.,…', -30), ('ЖК', 'ДЛ', 34), ('υ', 'χ', 14), ('жк', 'д', 26), ('т', 'у', 14), ('σς', 'τ', 24),
    ('ΥΎ', 'δ', -56), ('ΑΆΛΔ', 'ν', -54)]


def script(c):
    n = ord(c) if len(c) == 1 else 0
    if 0x400 <= n < 0x530:
        return 'Cyrillic'
    if 0x384 <= n < 0x3D0:
        return 'Greek'
    return 'Latin' if c.isalpha() else None


def kern_scripts(k, art, italic=False):
    for a, b in list(k):
        if {script(a), script(b)} - {None} in ({'Latin', 'Cyrillic'}, {'Latin', 'Greek'}, {'Cyrillic', 'Greek'}):
            del k[a, b]
    for first, second, value in MORE:
        for a in first:
            for b in second:
                k[a, b] = value
    if italic:     # д has a flag at the top
        for a in 'ТГҐЃ':
            k[a, 'д'] = -36
    else:          # and a foot that fits under a bar
        for a in 'ГҐЃ':
            k[a, 'д'] = -108
    for each in 'Cyrillic', 'Greek':
        near = {c: g for c, g in art.items() if len(c) == 1 and c not in ' \u00a0' and script(c) in (each, None)}
        give_room(k, near, {c for c in near if script(c) == each}, 34)
    # The left foot of these comes near the letter before it.
    foot = {c: g for c, g in art.items() if len(c) == 1 and script(c) in ('Cyrillic', 'Greek')}
    give_room(k, foot, set('лљλ'), 50)
