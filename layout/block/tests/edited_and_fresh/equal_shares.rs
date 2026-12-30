//! In columns of `1fr`, an edit that changes the height of a row lays out that row alone while
//! every column has its share of the width. An item that is wider than its share moves them all.
use super::*;

fn shares(factors: &[f32]) -> BoxStyle {
    let mut s = style(Display::Grid);
    s.grid.columns = factors.iter().map(|&f| GridTrackSize::Fr(f)).collect();
    s
}

/// Cards of a text of one line and a box, whose width can hold the column of the card.
fn page(factors: &[f32], card: &BoxStyle, cards: usize) -> Node {
    let card = || {
        let inside = vec![text(style(Display::Block), 2), node(wide(0), vec![])];
        node(card.clone(), inside)
    };
    let cards = (0..cards).map(|_| card()).collect();
    node(column(), vec![node(shares(factors), cards)])
}

/// So many 64ths of a pixel, as long as the root is 320 px wide.
fn wide(raw: i32) -> BoxStyle {
    sized(px(raw as f32 / 64.), px(4.))
}

fn words(card: usize, words: i32) -> Edit {
    Edit::Text(3 + 3 * card, words)
}

fn holds(card: usize, raw: i32) -> Edit {
    Edit::Style(4 + 3 * card, wide(raw))
}

/// The third of 320 px, which two of three columns round up.
const THIRD: i32 = 320 * 64 / 3;

#[test]
fn a_new_height_in_equal_columns_lays_out_one_row() {
    let mut free = column();
    free.min_size[0] = px(0.);
    let mut over = column();
    over.grid_item.placement[0][1] = GridLine::Span(2);
    for card in [column(), style(Display::Block), free] {
        let mut edits = vec![Edit::Style(2 + 3 * 7, over.clone())];
        // Card 15, in the column that is rounded up, keeps its height. So the edit after it finds two
        // changed cards.
        let texts = [(7, 5), (12, 5), (7, 1), (8, 7), (12, 2), (15, 1), (16, 5)];
        edits.extend(texts.map(|(card, n)| words(card, n)));
        let [short, long] = [24, 96].map(|cards| {
            let [work, _] = assert_fresh(page(&[1.; 3], &card, cards), &edits);
            work
        });
        assert_eq!(short[2..], long[2..]);
    }
}

/// The general solver has asked a card for its width. A narrower edit leaves the card as wide, which
/// asks for it again. The edit after it changes the height.
#[test]
fn a_card_asked_again_in_an_earlier_turn_lays_out_one_row() {
    let edits = [
        words(7, 4),
        holds(8, THIRD - 800),
        words(4, 4),
        words(8, 1),
        holds(10, 8),
        words(10, 5),
    ];
    let [short, long] = [24, 96].map(|cards| {
        let [work, _] = assert_fresh(page(&[1.; 3], &column(), cards), &edits);
        work
    });
    // The fourth edit goes to the general solver, which reads all cards.
    assert!(long[4] > 3 * short[4], "{long:?}");
    assert_eq!(short[5..], long[5..]);
}

/// Where a card is wider than its share, each edit lays out all of them, until it is narrower.
#[test]
fn a_new_height_beside_a_card_that_holds_its_column_lays_out_every_row() {
    let edits = [holds(4, 2 * THIRD), words(19, 5), holds(4, 8), words(25, 5)];
    let [work, _] = assert_fresh(page(&[1.; 3], &column(), 60), &edits);
    let (whole, row) = (&work[1..4], work[4]);
    assert!(whole.iter().all(|&edit| edit > 5 * row), "{work:?}");
}

/// Each card in turn is as wide as its column, a unit narrower or wider, or as wide as two, and
/// then gives it up. Between, another card changes the height of its row.
#[test]
fn a_card_holds_its_column_and_gives_it_up() {
    for factors in [&[1.; 3][..], &[2., 1.], &[1., 1., 0.5], &[1., 0., 1.]] {
        for held in [
            THIRD - 1,
            THIRD,
            THIRD + 1,
            THIRD + 2,
            2 * THIRD,
            20480 * 2 / 5,
        ] {
            for card in 0..3 {
                let edits = [
                    words(7, 5),
                    holds(card, held),
                    words(7, 3),
                    words(card, 5),
                    holds(card, 8),
                    words(8, 5),
                ];
                assert_fresh(page(factors, &column(), 9), &edits);
            }
        }
    }
}

/// Two cards are as wide as columns that are rounded up, one by its content, its margin or its own
/// least width. When this one gets narrower, so does its column, by a unit. In seven columns,
/// another one gets that unit. The other card is in the same row or in the next.
#[test]
fn a_column_rounded_up_gives_the_unit_back() {
    for (columns, width, raw, [one, other]) in [(5, 201, 2573, [4, 3]), (7, 318, 2908, [2, 4])] {
        let mut margin = column();
        margin.margin[1] = px((raw - 40 * 64) as f32 / 64.);
        let mut least = column();
        least.min_size[0] = px(raw as f32 / 64.);
        let styled = |style: &BoxStyle| Edit::Style(2 + 3 * one, style.clone());
        for (hold, narrow) in [
            (holds(one, raw), holds(one, 8)),
            (styled(&margin), styled(&column())),
            (styled(&least), styled(&column())),
        ] {
            for other in [other, other + columns] {
                for taller in [None, Some(words(one, 5)), Some(words(2 * columns, 5))] {
                    let narrow = [narrow.clone()].into_iter().chain(taller);
                    let edits = [
                        Edit::AtOnce(vec![hold.clone(), holds(other, raw)]),
                        words(2 * columns, 3),
                        Edit::AtOnce(narrow.collect()),
                        words(2 * columns, 1),
                        words(other, 7),
                    ];
                    let page = page(&vec![1.; columns], &column(), 3 * columns);
                    assert_fresh_in(in_width(width), page, &edits);
                }
            }
        }
    }
}

/// The edit that changes the height also changes what the card adds to its width.
#[test]
fn a_card_gets_other_edges_with_its_new_height() {
    let edges = |n: i32, side: usize| {
        let mut card = column();
        let edges = [px(0.), px(n as f32 / 64.), px(0.), px(4.)];
        *if side == 0 {
            &mut card.padding
        } else {
            &mut card.margin
        } = edges;
        card
    };
    for side in 0..2 {
        for (held, edge) in [
            (40, 2000),
            (THIRD - 300, 40),
            (THIRD - 300, 45),
            (THIRD, -400),
        ] {
            if side == 0 && edge < 0 {
                continue;
            }
            for card in 0..3 {
                let changes = |edge| {
                    let style = Edit::Style(2 + 3 * card, edges(edge, side));
                    Edit::AtOnce(vec![style, words(card, 5), holds(card, held)])
                };
                let edits = [
                    words(7, 5),
                    changes(edge),
                    words(card, 3),
                    changes(4),
                    words(7, 2),
                    changes(edge + 1),
                ];
                assert_fresh(page(&[1.; 3], &column(), 9), &edits);
            }
        }
    }
}

/// One card is over two columns, or has a width or a least width of its own.
#[test]
fn a_card_that_the_columns_do_not_read_alone() {
    let mut over = column();
    over.grid_item.placement[0][1] = GridLine::Span(2);
    let mut least = column();
    least.min_size[0] = px(130.);
    let mut own = column();
    own.size[0] = px(20.);
    let mut clips = column();
    clips.overflow = [Overflow::Hidden; 2];
    for factors in [&[1.; 3][..], &[1., 2., 1.]] {
        for style in [&over, &least, &own, &clips] {
            for held in [40, THIRD, 2 * THIRD + 1, 300 * 64] {
                let edits = [
                    words(7, 5),
                    Edit::Style(5, style.clone()),
                    words(1, 5),
                    Edit::AtOnce(vec![holds(1, held), words(1, 7)]),
                    words(6, 7),
                    Edit::AtOnce(vec![Edit::Style(5, column()), words(1, 3)]),
                    holds(1, 4),
                    words(1, 5),
                ];
                assert_fresh(page(factors, &column(), 9), &edits);
            }
        }
    }
}

/// The widest card is hidden, shown, taken out, added or moved between two edits of another.
#[test]
fn the_card_that_holds_a_column_comes_and_goes() {
    let hidden = style(Display::None);
    let held = 2 * THIRD;
    let edits = [
        words(7, 5),
        Edit::AtOnce(vec![Edit::Style(5, hidden), holds(1, held)]),
        words(7, 3),
        Edit::AtOnce(vec![Edit::Style(5, column()), words(7, 5)]),
        words(7, 7),
        Edit::AtOnce(vec![Edit::Remove(4 + 3), words(7, 3)]),
        words(7, 1),
        Edit::AtOnce(vec![Edit::Add(1, wide(held)), words(7, 3)]),
        words(7, 5),
        words(3, 5),
    ];
    assert_fresh(page(&[1.; 3], &column(), 9), &edits);

    // The whole card, with its box in it, leaves the grid and comes back at another place.
    let edits = [
        holds(1, held),
        Edit::AtOnce(vec![Edit::Move(5, 0, 1), words(7, 5)]),
        words(7, 3),
        words(1, 5),
        Edit::AtOnce(vec![Edit::Move(5, 1, 4), words(7, 1)]),
        words(7, 5),
        Edit::AtOnce(vec![Edit::Move(5, 0, 0), holds(1, 8)]),
        Edit::AtOnce(vec![Edit::Move(5, 1, 8), words(3, 5)]),
        words(7, 7),
    ];
    assert_fresh(page(&[1.; 3], &column(), 9), &edits);
}

/// The container gets another width between two edits, or in the same turn.
#[test]
fn equal_columns_get_another_width_between_two_edits() {
    let width = |n: f32| {
        let mut root = column();
        root.size[0] = px(n);
        Edit::Style(0, root)
    };
    for held in [40, 90 * 64, 100 * 64 - 1, 100 * 64] {
        let edits = [
            words(7, 5),
            holds(1, held),
            width(300.),
            words(1, 5),
            Edit::AtOnce(vec![width(270.), words(7, 1)]),
            words(1, 3),
            Edit::AtOnce(vec![width(310.), words(1, 5), holds(1, 8)]),
            words(7, 7),
        ];
        assert_fresh(page(&[1.; 3], &column(), 9), &edits);
    }
}

/// The first card of a column is as wide as if the column had its share. Another card holds the
/// column wider, and the padding of the container takes what sticks out of it.
#[test]
fn a_card_as_wide_as_the_share_does_not_show_its_column() {
    let page = |columns: Vec<GridTrackSize>, first: [&BoxStyle; 2]| {
        let mut page = page(&[1.; 2], &column(), 8);
        let container = &mut page.2[0];
        container.0.grid.columns = columns;
        container.0.padding[1] = px(100.);
        for (card, style) in container.2.iter_mut().zip(first) {
            card.0 = style.clone();
        }
        page
    };
    let with = |change: &dyn Fn(&mut BoxStyle)| {
        let mut card = column();
        change(&mut card);
        card
    };
    let one = || vec![GridTrackSize::Length(px(100.)), GridTrackSize::Fr(1.)];
    let two = || vec![GridTrackSize::Fr(1.); 2];
    // The share is 120 px of the one column and 110 px of two.
    let most = |width| with(&|card| card.max_size[0] = px(width));
    let margin = with(&|card| card.margin[1] = px(30.));
    let square = with(&|card| {
        card.aspect_ratio = Some(AspectRatio::new(1., 1.));
        card.min_size[1] = px(110.);
        card.overflow = [Overflow::Hidden; 2];
    });
    let wider = Edit::AtOnce(vec![Edit::Style(5, column()), words(5, 5)]);
    for (page, held, edit) in [
        (page(one(), [&column(), &most(120.)]), 3, words(5, 5)),
        (page(one(), [&column(), &margin]), 3, wider),
        (page(two(), [&most(110.), &square]), 2, words(5, 5)),
    ] {
        assert_fresh(
            page,
            &[holds(held, 150 * 64), words(6, 3), edit, words(7, 5)],
        );
    }
}

/// Unchanged cards are as wide as columns that are rounded up. The other columns share what these
/// leave. That is less than their shares where the factors differ or the rest of them sums to less
/// than 1, and by a unit where the solver rounds a product. The changed card is as wide as its
/// share, so it holds its column too, until it is narrower.
#[test]
fn a_card_holds_its_share_beside_another_that_was_rounded_up() {
    for (raw, factors, kept, (changed, share)) in [
        (72192, &[0.5, 2.][..], &[(1, 57754)][..], (0, 14438)),
        (69318, &[2., 1., 1.], &[(2, 17330)], (0, 34659)),
        (46208, &[1.5, 1., 3.], &[(2, 25205)], (0, 12602)),
        (40007, &[1.1; 3], &[(1, 13336), (2, 13336)], (0, 13335)),
    ] {
        let n = factors.len();
        let mut held: Vec<_> = kept.iter().map(|&(at, raw)| holds(n + at, raw)).collect();
        held.push(holds(changed, share));
        let edits = [
            Edit::AtOnce(held),
            words(2 * n, 3),
            Edit::AtOnce(vec![holds(changed, 64), words(changed, 5)]),
            words(2 * n, 1),
        ];
        let mut space = in_width(1);
        space.available[0] = Available::Definite(LayoutUnit::from_raw(raw));
        space.percent_basis[0] = Some(LayoutUnit::from_raw(raw));
        assert_fresh_in(space, page(factors, &column(), 3 * n), &edits);
    }
}

/// A card holds the only column that a card can widen, by the unit that it was rounded up. The
/// units left go to other columns than without the card, and no card shows it in its column.
#[test]
fn columns_that_no_card_widens_share_what_a_held_one_leaves() {
    let zero =
        || GridTrackSize::MinMax((GridTrackSize::Length(px(0.)), GridTrackSize::Fr(1.)).into());
    for n in 3..9 {
        for (width, at) in (300..306).flat_map(|width| (0..n).map(move |at| (width, at))) {
            let mut page = page(&vec![1.; n], &column(), 3 * n);
            let columns = &mut page.2[0].0.grid.columns;
            columns
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| *i != at)
                .for_each(|(_, c)| *c = zero());
            let edits = [
                holds(at, width * 64 / n as i32 + 1),
                words(n + (at + 1) % n, 5),
                words(at, 5),
            ];
            assert_fresh_in(in_width(width), page, &edits);
        }
    }
}

/// A picture as high as its card, in a row whose height comes from another card. The columns read
/// its width without that height, and then, by its ratio, with it. The second width holds the
/// column.
#[test]
fn a_picture_holds_its_column_by_the_second_of_two_widths() {
    let held = 2573;
    let mut fills = style(Display::Block);
    fills.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: true,
    };
    fills.size[1] = LengthValue::Percent(1.);
    let picture = |style: &BoxStyle| Node(style.clone(), images::loaded(4, 4), vec![]);
    let mut low = fills.clone();
    low.size[1] = LengthValue::Auto;
    for card in [column(), style(Display::Block)] {
        let mut page = page(&[1.; 5], &card, 15);
        page.0 = style(Display::Block);
        let cards = &mut page.2[0].2;
        cards.iter_mut().for_each(|card| card.2[0].1 = 1);
        cards[0].2 = vec![node(sized(px(4.), px(held as f32 / 64.)), vec![])];
        cards[3].2[1].0 = wide(held);
        cards[4].2 = vec![picture(&fills)];
        let edits = [Edit::Style(14, low.clone()), Edit::Text(5, 5)];
        assert_fresh_in(in_width(201), page, &edits);
    }
}

/// The grid stands in another grid, which asks for its content width. After an edit, that question
/// reaches the changed card first, and its record holds the new width alone.
#[test]
fn a_question_from_around_the_grid_replaces_the_width_that_held_a_column() {
    let share = sized(px(4929. / 64.), LengthValue::Auto);
    let empty = || node(style(Display::Block), vec![]);
    let mut inner = shares(&[1.; 6]);
    inner.gap = [px(3.3); 2];
    (inner.padding[1], inner.padding[3]) = (px(8.), px(8.));
    let mut cards: Vec<_> = (0..9).map(|_| empty()).collect();
    cards.push(node(
        style(Display::Block),
        vec![node(share.clone(), vec![])],
    ));
    let page = node(style(Display::Grid), vec![node(inner, cards)]);
    let edits = [
        Edit::Style(9, share),
        Edit::Style(12, style(Display::Block)),
    ];
    let mut space = in_width(1);
    space.available[0] = Available::Definite(LayoutUnit::from_raw(31650));
    space.percent_basis[0] = Some(LayoutUnit::from_raw(31650));
    assert_fresh_in(space, page, &edits);
}

/// A square stands beside a text that gets more lines. The least width of the square follows the
/// height of the row, so it widens its column, though nothing in it has changed.
#[test]
fn a_square_that_has_not_changed_widens_its_column_with_the_row() {
    let words = |n| text(style(Display::Block), n);
    let free = grid(Display::Grid, 1).grid.columns.remove(0);
    let mut mixed = shares(&[1.; 3]);
    mixed.grid.columns[1..].fill(free);
    for grid in [shares(&[1.; 3]), mixed] {
        for (width, ratio) in [(1., 1.), (0.5, 1.), (1., 2.)] {
            for align in [AlignSelf::Auto, AlignSelf::FlexStart] {
                let mut square = style(Display::Block);
                square.size[0] = LengthValue::Percent(width);
                square.aspect_ratio = Some(AspectRatio::new(ratio, 1.));
                square.align_self = align;
                let mut cards = vec![words(1); 9];
                cards[3] = node(square, vec![]);
                let page = node(style(Display::Block), vec![node(grid.clone(), cards)]);
                let edits = [9, 1, 9].map(|n| Edit::Text(6, n));
                assert_fresh_in(in_width(190), page, &edits);
            }
        }
    }
}

/// In 209 px, a card of 132 px in the column of `1.2fr` is as wide as its share and holds it. The
/// other column gives up 23 px. The card gets that width in an edit, beside a row that changes.
#[test]
fn an_edited_card_of_the_exact_share_holds_its_column() {
    for (factors, card) in [([0.7, 1.2], 1), ([1.2, 0.7], 0)] {
        for before in [8, 8446, 8447, 8449] {
            let edits = [
                holds(card, 8448),
                holds(card, before),
                words(4, 5),
                holds(card, 8448),
                words(5, 5),
                holds(card, before),
            ];
            assert_fresh_in(in_width(209), page(&factors, &column(), 6), &edits);
        }
    }
}

/// The text makes the row higher and the square wider, until it is as wide as its share. In
/// binary32 that share is less, so the square holds its column.
#[test]
fn a_square_that_grows_to_its_exact_share_holds_its_column() {
    let mut square = style(Display::Block);
    square.size[0] = LengthValue::Percent(1.);
    square.aspect_ratio = Some(AspectRatio::new(1., 1.));
    let cards = vec![
        text(style(Display::Block), 1),
        node(wide(256), vec![]),
        node(square, vec![]),
    ];
    let around = node(style(Display::Grid), vec![node(shares(&[1.1; 3]), cards)]);
    let page = node(flex(FlexDirection::Row), vec![around]);
    let edits = [Edit::Text(3, 22), Edit::Text(3, 9)];
    assert_fresh_in(in_width(178), page, &edits);
}
