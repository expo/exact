"""Punctuation. Dots stay round and sit where the slope puts them. A closing form is its opening
one given a half turn, as in the upright."""
from draw import shape as p, join, shift, flip
from .slope import narrow, still, turn


def round_dots(path):
    """Set every dot of the path upright again, so that the slope only moves it."""
    parts = []
    for c in path.contours:
        x0, y0, x1, y1 = c.bounds
        dot = c.bounds[2]-x0 < 260 and abs((x1-x0)-(y1-y0)) < 16 and len(list(c.segments)) == 6
        parts.append(still(c, (y0+y1)/2) if dot else c)
    return join(*parts)


def regular(f):
    f['('] = 275, p(59,280,(59,461,106,629,195,770),(263,770),(177,614,133,455,133,280),
        (133,105,171,-54,257,-210),(196,-210),(106,-69,59,99,59,280))
    f['{'] = 314, p(26,251,(26,309),(96,313,123,348,123,427),(123,578),(123,704,167,749,283,749),
        (283,695),(217,695,192,669,192,580),(192,430),(192,338,163,297,99,280),(163,263,192,222,192,130),
        (192,-20),(192,-109,217,-135,283,-135),(283,-189),(167,-189,123,-144,123,-18),(123,133),
        (123,212,96,247,26,251))
    f['/'] = 333, p(12,-126,(255,760),(320,760),(77,-126))
    f['\\'] = 333, p(14,760,(73,760),(321,-126),(262,-126))
    f['^'] = 448, p(32,297,(188,716),(256,716),(416,297),(349,297),(221,630),(101,297))
    f['`'] = 319, p(175,615,(55,760),(140,760),(232,615))


def strong(f):
    f['('] = 306, p(43,280,(43,466,94,634,186,776),(300,776),(214,622,167,460,167,280),
        (167,100,207,-62,293,-216),(188,-216),(94,-74,43,94,43,280))
    f['{'] = 346, p(20,232,(20,328),(82,332,108,360,108,428),(108,572),(108,703,160,753,308,753),
        (308,664),(248,664,226,643,226,570),(226,429),(226,343,195,299,131,280),(195,261,226,217,226,131),
        (226,-10),(226,-83,248,-104,308,-104),(308,-193),(160,-193,108,-143,108,-12),(108,132),
        (108,200,82,228,20,232))
    f['/'] = 356, p(8,-126,(234,760),(348,760),(122,-126))
    f['\\'] = 356, p(10,760,(116,760),(348,-126),(242,-126))
    f['^'] = 482, p(25,297,(177,716),(303,716),(457,297),(342,297),(241,583),(151,297))
    f['`'] = 340, p(165,618,(45,772),(183,772),(254,618))


def marks(f, u, bold):
    # The lean pulls the head of the comma out of round.
    comma = turn(u[','][1], 7, 0)
    f[','] = u[','][0], comma
    for c in '.:!…·•\u0387':
        f[c] = u[c][0], round_dots(u[c][1])
    if not bold:
        # Half a unit aside its points round to a true circle.
        f['·'] = f['\u0387'] = f['·'][0], shift(f['·'][1], .5)
    low, high = [still(c, sum(c.bounds[1::2])/2) for c in u[':'][1].contours]
    f[';'] = u[';'][0], join(comma, high)
    f['\u037e'] = f[';']
    f['colon.time'] = f[':'][0], round_dots(u['colon.time'][1])
    w, body = u['?']
    dot, hook = [c for c in body.contours if c.bounds[3] < 150], [c for c in body.contours if c.bounds[3] > 150]
    f['?'] = w-6, join(round_dots(dot[0]), turn(narrow(hook[0], (200,274,6)), 9, 5))
    rise, middle, apart = (589, 1129, 186) if bold else (624, 1190, 164)
    f['’'] = u['’'][0], shift(comma, 0, rise)
    f['‘'] = u['‘'][0], flip(f['’'][1], u['’'][0], middle)
    f['‚'] = f[',']
    for twin, one in ('”','’'), ('“','‘'), ('„',','):
        f[twin] = u[twin][0], join(f[one][1], shift(f[one][1], apart))
    for c in '\'"-–—_|':
        f[c] = u[c]
    (strong if bold else regular)(f)
    span = (170,280,5) if bold else (134,247,5)
    f['['] = u['['][0]-5, narrow(u['['][1], span)
    for shut, open_, w in (')','(',0), (']','[',0), ('}','{',0):
        w, body = f[open_]
        f[shut] = w, flip(body, w, 560 if open_ != '[' else 559)
    for c in '!?':
        turned = {'!': '¡', '?': '¿'}[c]
        w, body = f[c]
        f[turned] = w, flip(body, w, 547 if bold else 536)
    for c in '‹›«»':
        f[c] = u[c]
