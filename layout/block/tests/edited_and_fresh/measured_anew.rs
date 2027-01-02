//! When the height of a row changes, a card in it can be laid out anew to measure it, and then get
//! a layout from an earlier turn. The records inside the card cover only one of the two. An edit in
//! this card therefore goes up to the container, which the general solver answers once. An edit in
//! any other card stays with the fast solver. So does one in a card whose two layouts were in use when
//! an edit ended inside it: both got what changed there.
use super::*;

const CARDS: usize = 36;

/// Cards of two texts of one line each, three in a row.
fn page(container: BoxStyle, card: BoxStyle) -> Node {
    let words = || text(style(Display::Block), 2);
    let card = || node(card.clone(), vec![words(), words()]);
    let cards = (0..CARDS).map(|_| card()).collect();
    node(column(), vec![node(container, cards)])
}

/// The first or the second text of a card with so many words, two of them to a line.
fn words(card: usize, second: usize, words: i32) -> Edit {
    Edit::Text(3 + 3 * card + second, words)
}

/// Edits after which a card of the second row, the one given, is measured anew, and whether its
/// records then lack one of its layouts. In the first, an edit ends inside the card.
fn measured_anew() -> [(usize, bool, Vec<Edit>); 2] {
    let ends_inside = vec![words(5, 0, 5), words(4, 0, 1), words(9, 0, 5)];
    let comes_back = [5, 2, 5].map(|n| words(5, 0, n)).into();
    [(4, false, ends_inside), (3, true, comes_back)]
}

/// Seven cards grow, each in a row of its own. Every edit takes the steps of the first, for its
/// row alone. The next edits are in the card that was measured anew. If its records lack a layout, the
/// first is answered by the general solver: without that run each of them would lay out the row, in
/// every card measured anew so far. All others end at the text. A row after that is laid out alone again.
#[track_caller]
fn assert_only_the_card_measured_anew_goes_up(container: &BoxStyle, card: &BoxStyle) {
    for (anew, lacks, mut edits) in measured_anew() {
        let before = edits.len();
        edits.extend((4..11).map(|row| words(3 * row, 0, 5)));
        edits.extend([1, 2, 1, 2].map(|n| words(anew, 1, n)));
        edits.push(words(33, 0, 5));
        let [work, _] = assert_fresh(page(container.clone(), card.clone()), &edits);
        let (first, others) = (work[1], &work[before + 1..]);
        assert_eq!(others[..7], [first; 7], "{work:?}");
        assert_eq!(others[7] > first, lacks, "{work:?}");
        assert!(lacks || others[7] < 10, "{work:?}");
        assert!(others[8..11].iter().all(|&edit| edit < 10), "{work:?}");
        assert!(others[11] < first * 2, "{work:?}");
    }
}

#[test]
fn a_card_measured_anew_leaves_its_grid_to_the_fast_solver() {
    let mut fixed = grid(Display::Grid, 3);
    fixed.grid.columns = vec![GridTrackSize::Length(px(100.)); 3];
    for container in [grid(Display::Grid, 3), fixed] {
        for card in [column(), style(Display::Block)] {
            assert_only_the_card_measured_anew_goes_up(&container, &card);
        }
    }
}

/// The least height keeps the row from laying out a line alone.
#[test]
fn a_card_measured_anew_leaves_its_wrapping_row_to_the_fast_solver() {
    let [mut row, card] = wrapping();
    row.min_size[1] = px(1.);
    assert_only_the_card_measured_anew_goes_up(&row, &card);
}

/// Each row asks the one inside it at more heights than the cache holds layouts. An edit ends in one of
/// them, and another there is rolled back. Then the card beside gets low, and this one is placed at the
/// height it was measured at.
#[test]
fn a_card_of_rows_in_rows_is_placed_as_it_was_measured() {
    const ROWS: usize = 5;
    let bar = |height| BoxStyle {
        flex_shrink: 0.,
        ..sized(px(10.), px(height))
    };
    let rows = (1..=ROWS).fold(text(style(Display::Block), 2), |inside, n| {
        let high = node(bar(20. + 20. * n as f32), vec![]);
        let inside = vec![inside, node(bar(5.), vec![]), high];
        node(flex(FlexDirection::Row), inside)
    });
    let beside = |height| sized(LengthValue::Auto, px(height));
    let other = node(style(Display::Block), vec![node(beside(200.), vec![])]);
    let page = node(
        column(),
        vec![node(grid(Display::Grid, 2), vec![rows, other])],
    );
    for row in 0..ROWS {
        let low = |height| Edit::Style(3 + ROWS + 2 * row, bar(height));
        let gets_low = Edit::Style(4 + 3 * ROWS, beside(5.));
        let edits = [low(15.), Edit::Undone(vec![low(10.)]), gets_low];
        assert_fresh(page.clone(), &edits);
    }
}

fn wrapping() -> [BoxStyle; 2] {
    let mut row = flex(FlexDirection::Row);
    row.flex_wrap = FlexWrap::Wrap;
    let mut card = column();
    card.size[0] = px(100.);
    [row, card]
}

/// The card grows itself, alone and in one turn with another card.
#[test]
fn a_card_measured_anew_grows_in_its_row() {
    for (anew, _, edits) in measured_anew() {
        for other in [None, Some(5), Some(20)] {
            let grows = |lines| {
                let own = Some(words(anew, 1, 2 * lines));
                let other = other.map(|card| words(card, 1, 2 * lines - 2));
                Edit::AtOnce(own.into_iter().chain(other).collect())
            };
            let mut edits = edits.clone();
            edits.extend([4, 2, 3, 5].map(grows));
            assert_fresh(page(grid(Display::Grid, 3), column()), &edits);
        }
    }
}

/// Empty cards have a line of their own without a height, so the next line has the same top. One of
/// them gets a height. Then a card of the next line is hidden, which has no place in a line.
#[test]
fn a_line_of_a_wrapping_row_without_a_height_is_not_the_next_one() {
    let [mut row, card] = wrapping();
    row.size[0] = px(230.);
    let changed = |change: &dyn Fn(&mut BoxStyle)| {
        let mut row = row.clone();
        change(&mut row);
        row
    };
    let rows = [
        row.clone(),
        changed(&|s| s.align_items = AlignItems::FlexStart),
        changed(&|s| s.justify_content = JustifyContent::Center),
        changed(&|s| s.justify_content = JustifyContent::FlexEnd),
        changed(&|s| s.gap[0] = px(40.)),
    ];
    // The width of the empty cards, the right margin of the last one, and the width and the left
    // margin of the card after them.
    let lines = [
        (0., 200., 200., 5.),
        (20., 100., 200., 30.),
        (0., 40., 200., 0.),
    ];
    for row in &rows {
        for (empty, beside, width, before) in lines {
            for count in [1, 3] {
                let wide = |width| BoxStyle {
                    size: [px(width), LengthValue::Auto],
                    flex_shrink: 0.,
                    ..card.clone()
                };
                let words = || text(style(Display::Block), 1);
                let high = |height| sized(LengthValue::Auto, px(height));
                let mut cards = vec![node(wide(empty), vec![node(high(0.), vec![])]); count];
                cards[count - 1].0.margin[1] = px(beside);
                let mut next = wide(width);
                next.margin[3] = px(before);
                cards.push(node(next, vec![words(), words()]));
                cards.extend((0..14).map(|_| node(card.clone(), vec![words()])));
                // 0 page > 1 row > { 2 empty > 3, ..., next > { text, text }, card > text, ... }
                let next = 2 + 2 * count;
                let height = |h| Edit::Style(3, high(h));
                let edits = [
                    height(30.),
                    height(0.),
                    Edit::AtOnce(vec![Edit::Text(next + 1, 9), height(30.)]),
                    Edit::Text(next + 4, 5),
                    Edit::Style(next + 3, style(Display::None)),
                    Edit::Text(next + 1, 3),
                    Edit::Text(next + 6, 7),
                ];
                let page = node(column(), vec![node(row.clone(), cards)]);
                assert_fresh(page, &edits);
            }
        }
    }
}

/// The first card has a least or a greatest width from its content. The card beside it makes the
/// line as low as the first one is, and then a box in the first gets another width.
#[test]
fn a_card_with_a_limit_from_its_content_follows_it() {
    let [row, card] = wrapping();
    let words = |n| text(style(Display::Block), n);
    let inside = |width| sized(width, px(10.));
    let work = |limit: usize, width, to| {
        let mut first = card.clone();
        first.size[0] = px([50., 100.][limit]);
        [&mut first.min_size, &mut first.max_size][limit][0] = width;
        // 0 page > 1 row > { 2 first > { 3, 4 text }, 5 card > 6 text, card > text, ... }
        let mut cards = vec![node(first, vec![node(inside(px(60.)), vec![]), words(1)])];
        cards.extend((0..15).map(|n| node(card.clone(), vec![words(if n == 0 { 3 } else { 1 })])));
        let page = node(wide_column(200.), vec![node(row.clone(), cards)]);
        let edits = [Edit::Text(6, 1), Edit::Style(3, inside(to))];
        assert_fresh(page, &edits)[0][2]
    };
    for limit in [0, 1] {
        for to in [LengthValue::Auto, px(90.), px(20.)] {
            for keyword in [
                SizeKeyword::MinContent,
                SizeKeyword::MaxContent,
                SizeKeyword::FitContent,
            ] {
                let from_content = work(limit, LengthValue::Keyword(keyword), to);
                // A limit in pixels keeps the card's width, and the edit stops at a card that holds
                // its new content.
                let in_pixels = work(limit, px(60.), to);
                if to != px(90.) {
                    assert!(in_pixels < from_content);
                }
            }
        }
    }
}
