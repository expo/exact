"""Cyrillic. Keep the sloped cuts of n on the open lowercase stems."""
from draw import cut, descend, join, mirror, move, outline, poly, rect, turn
from parts import bowl
from greek import phi


def soft_bowl(x, peak, right, h, side, bar):
    d = round(h * .52)
    c = right - side
    return outline(f"""
        M{x} 0 L{x} {h} L{peak} {h}
        C{peak+.6*(right-peak)} {h} {right} {h-.2*h} {right} {d}
        C{right} {d*.42} {peak+.6*(right-peak)} 0 {peak-6} 0 Z
        M{x+1} {bar} L{peak-6} {bar}
        C{peak+.6*(c-peak)} {bar} {c} {d-.58*(d-bar)} {c} {d}
        C{c} {d+.58*(h-bar-d)} {peak+.6*(c-peak)} {h-bar} {peak} {h-bar}
        L{x+1} {h-bar} Z""")


def stems(g, cap):
    w = g.w
    h, s, t = (722, g.cap, w(81, 109)) if cap else (g.x, g.stem, g.bar)
    z = 0 if cap else w(5, 6)
    depth = -159 if cap else -145

    def key(letter):
        return letter if cap else letter.lower()

    def post(x, width):
        return poly(x, 0, x, h-z, x+width, h+z, x+width, 0)

    a, d = (w(102, 80), w(553, 569)) if cap else (w(111, 90), w(533, 553))
    if not cap:
        g['г'] = join(rect(a, 0, a+s, h), rect(a, h-t, d, h))
        g['п'] = poly(w(75, 57), 0, w(75, 57), h,
                      w(527, 543), h, w(527, 543), 0, w(433, 403), 0,
                      w(433, 403), h-t, w(169, 197), h-t, w(169, 197), 0)
        g['т'] = join(rect(300-s/2, 0, 300+s/2, h), rect(w(46, 29), h-t, w(554, 571), h))
        g['н'] = join(post(w(75, 57), s), post(w(433, 403), s),
                      rect(137, w(238, 222), 460, w(238, 222)+t))
        g['и'] = outline(w("""
            M73 0 L73 543 L161 553 L161 137 L420 548 L527 548
            L527 0 L439 0 L439 411 L180 0 Z""", """
            M55 0 L55 546 L180 558 L180 177 L400 552 L545 552
            L545 0 L420 0 L420 375 L200 0 Z"""))
        g['м'] = outline(w("""
            M30 0 L55 548 L151 548 L300 277 L449 548 L545 548 L570 0
            L486 0 L473 413 L332 147 L268 147 L127 413 L114 0 Z""", """
            M15 0 L36 552 L174 552 L300 294 L426 552 L564 552 L585 0
            L464 0 L457 366 L347 128 L253 128 L143 366 L136 0 Z"""))

    g[key('Ґ')] = join(g[key('Г')], rect(d-s, h-t, d, h+136))
    g[key('Ғ')] = join(g[key('Г')], rect(max(4, a-86), h*.49-t/2, d-95, h*.49+t/2))
    # The last diagonal itself runs on under the line, as deep as in Ц.
    for tailed, plain in zip('ҚҲ', 'КХ'):
        g[key(tailed)] = descend(g[key(plain)], depth)

    def step(letter):
        """An upright gets the foot of Ц, which steps out to the right."""
        x, bar = w(576, 584), w(74, 99)
        return join(move(letter, -w(8, 14), 0), rect(x-w(110, 140), 0, x, bar),
                    rect(x-w(81, 106), depth, x, bar))

    g[key('Ң')] = step(g[key('Н')])
    # Leave about the same white between the three uprights as in m.
    for letter in 'ШЩЦЏ':
        three, tail = letter in 'ШЩ', letter in 'ЩЦ'
        a = w(34, 23) if three else w(67, 46)
        d = w(527, 534) if tail else 600-a
        stem = w(86, 114) if three else s
        bar = w(74, 99) if three else t
        if tail:
            a -= 9
        parts = [post(a, stem), post(d-stem, stem), rect(a, 0, d, bar)]
        if three:
            parts.append(post((d+a-stem)/2, stem))
        if tail:
            x = w(576, 584)
            parts.append(rect(x-w(81, 106), depth, x, bar))
        elif letter == 'Џ':
            parts.append(rect(300-stem/2, depth, 300+stem/2, bar))
        g[key(letter)] = join(*parts)

    a, b = w(59, 39), w(528, 548)
    c = b-s
    y, mid = (238, 482) if cap else (161, 359)
    x = w(262, 277)
    g[key('Ч')] = outline(f"""
        M{a} {h-z} L{a+s} {h+z} L{a+s} {mid}
        C{a+s} {mid-.62*(mid-y-t)} {x-70} {y+t} {x} {y+t}
        C{x+71} {y+t} {c-36} {y+t+22} {c} {y+t+52}
        L{c} {h-z} L{b} {h+z} L{b} 0 L{c} 0 L{c} {y+52}
        C{c-45} {y+22} {x+47} {y} {x-29} {y}
        C{x-135} {y} {a} {y+.39*(mid-y)} {a} {mid} Z""")
    g[key('Ҷ')] = step(g[key('Ч')])
    if cap:
        # Shha is Che turned about, which keeps its arch lower than that of һ.
        g['Һ'] = turn(g['Ч'], y=361)

    # The vertical descender in straight U is distinct from the return of У.
    if cap:
        g.compose('Ү', 'Y')
    else:
        g['ү'] = poly(
            w(34, 15), h, w(137, 164), h, 300, w(181, 222),
            w(466, 439), h, w(566, 585), h, 300+s/2, w(124, 161),
            300+s/2, -210, 300-s/2, -210, 300-s/2, w(124, 161))
    y = 185 if cap else 14
    g[key('Ұ')] = join(g[key('Ү')], rect(100, y-t/2, 500, y+t/2))
    if cap:
        g.compose('Ө', 'Θ')
    else:
        g['ө'] = join(g['о'], rect(91, h/2-t/2, 509, h/2+t/2))

    # Keep the three forks of Ж free of dark knots at the centre.
    a, b, k = w(29, 20), w(119, 137), w(151, 143)
    x, y = w(259, 244), w(379, 373) if cap else w(284, 282)
    u, v = y+w(37, 50), y-w(43, 56)
    half = [(x, h), (x, u), (x-22, u), (b, h), (a, h), (k, y+4),
            (a-5, 0), (b-3, 0), (x-20, v), (x, v), (x, 0)]
    whole = half + [(600-x, y) for x, y in reversed(half)]
    g[key('Ж')] = poly(*(n for p in whole for n in p))
    g[key('Җ')] = descend(g[key('Ж')], depth)


def bowls(g, cap):
    w = g.w
    h, s, t = (722, g.cap, w(80, 108)) if cap else (g.x, g.stem, g.bar)
    z = 0 if cap else w(5, 6)

    def key(letter):
        return letter if cap else letter.lower()

    def with_bowl(body, edge, centre, right, high, side, bar):
        return join(body, soft_bowl(edge-1, centre, right, high, side, bar))

    for c in 'ЬЪБЫ':
        if c == 'Б' and not cap:
            continue
        a, m, r = w(84, 63), 296, w(557, 576)
        stem, bar, side = s, t, g.round
        high = 429 if cap else 352
        if c == 'Ъ':
            a, m, r = w(151, 128), 330, w(565, 582)
        if c == 'Ы':
            a, m, r = w(43, 24), 197, w(382, 395)
            stem, bar, side = w(84, 113), w(73, 97), w(85, 116)
        b = a+stem
        if c == 'Ъ':
            body = join(rect(w(24, 14), h-t, b, h), rect(a, 0, b, h))
        elif c == 'Б':
            body = join(rect(a, h-t, w(516, 536), h), rect(a, 0, b, h))
        else:
            body = poly(a, 0, a, h-z, b, h+z, b, 0)
        if c == 'Ы':
            body = join(body, poly(600-b, 0, 600-b, h-z, 600-a, h+z, 600-a, 0))
        g[key(c)] = with_bowl(body, b, m, r, high, side, bar)

    y = 366 if cap else 277
    g[key('Э')] = join(mirror(g[key('С')]), rect(w(177, 159), y-t/2, 505, y+t/2))
    g[key('Є')] = mirror(g[key('Э')])
    g.share(key('Ә'), key('Ə'))
    a, b, d = w(38, 23), w(219, 205), w(575, 586)
    stem, side, bar = w(84, 117), w(85, 116), w(74, 100)
    loop = bowl(g[key('О')], b, -g.over, d, h+g.over, side, bar)
    g[key('Ю')] = join(loop, poly(a, 0, a, h-z, a+stem, h+z, a+stem, 0),
                        rect(a+20, y-bar/2, b+48, y+bar/2))
    # Use the same compressed bowl for both Serbian ligatures.
    bar, stem, m = w(71, 95), w(77, 104), w(254, 247)
    a, b = w(32, 22), w(117, 101)
    high = 397 if cap else 332
    nje = join(poly(a, 0, a, h-z, a+stem, h+z, a+stem, 0),
               poly(m, 0, m, h-z, m+stem, h+z, m+stem, 0),
               rect(a+10, high-bar, m+4, high))
    lje = outline(f"""
        M18 -7 L23 {bar-6} C70 {bar+2} {b-27} {h*.26} {b-17} {h*.48}
        L{b} {h} L{m+stem} {h} L{m+stem} 0 L{m} 0 L{m} {h-bar}
        L{b+stem-4} {h-bar} L{b+stem-23} {h*.46}
        C{b+stem-36} {h*.16} {b+15} -5 18 -7 Z""")
    for c, body in (('Љ', lje), ('Њ', nje)):
        g[key(c)] = with_bowl(body, m+stem, 404, w(578, 586), high, w(82, 109), bar)


def roofs(g, cap):
    w = g.w
    h, s, bar = (722, g.cap, w(80, 108)) if cap else (g.x, g.stem, g.bar)
    d, u = w(526, 535), w(180, 155)
    c, v = d-w(91, 127), u+w(89, 121)
    end = -159 if cap else -145
    a, b, toe = w(21, 16), w(103, 119), w(58, 47)
    inner = w(159, 177)
    g['Д' if cap else 'д'] = outline(f"""
        M{a} {end} L{a} {bar} L{toe} {bar}
        C{toe+74} {bar+(h-bar)*.27} {u-10} {h*.67} {u} {h}
        L{d} {h} L{d} {bar} L{600-a} {bar} L{600-a} {end}
        L{600-b} {end} L{600-b} 0 L{b} 0 L{b} {end} Z
        M{inner} {bar} L{c} {bar} L{c} {h-bar} L{v} {h-bar}
        C{v-12} {h*.56} {inner+58} {bar+(h-2*bar)*.27} {inner} {bar} Z""")
    a, b, d = w(164, 129), w(257, 257), w(530, 550)
    g['Л' if cap else 'л'] = outline(f"""
        M22 -7 L28 {bar-5} C89 {bar+2} {a-47} {h*.3} {a-32} {h*.55}
        L{a} {h} L{d} {h} L{d} 0 L{d-s} 0 L{d-s} {h-bar}
        L{b} {h-bar} L{b-24} {h*.52}
        C{b-44} {h*.16} {b-87} -4 22 -7 Z""")


def arches(g, cap):
    w = g.w
    a, d, bar = w(112, 87), w(552, 574), w(75, 99)
    b, c = a+g.stem, d-g.stem
    top = 722 if cap else 690
    body = join(rect(a, 0, b, top), rect(13, top-bar, w(477, 499) if cap else w(420, 448), top))
    if not cap:
        body = join(body, poly(a, 662, a, 762, b, w(770, 772), b, 662))
    peak = w(530, 535) if cap else w(542, 535)
    low = peak - w(79, 106)
    mid = w(382, 392)
    arch = outline(f"""
        M{b-5} {peak-102} C{b+45} {peak-26} {mid-66} {peak} {mid} {peak}
        C{mid+111} {peak} {d} 460 {d} 333 L{d} 0 L{c} 0 L{c} 319
        C{c} 406 {c-34} {low} {mid-28} {low}
        C{mid-94} {low} {b+23} 391 {b-5} 311 Z""")
    g['Ћ' if cap else 'ћ'] = join(body, arch)
    y = 187 if cap else 9
    bottom = -g.over if cap else -224
    left = w(260, 263)
    high = bottom+w(78, 106)
    tail = outline(f"""
        M{c} {y+12} L{d} {y+12} L{d} {y}
        C{d} {bottom+74} 486 {bottom} 378 {bottom}
        C336 {bottom} 295 {bottom+11} {left} {bottom+30}
        L{left+w(28, 41)} {high+21} C315 {high+8} 340 {high} 364 {high}
        C423 {high} {c} {high+39} {c} {y} Z""")
    g['Ђ' if cap else 'ђ'] = join(body, cut(arch, rect(c-1, -5, d+1, y)), tail)


def draw(g):
    w = g.w
    g.share('АВЕКМНОРСТХІЈЅГПФаеікорсухјѕһ', 'ABEKMHOPCTXIJSΓΠΦaeiĸopcyxjsh')
    g['И'] = mirror(g['N'])
    g['Я'] = mirror(g['R'])
    g['ф'] = phi(g, g.x+g.over, -g.over, w(770, 772), -210)
    g['У'] = outline(w("""
        M20 722 L126 722 L318 290 L476 722 L580 722 L367 187
        C313 50 249 -13 148 -13 C106 -13 66 -3 36 14 L68 88
        C92 75 118 67 144 67 C200 67 234 99 260 180 Z""", """
        M6 722 L164 722 L322 353 L439 722 L594 722 L386 187
        C334 51 257 -14 148 -14 C101 -14 56 -1 22 19 L66 122
        C91 107 117 100 144 100 C193 100 221 128 241 206 Z"""))
    g['З'] = outline(w("""
        M91 142 C143 96 205 68 280 68 C382 68 446 121 446 199
        C446 287 376 341 264 341 L188 341 L188 417 L271 417
        C366 417 425 470 425 538 C425 608 370 655 286 655
        C221 655 159 628 109 583 L60 652 C124 704 204 735 294 735
        C429 735 523 663 523 553 C523 470 471 410 386 385
        C485 361 544 293 544 199 C544 77 434 -13 282 -13
        C186 -13 99 19 41 77 Z""", """
        M104 168 C156 120 210 94 279 94 C363 94 414 137 414 199
        C414 279 364 325 265 325 L177 325 L177 429 L271 429
        C351 429 394 472 394 532 C394 588 348 624 282 624
        C222 624 166 600 119 554 L42 646 C110 702 196 736 294 736
        C438 736 542 664 542 554 C542 474 487 411 410 386
        C504 361 565 296 565 199 C565 74 446 -14 282 -14
        C180 -14 87 20 24 82 Z"""))
    g['з'] = outline(w("""
        M91 116 C141 79 201 62 278 62 C381 62 443 98 443 151
        C443 215 378 247 266 247 L189 247 L189 323 L271 323
        C368 323 422 353 422 414 C422 459 370 486 284 486
        C221 486 158 467 110 434 L60 498 C124 540 204 561 294 561
        C429 561 520 506 520 417 C520 355 471 309 391 292
        C483 276 541 225 541 151 C541 55 434 -13 282 -13
        C186 -13 99 10 41 57 Z""", """
        M104 143 C155 105 215 86 279 86 C361 86 411 111 411 153
        C411 214 365 237 267 237 L175 237 L175 335 L271 335
        C350 335 391 358 391 410 C391 444 351 466 284 466
        C222 466 166 447 121 411 L41 492 C110 540 196 566 294 566
        C438 566 539 508 539 418 C539 358 494 313 415 291
        C506 272 559 223 559 153 C559 53 446 -14 282 -14
        C180 -14 87 12 24 61 Z"""))
    g['б'] = outline(w("""
        M491 806 L523 731 C461 698 387 672 310 663
        C208 651 159 585 145 430 C184 501 248 540 339 540
        C465 540 551 439 551 292 C551 119 441 -13 288 -13
        C135 -13 49 102 49 301 C49 582 115 721 290 741
        C365 750 430 772 491 806 Z
        M147 314 C151 160 203 65 284 65 C384 65 453 158 453 283
        C453 390 399 464 313 464 C233 464 175 404 147 314 Z""", """
        M486 821 L533 723 C466 685 391 661 312 650
        C228 638 180 569 165 426 C205 500 260 544 350 544
        C479 544 566 449 566 292 C566 116 450 -14 288 -14
        C126 -14 34 105 34 301 C34 586 111 725 284 748
        C363 759 425 783 486 821 Z
        M182 310 C185 168 222 92 284 92 C364 92 418 170 418 283
        C418 388 380 443 310 443 C250 443 204 395 182 310 Z"""))
    g['в'] = outline(w("""
        M86 0 L86 548 L298 548 C433 548 511 502 511 416
        C511 356 468 310 402 291 C490 279 546 228 546 157
        C546 55 455 0 304 0 Z
        M180 72 L295 72 C397 72 448 103 448 158
        C448 218 396 251 290 251 L180 251 Z
        M180 319 L282 319 C368 319 413 348 413 398
        C413 446 370 476 289 476 L180 476 Z""", """
        M64 0 L64 552 L298 552 C444 552 530 506 530 414
        C530 352 493 314 427 291 C519 279 562 224 562 157
        C562 54 461 0 304 0 Z
        M204 94 L295 94 C374 94 420 113 420 158
        C420 210 380 237 290 237 L204 237 Z
        M204 325 L282 325 C351 325 390 352 390 398
        C390 441 356 458 289 458 L204 458 Z"""))
    g['я'] = outline(w("""
        M26 0 L122 151 C143 184 164 208 196 221
        C114 241 59 293 59 371 C59 483 151 548 293 548
        L521 548 L521 0 L427 0 L427 198 L362 198
        C304 198 260 190 226 132 L138 0 Z
        M427 274 L427 472 L295 472 C206 472 157 438 157 374
        C157 309 205 274 296 274 Z""", """
        M12 0 L109 141 C129 174 144 198 168 211
        C90 235 38 291 38 373 C38 489 141 552 293 552
        L541 552 L541 0 L401 0 L401 184 L353 184
        C302 184 272 163 245 110 L179 0 Z
        M401 290 L401 446 L295 446 C222 446 186 421 186 374
        C186 319 224 290 296 290 Z"""))
    for cap in (True, False):
        stems(g, cap)
        bowls(g, cap)
        roofs(g, cap)
        arches(g, cap)
