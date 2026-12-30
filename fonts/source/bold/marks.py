"""Stops, quotation, brackets and arithmetic."""
from drawing import put, p, box, shift, oval, space, art

def marks():
    # Keep the commas and quotes related. Measure the two dots of a colon
    # from the x-height and baseline, and keep time separators centred.
    # Keep stops firm while trimming oversized bulbs and blunt tails on
    # commas, quotes and colons, and giving ellipsis and double quotes air.
    stop_bounds=(62,-9,216,145)
    raised_bounds=(68,199,212,343)
    low,high=-208,206
    time_low,time_high=-119,293
    ell_w,ell_step=854,288
    dq_w,dq_step=484,216
    comma_curve=(
        (48,-154),(90,-94,116,-44,124,-6),
        (82,-2,58,26,58,72),
        (58,120,91,152,136,152),
        (188,152,218,113,218,54),
        (218,-18,179,-104,106,-178))
    quote_curve=(
        (48,464),(89,520,114,562,120,600),
        (80,604,56,632,56,674),
        (56,716,87,748,132,748),
        (182,748,212,710,212,652),
        (212,584,175,506,104,438))
    reflect_y=1186
    straight=((63,716),(193,716),(176,440),(80,440))

    stop=oval(*stop_bounds,.565)
    put('.',278,stop)
    put('…',ell_w,stop,shift(stop,ell_step),shift(stop,ell_step*2))
    raised=oval(*raised_bounds,.565)
    put('·',280,raised)
    put('•',428,oval(62,136,366,440))
    comma=p(*comma_curve)
    put(',',277,comma)
    put(':',280,shift(raised,0,low),shift(raised,0,high))
    put(';',280,comma,shift(raised,0,high))
    put('colon.time',280,shift(raised,0,time_low),shift(raised,0,time_high))
    right=p(*quote_curve)
    left=shift(right,270,reflect_y,-1,-1)
    put('’',268,right)
    put('‘',268,left)
    put('”',dq_w,right,shift(right,dq_step))
    put('“',dq_w,left,shift(left,dq_step))
    prime=p(*straight)
    put("'",256,prime)
    put('"',458,prime,shift(prime,202))
    put('!',308,p((79,716),(229,716),(209,236),(99,236)),shift(stop,15))
    put('?',520,p(
        (28,664),(82,706,160,728,250,728),
        (404,728,492,656,492,546),
        (492,470,445,414,376,360),
        (328,322,309,296,309,256),(309,234),(185,234),(185,262),
        (185,340,213,388,274,438),
        (324,479,346,502,346,536),(346,592,304,624,234,624),
        (174,624,116,603,67,565)),
        shift(stop,108))
    # Spanish openers hang from the height of the lowercase.
    for c,turned in ('?','¿'),('!','¡'):
        w,g=art[c]
        put(turned,w,shift(g,w,540,-1,-1))
    put('‚',277,comma)
    put('„',493,comma,shift(comma,216))
    wedge=p((38,270),(188,470),(316,470),(172,270),(316,70),(188,70))
    put('‹',348,wedge)
    put('«',560,wedge,shift(wedge,212))
    put('›',348,shift(wedge,348,0,-1,1))
    put('»',560,shift(wedge,348,0,-1,1),shift(wedge,560,0,-1,1))
    put('-',390,box(42,218,348,318))
    put('–',570,box(34,219,536,317))
    put('—',956,box(36,219,920,317))
    put('_',540,box(0,-209,540,-111))
    put('|',300,box(95,-196,205,773))
    slash=p((5,-130),(309,757),(425,757),(121,-130))
    put('/',430,slash)
    put('\\',430,shift(slash,430,0,-1,1))
    space('/',12,12)
    space('\\',12,12)
    paren=p((63,280),(63,470,123,648,240,776),
            (328,724),(240,590,191,446,191,280),
            (191,114,240,-30,328,-164),
            (240,-216),(123,-88,63,90,63,280))
    bracket=p((73,-194),(73,753),(330,753),(330,659),
              (195,659),(195,-100),(330,-100),(330,-194))
    brace=p(
        (24,327),(93,329,117,352,117,420),(117,566),
        (117,702,182,755,310,755),(376,755),
        (376,661),(344,661),(267,661,240,634,240,562),
        (240,424),(240,342,210,300,146,279),
        (210,258,240,216,240,134),(240,-4),
        (240,-76,267,-103,344,-103),(376,-103),
        (376,-197),(310,-197),(182,-197,117,-144,117,-8),
        (117,138),(117,206,93,229,24,231))
    for l,r,w,shape in [('(',')',364,paren),('[',']',364,bracket),('{','}',412,brace)]:
        shape=shift(shape,sx=1.03)
        w=round(1.03*w)
        put(l,w,shape)
        put(r,w,shift(shape,w,0,-1,1))

    bar=box(52,250,588,350)
    put('−',640,bar)
    put('+',640,bar,box(270,34,370,566))
    put('±',640,box(52,0,588,100),shift(bar,0,139),box(270,189,370,689))
    put('=',640,shift(bar,0,104),shift(bar,0,-104))
    put('÷',640,bar,oval(252,416,388,552),oval(252,48,388,184))
    cross=p((102,154),(466,518),(538,446),(174,82))
    put('×',640,cross,shift(cross,640,0,-1,1))
    less=p((52,349),(576,576),(576,465),
           (195,300),(576,135),(576,24),(52,251))
    put('<',640,less)
    put('>',640,shift(less,640,0,-1,1))
    put('^',632,p((39,294),(247,716),(385,716),(593,294),
                  (468,294),(316,604),(164,294)))
    put('~',640,p(
        (44,236),(58,347,120,409,208,409),
        (294,409,370,296,428,296),
        (464,296,486,327,504,399),(598,372),
        (582,257,520,195,434,195),(342,195,270,308,206,308),
        (170,308,152,275,136,209)))
    put('`',350,p((35,756),(185,756),(308,590),(200,590)))

