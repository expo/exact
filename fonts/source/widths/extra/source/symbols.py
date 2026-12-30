"""The signs Extra has beyond the first set: quotes, money, ordinals, and marks that stand alone."""
from pen import A, C, H, V, box, mirror, shift, turn
from glyphs import CAP, CL, CS, comma
from shared import raw, scaled


def add(G, M):
    for c, b in ("¡", "!"), ("¿", "?"):              # their dots stand at the x-height
        w, cs = G[b]; G[c] = w, [turn(k, w / 2, 261) for k in cs]
    low = comma(100, 52); G["‚"] = 200, [low]; G["„"] = 362, [low, shift(low, 162)]
    angle = [(32, 262), (136, 456), (232, 456), (128, 262), (232, 68), (136, 68)]
    G["‹"] = 264, [angle]; G["«"] = 412, [angle, shift(angle, 148)]
    G["›"] = 264, [mirror(angle, 132)]; G["»"] = 412, [mirror(k, 206) for k in G["«"][1]]
    G["±"] = 440, [shift(G["+"][1][0], 0, 56), box(40, 0, 400, 84)]
    for c, m, w, x in ("¨", "dieresis", 334, 167), ("´", "acute", 240, 91), ("¸", "cedilla", 254, 110), ("ˆ", "circumflex", 332, 166), ("˚", "ring", 242, 121), ("˜", "tilde", 340, 170), ("΄", "tonos", 198, 92), ("΅", "dialytikatonos", 424, 220):
        G[c] = w, [shift(k, x) for k in M[m]]

    small = lambda b, k, x, y: [scaled(s, k, dx=x, dy=y) for s in raw(G, b)[1]]
    G["ª"] = 280, small("a", .65, 5, 379)
    G["º"] = 298, small("o", .65, 4.5, 379)
    G["®"] = 720, G["©"][1][:2] + small("R", .54, 211, 165)
    G["™"] = 548, small("T", .48, 14, 372) + small("M", .48, 216, 372)
    _, cs = raw(G, "N"); G["№"] = 792, cs + small("o", .60, 520, 282) + [box(538, 150, 768, 224)]
    _, cs = raw(G, "P"); G["₽"] = 506, [shift(k, 24) for k in cs + [box(CL - 58, 225, CS - 20, 307), box(CL - 58, 84, 298, 156)]]
    # A narrower spine than a reflected S leaves light between the bars.
    spine = [(68, 592), (68, 688), A(262, 728, None, 0, .5, .5), H(456, 552, .57, .57),
             C(456, 445, 366, 378, 270, 308), C(195, 253, 148, 207, 148, 160),
             V(246, 70, .57, .57), A(438, 144, 0, None, .5, .5), (438, 44),
             A(220, -12, None, 180, .5, .5), H(38, 176, .57, .57),
             C(38, 284, 126, 350, 222, 420), C(298, 475, 346, 520, 346, 562),
             V(246, 646, .57, .57), A(68, 592, 180, None, .5, .5)]
    G["₴"] = 532, [spine, box(14, 410, 482, 462), box(14, 254, 482, 306)]
