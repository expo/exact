"""Share pairs by the shape that faces the adjacent letter."""
from collections import defaultdict
from unicodedata import normalize
from clearance import guard
from drawing import encoding, glyphname
from diacritics import PLAIN, VIET


SIDES = {
    'Δ': 'AA', 'Λ': 'AA', 'Θ': 'OO', 'Ω': 'OO', 'Ψ': 'VV', 'Π': 'HH', 'Ξ': 'HH',
    'Σ': 'ZE', 'Γ': 'HF', 'Φ': 'OO', 'Г': 'HF', 'Я': 'JH', 'Ю': 'HO', 'Б': 'HB',
    'У': 'VY', 'Ж': 'XK', 'З': 'SB', 'Э': 'SO', 'Є': 'CC', 'И': 'HH', 'Ц': 'HH',
    'П': 'HH', 'Ш': 'HH', 'Щ': 'HH', 'Ч': 'YH', 'Ь': 'HB', 'Ъ': 'TB', 'Ы': 'HH',
    'Л': 'AH', 'Љ': 'AB', 'Њ': 'HB', 'Ћ': 'TH', 'Ђ': 'TH', 'Џ': 'HH', 'Ґ': 'HF',
    'Ғ': 'HF', 'Җ': 'XK', 'Қ': 'KK', 'Ң': 'HH', 'Ұ': 'YY', 'Ҳ': 'XX', 'Ҷ': 'YH',
    'Һ': 'HH', 'Ө': 'OO', 'Д': 'AH', 'Ә': 'OO', 'Ү': 'YY', 'н': 'nn', 'м': 'mm',
    'п': 'nn', 'в': 'no', 'ж': 'xk', 'к': 'nk', 'и': 'nn', 'ц': 'nn', 'ш': 'nn',
    'щ': 'nn', 'ч': 'vn', 'ь': 'no', 'ъ': 'vo', 'ы': 'nn', 'л': 'nn', 'я': 'on',
    'з': 'so', 'э': 'so', 'є': 'cc', 'ю': 'no', 'љ': 'no', 'њ': 'no', 'ћ': 'hn',
    'ђ': 'hj', 'џ': 'nn', 'ґ': 'nr', 'г': 'nr', 'ф': 'oo', 'б': 'bo', 'д': 'nn',
    'т': 'vv', 'ғ': 'nr', 'җ': 'xk', 'қ': 'nk', 'ң': 'nn', 'ү': 'vv', 'ұ': 'vv',
    'ҳ': 'xx', 'ҷ': 'vn', 'ө': 'oo', 'ә': 'oo', 'α': 'oa', 'ε': 'oc', 'δ': 'bo',
    'η': 'nn', 'θ': 'bo', 'ι': 'it', 'κ': 'nk', 'ν': 'vv', 'π': 'vt', 'ρ': 'oo',
    'ς': 'oc', 'σ': 'ov', 'τ': 'vt', 'υ': 'uo', 'φ': 'oo', 'χ': 'xx', 'ω': 'oo',
    'λ': 'lx', 'β': 'bo', 'γ': 'vv', 'ζ': 'ls', 'ξ': 'ls', 'ψ': 'un', 'μ': 'uu',
    'Ɓ': 'TB', 'Ɔ': 'SO', 'Ɖ': 'ÐÐ', 'Ɗ': 'TO', 'Ɛ': 'OS', 'Ƒ': 'JF', 'ƒ': 'jf',
    'Ɣ': 'VV', 'Ƙ': 'TK', 'ƙ': 'kk', 'Ʋ': 'UO', 'Ƴ': 'YY', 'ƴ': 'yv', 'ɓ': 'bb',
    'ɔ': 'so', 'ɖ': 'dd', 'ɗ': 'dd', 'ɛ': 'oc', 'ɣ': 'vv', 'ʋ': 'uo', 'ŉ': '’n',
    'Ά': 'IA', 'Έ': 'IE', 'Ή': 'IH', 'Ί': 'II', 'Ό': 'IO', 'Ύ': 'IY', 'Ώ': 'IO',
}

# Keep the plain exit side but allow space under an overhanging T.
ENTRY = {
    'ǎ': 'â', 'ǐ': 'î', 'ǒ': 'ô', 'ǔ': 'û', 'ǹ': 'ń', 'ḿ': 'ń',
    'ả': 'á', 'ẻ': 'é', 'ẽ': 'ê', 'ỉ': 'î', 'ỏ': 'ó', 'ủ': 'ú', 'ỷ': 'ý', 'ỹ': 'ŷ',
    'ά': 'ó', 'έ': 'ó', 'ή': 'ń', 'ί': 'í', 'ϊ': 'ï', 'ΐ': 'ï',
    'ό': 'ó', 'ϋ': 'ü', 'ΰ': 'ü', 'ύ': 'ú', 'ώ': 'ó', 'й': 'ń', 'ӣ': 'ń',
    'ǖ': 'ü', 'ǘ': 'ü', 'ǚ': 'ü', 'ǜ': 'ü', 'ừ': 'ù', 'ờ': 'ò',
}


def adjustments(d):
    """Needs the finished composites, since the tones are measured too."""
    pairs = {}
    v = d.v

    def k(left, right, value):
        for a in left:
            for b in right:
                pairs[a, b] = value

    k('А', 'ЧҶ', v(-57, -65))
    k('А', 'Ъ', -51)
    k('А', 'ЛДЉ', 14)
    k('А', 'УЎӮ', -32)
    k('Р', 'ЛДЉ', v(-49, -58))
    k('Р', 'длљ', -18)
    k('ОФЮӨ', 'ЛДЉ', -21)
    k('ОФЮӨ', 'УЎӮ', -23)
    k('ХЖКҖҚҲ', 'ФОӨ', -24)
    k('ХЖКҚҲ', 'уүұ', -24)
    k('УЎӮ', 'А', v(-102, -114))
    k('УЎӮ', 'ЛДЉ', v(-72, -84))
    k('УЎӮ', 'Я', -36)
    k('УЎӮ', 'ОФСЄӨ', -31)
    k('УЎӮ', 'оесяэєаө', v(-69, -77))
    k('УЎӮ', 'лдљ', -79)
    k('УЎӮ', 'б', -16)
    k('УЎӮ', '.,…', v(-104, -116))
    k('ТГҐҒ', 'ЛДЉ', -48)
    k('ТГҐҒ', 'Я', -31)
    k('ТГҐҒ', 'ЗЭ', -16)
    k('ТГҐҒ', 'длљ', -58)
    k('ТГҐҒ', 'я', -58)
    k('ТГҐҒ', 'чҷ', -22)
    k('ТГҐҒ', 'б', -11)
    k('ГҐҒ', 'А', v(-90, -96))
    k('ГҐҒ', 'ОФСӨ', -25)
    k('ГҐҒ', 'аоесзэяєө', v(-85, -89))
    k('ГҐҒ', 'мнпижквушщ', -41)
    k('ГҐҒ', '.,…', -95)
    k('ГҐҒ', '-–—', -56)
    k('ЬЪЉЊ', 'УЎӮ', -41)
    k('ЬЪЉЊ', 'ТЪ', -39)
    k('ЬЪЉЊ', 'ХҮҰ', -21)
    k('ЬЪЉЊ', 'А', -12)
    k('ЬЪЉЊ', 'ЧҶ', -31)
    k('ЬЪЉЊ', 'уүұ', -18)
    k('кжқҗ', 'а', -10)
    k('кжқҗ', 'б', -8)
    k('кж', 'соеєө', -21)
    k('бовьзюө', 'лљ', -12)
    k('ьъљњ', 'уўӯүұ', -26)
    k('ьъљњ', 'чҷ', -20)
    k('ьъљњ', 'ъ', -13)
    k('уўӯ', 'лљ', -29)
    k('уўӯ', 'я', -21)
    k('уўӯ', 'з', -12)
    k('уўӯ', 'б', -6)
    k('цщ', 'уўӯ', 12)
    k('ЖКХЌжкхќҖҚ', 'я', 7)
    k('ДЦЩҖҚҢҲҶ', 'ј', v(111, 137))
    k('ДЦЩҖҚҢҲҶ', 'Ј', 61)
    k('ДЦЩҖҚҢҲҶ', 'уўӯ', v(23, 43))
    k('җқңҳҷ', 'ј', v(86, 106))
    k('җқңҳҷ', 'уўӯ', v(14, 31))
    if not d.italic:
        k('бовьзюө', 'д', -13)
        k('аовзюө', 'т', -19)
        k('ьъљњ', 'т', -35)
        k('гтғ', 'а', -19)
        k('гтғ', 'оеєө', -28)
        k('гтғ', 'я', -26)
        k('гтғ', 'лдљ', -40)
        k('т', '.,…', -42)
        k('гғ', '.,…', -56)
        k('гтғ', '-–—', -24)
        k('гтғ', 'ухў', 13)
        k('д', 'уўӯ', 15)
        k('уўӯ', 'д', -29)
        k('дцщ', 'ј', v(87, 110))
    else:
        k('г', 'оасеө', -8)
        k('уўӯ', 'д', -15)
        k('т', 'жляљҗ', 15)

    k('ΑΛΔ', 'γνπτυχ', -20)
    k('ΑΛΔ', 'Ψ', -67)
    k('ΤΥΓ', 'πυγ', -19)
    k('ΤΥΓ', 'ρ', -52)
    k('ΤΥΓ', 'χ', -28)
    k('ΚΧ', 'υπγ', -25)
    k('Γ', 'ΑΔΛ', -82)
    k('Γ', 'αοωεσςφ', -68)
    k('Γ', '.,…', -91)
    k('Ρ', 'ΑΔΛ', -54)
    k('Ψ', 'ΑΔΛ', -69)
    k('Ψ', 'αοω', -25)
    k('σ', 'αοωε', -9)
    k('νγ', 'ραοω', -17)
    k('ν', '.,…', -38)
    k('χ', 'αοε', -18)
    k('α', 'γπν', -8)
    k('ορω', 'γχπ', -12)
    k('ρ', 'ντ', -14)
    k('τ', 'οαω', -18)
    k('λ', 'οαυ', -13)
    k('κ', 'οεω', -23)
    k('ΤΥΓ', 'ϊΐ', 32)

    k('fſ', 'ǐỉ', 37)
    k('fſ', 'ǜǖǘǚ', 9)
    k('TVWY', 'ǐỉ', 23)
    k('TVY', 'ấầẩẫắằẳẵếềểễốồổỗ', -7)
    k('Ƴ', 'aoeɔɛ', -45)
    k('ƁƊƘ', 'ɔ', -8)
    k('ɛɔ', 'ƴɣ', -15)
    k('ɗ', 'aceodgqɖɛɔsunmrpvyzŋáàéèóòúù', v(-52, -72))
    if d.italic:
        k('ƴ', 'aceodgqɖɛɔ', v(-32, -52))
    k('ɗ', 'ƁƊƘƔBDEFHIJKLMNPRXbhkǏǸḾẸẺẼẾỀỂỄỆỈỊ', v(34, 62))
    k('ɗ', 'UVWYlïƯƲƳǓǕǗǙǛỤỦỨỪỬỮỰỴỶỸ', 47)
    k('ɗ', 'ầềồ', 70)
    k('ɖ', 'jyƴỵỷỹ', 67)
    k('ỵɖ', 'jƑƒ', 128)
    k('ịỊ', 'jƑƒ', 51)
    k('Q', 'Ƒ', 184)
    k('gq', 'Ƒ', 98)
    k('ơớờởỡợưứừửữự', 'vwxyƴɣỵỷỹ', 24)
    k('₱', '4', -42)
    k('₸', '046', -14)
    k('₡₵', '4', -22)
    k('₲', '1', -13)
    k('₾', '7', -20)
    d.f.pairs.update(pairs)
    kern = expanded(d, d.f.pairs)
    d.f.pairs.update(guard(kern, d.original, VIET, v(46, 44)))


def sides(d, c):
    if c in d.original:
        return c, c
    if c in PLAIN.values():
        b = next(k for k, val in PLAIN.items() if val == c)
        return b, b
    normalized = normalize('NFD', c)
    b = normalized[0]
    if c in d.same and d.same[c] in d.original:
        b = d.same[c]
    if d.italic:
        b = {'г': 's', 'д': 'q', 'ш': 'u', 'щ': 'u', 'ц': 'u'}.get(b, b)
    b = d.same.get(b, b)
    left, right = SIDES.get(c, SIDES.get(b, b + b))
    if b in 'aeou' and len(normalized) > 1:
        plain = normalize('NFC', b + ''.join(k for k in normalized[1:] if k not in '\u031b\u0323'))
        if plain in d.original:
            left = plain
        elif len(normalized) > 2:
            left = normalize('NFC', b + normalized[1])
    return ENTRY.get(c, left), right


def expanded(d, pairs):
    starts, ends = defaultdict(list), defaultdict(list)
    for c in [*map(chr, encoding), *PLAIN.values()]:
        a, b = sides(d, c)
        if c != a:
            starts[a].append(c)
        if c != b:
            ends[b].append(c)
    kern = {}
    for (a, b), n in pairs.items():
        for l in [a, *ends[a]]:
            for r in [b, *starts[b]]:
                kern[l, r] = n
    kern.update(pairs)
    return kern


def group(rows):
    groups = defaultdict(list)
    for c in sorted(rows):
        groups[tuple(sorted(rows[c].items()))].append(c)
    return list(groups.values())


def classes(d, pairs):
    # A class can share a row only when every exception also agrees.
    rows, cols = defaultdict(dict), defaultdict(dict)
    for (a, b), n in expanded(d, pairs).items():
        if n:
            rows[a][b] = cols[b][a] = n
    left, right = group(rows), group(cols)
    lines = ['lookup textPairs {', 'lookupflag IgnoreMarks;']
    for side, groups in [('L', left), ('R', right)]:
        for i, members in enumerate(groups):
            names = ' '.join(map(glyphname, members))
            lines.append(f'@{side}{i} = [{names}];')
    for i, l in enumerate(left):
        for j, r in enumerate(right):
            n = rows[l[0]].get(r[0])
            if n:
                lines.append(f'pos @L{i} @R{j} {n};')
    lines.append('} textPairs;')
    return lines
