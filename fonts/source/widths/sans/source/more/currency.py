"""Currency signs. Those made from a letter keep its shape. Bars are as light as those of € and ¥,
and the guarani and cedi have a full stroke."""
from draw import flip, hollow, shape as p, shift
from .small import echo
from .frame import box, oval

LETTERS = '¢¤₡₦₩₪₫₱₲₵₸₹₺₾₿'

SHEQEL = (
    (604, p(63,0,(63,716),(236,716),(350,716,405,642,405,502),(405,226),(331,226),(331,498),
            (331,604,298,654,228,654),(137,654),(137,0))),
    (648, p(51,0,(51,716),(258,716),(386,716,447,638,447,494),(447,226),(343,226),(343,490),
            (343,586,310,626,238,626),(157,626),(157,0))))
# N with room for two bars: its stems are lighter, and the Bold is wider.
NAIRA = (
    (590, p(74,0,(74,716),(162,716),(442,136),(442,716),(516,716),(516,0),(432,0),(148,590),(148,0)),
     p(74,0,(74,716),(158,716),(442,150),(442,716),(516,716),(516,0),(434,0),(148,576),(148,0))),
    (652, p(68,0,(68,716),(194,716),(478,214),(478,716),(584,716),(584,0),(460,0),(174,506),(174,0)),
     p(68,0,(68,716),(190,716),(478,226),(478,716),(584,716),(584,0),(464,0),(174,492),(174,0))))
RUPEE = (
    (462, p(38,716,(190,716),(322,716,388,640,388,522),(388,404,316,326,198,318),(416,0),(322,0),(84,330),
            (84,384),(168,384),(258,384,310,434,310,522),(310,608,262,656,186,656),(38,656))),
    (504, p(28,716,(206,716),(354,716,432,638,432,512),(432,392,362,310,240,298),(464,0),(312,0),(66,316),
            (66,398),(182,398),(268,398,310,440,310,512),(310,588,266,626,194,626),(28,626))))
LIRA = (
    (500, p(150,0,(150,716),(228,716),(228,62),(340,68,398,162,398,318),(474,318),(474,108,382,0,210,0))),
    (546, p(132,0,(132,716),(258,716),(258,92),(350,102,398,184,398,306),(518,306),(518,108,408,0,218,0))))
LARI = (
    (510, p(44,0,(44,62),(158,62),(84,110,43,196,43,302),(43,468,130,580,255,580),(380,580,467,468,467,302),
            (390,302),(390,426,338,518,255,518),(172,518,120,426,120,302),(120,150,188,62,292,62),(466,62),(466,0))),
    (546, p(34,0,(34,96),(130,96),(66,142,30,218,30,312),(30,482,128,592,272,592),(416,592,514,482,514,302),
            (390,302),(390,422,344,494,272,494),(200,494,154,422,154,312),(154,176,216,96,312,96),(506,96),(506,0))))


def peso(m):
    """A deeper bowl keeps the three spaces around the bars open."""
    a, b, r = m.pick((96,174,500), (94,210,546))
    x, y, bar = m.pick(274,296), 451, m.pick(62,84)
    end, t = r-m.pick(80,116), m.pick(43,51)
    outside = p(a,0,(a,716),(x,716),(r-78,716,r,619,r,y),
                (r,283,r-78,186,x,186),(b,186),(b,0))
    inside = p(b,186+bar,(x-12,186+bar),(end-52,186+bar,end,326,end,y),
               (end,576,end-52,716-bar,x-12,716-bar),(b,716-bar))
    bars = [box(26,level-t/2,r+70,level+t/2) for level in (y-69,y+69)]
    m.add('₱', r+110, hollow(outside, inside), *bars)


def currency(m):
    pick, up, width = m.pick, m.up, m.width
    line = pick(52,76)      # the weight of a bar

    def ticks(c, base, xs, wide, extra=0):
        """Short strokes above and below the letter."""
        body = up(base)
        _, low, _, high = body.bounds
        out, over = pick(72,74), pick(24,32)
        m.add(c, width(base)+extra, body, *(box(x-wide/2, y0, x+wide/2, y1) for x in xs
                                      for y0, y1 in ((high-over,high+out), (low-out,low+over))))

    ticks('¢', 'c', [pick(240,262,234,258)], pick(56,86))
    ticks('₿', 'B', pick((178,298), (180,322), (174,290), (176,312)), pick(52,78), extra=14)
    for c, base, x in (('₵','C',pick(268,284,264,280)), ('₲','G',pick(321,329,316,324))):
        t = pick(50,68)
        m.add(c, width(base), up(base), box(x-t/2,-80,x+t/2,796))

    # Lighten W under the bars as well as N. The tips have their own space
    # before a figure, including in the italics.
    w, *letters = pick(*NAIRA)
    t = pick(46,55)
    m.add('₦', w+24, shift(letters[m.lean], 10), *(box(22,y-t/2,w-2,y+t/2) for y in (274,442)))
    _, body = echo(m, 'W', (0, .78), 1.02, 1)
    left, _, right, _ = body.bounds
    end = right-left+40
    m.add('₩', end+42, shift(body,34-left), *(box(28,y-t/2,end,y+t/2) for y in (274,442)))
    peso(m)

    # Two strokes lean through the round of the colon, more than the slope of an italic.
    lean, thin = pick(64,62), pick(50,64)
    m.add('₡', width('C'), up('C'), *(
        p(x-lean-thin/2,-78,(x+lean-thin/2,794),(x+lean+thin/2,794),(x-lean+thin/2,-78))
        for x in pick((258,372), (264,402), (236,368), (250,386))))

    # The dong is a small đ on a line.
    left, _, right, _ = up('đ').bounds
    m.add('₫', width('đ'), up('đ'), box(left+pick(18,16), -138-line/2, right-pick(42,44), -138+line/2))

    left, _, right, _ = up('T').bounds
    stem, bar, low = pick((193,271,189,267), (185,314,181,310))[2*m.lean:][:2], pick(58,82), pick(506,466)
    m.add('₸', width('T'), box(left, 716-bar, right, 716),
          p(stem[0],0,(stem[0],low),(left,low),(left,low+bar),(right,low+bar),(right,low),(stem[1],low),(stem[1],0)))

    w, body = pick(*SHEQEL)
    m.add('₪', w, body, flip(body, w, 716))
    w, body = pick(*RUPEE)
    m.add('₹', w, body, box(pick(38,28), pick(656,626), pick(436,474), 716),
          box(pick(38,28), pick(496,474), pick(436,474), pick(548,550)))
    w, body = pick(*LIRA)
    rise, thick, end = pick(112,120), pick(54,76), pick(338,380)
    m.add('₺', w, body, *(p(pick(34,22),y,(pick(34,22),y+thick),(end,y+rise+thick),(end,y+rise))
                          for y in pick((432,286), (438,276))))
    w, body = pick(*LARI)
    # The arch opens out on both sides of the posts.
    post, span = pick((48,70), (58,77))
    w *= 1.10
    m.add('₾', w, body.transform(1.10,0,0,1,0,0),
          *(box(x-post/2,342,x+post/2,716) for x in (w/2-span,w/2+span)))

    # ¤ is a ring with a ray at each corner.
    x, y, size, t = width('−')/2, 346, pick(140,154), pick(56,82)
    ring = hollow(oval(x-size, y-size, x+size, y+size), oval(x-size+t, y-size+t, x+size-t, y+size-t))
    near, far, half = size*.64, size*.71+pick(58,56), t*.5*.7071
    rays = [p(x+a*(near-half),y+b*(near+half),(x+a*(far-half),y+b*(far+half)),(x+a*(far+half),y+b*(far-half)),
              (x+a*(near+half),y+b*(near-half))) for a in (-1,1) for b in (-1,1)]
    m.add('¤', width('−'), ring, *rays)
