//! When the height of a row changes, a card in it can be laid out anew to measure it, and then get
//! a layout from an earlier turn. The records inside the card cover only one of the two. An edit in
//! this card therefore goes up to the container, which the general solver answers once. An edit in
//! any other card stays with the fast solver.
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

/// Edits after which a card of the second row, the one given, is measured anew.
fn measured_anew() -> [(usize, Vec<Edit>); 2] {
    [
        (4, vec![words(5, 0, 5), words(4, 0, 1), words(9, 0, 5)]),
        (3, [5, 2, 5].map(|n| words(5, 0, n)).into()),
    ]
}

/// Seven cards grow, each in a row of its own. Every edit takes the steps of the first, for its
/// row alone. The next edits are in the card that was measured anew: the first is answered by the
/// general solver, and the others end at the text: without that run each of them would lay out the
/// row, in every card measured anew so far. A row after that is laid out alone again.
#[track_caller]
fn assert_only_the_card_measured_anew_goes_up(container: &BoxStyle, card: &BoxStyle) {
    for (anew, mut edits) in measured_anew() {
        let before = edits.len();
        edits.extend((4..11).map(|row| words(3 * row, 0, 5)));
        edits.extend([1, 2, 1, 2].map(|n| words(anew, 1, n)));
        edits.push(words(33, 0, 5));
        let [work, _] = assert_fresh(page(container.clone(), card.clone()), &edits);
        let (first, others) = (work[1], &work[before + 1..]);
        assert_eq!(others[..7], [first; 7], "{work:?}");
        assert!(others[7] > first, "{work:?}");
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
    let mut row = flex(FlexDirection::Row);
    row.flex_wrap = FlexWrap::Wrap;
    row.min_size[1] = px(1.);
    let mut card = column();
    card.size[0] = px(100.);
    assert_only_the_card_measured_anew_goes_up(&row, &card);
}

/// The card grows itself, alone and in one turn with another card.
#[test]
fn a_card_measured_anew_grows_in_its_row() {
    for (anew, edits) in measured_anew() {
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
