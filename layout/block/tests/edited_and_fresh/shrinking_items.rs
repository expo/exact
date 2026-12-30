//! Edits in row items with boxes in them that shrink from the width of their content or from a
//! given one.
use super::*;

const KINDS: [Display; 3] = [Display::Block, Display::Flex, Display::Grid];

fn row(width: f32) -> BoxStyle {
    let mut s = sized(px(width), LengthValue::Auto);
    s.display = Display::Flex;
    s
}

fn shrinking(display: Display, factor: f32) -> BoxStyle {
    BoxStyle {
        flex_shrink: factor,
        padding: [px(0.), px(3.), px(0.), px(3.)],
        ..style(display)
    }
}

/// Two items with a text each, at the indices 2 and 4.
fn page(row: BoxStyle, items: [BoxStyle; 2]) -> Node {
    let words = || text(style(Display::Block), 6);
    node(row, items.map(|item| node(item, vec![words()])).into())
}

/// The items shrink, one or both reach their longest word, and the line has room for them. In an
/// item of a given height, the widths alone tell the row of an edit.
#[test]
fn an_edit_shows_in_items_that_shrink() {
    let [unbroken, broken] = wrapping_columns::UNBROKEN;
    let width = |w| Edit::Style(0, row(w));
    let edits = [
        Edit::Text(2, 9),
        Edit::Text(2, 7),
        Edit::Text(4, 8),
        Edit::Text(2, unbroken),
        Edit::Text(4, 9),
        Edit::Text(2, broken),
        Edit::Text(4, unbroken),
        Edit::Text(2, 1),
        Edit::Text(4, 1),
        width(110.),
        Edit::Text(2, 8),
        Edit::Text(4, unbroken),
        Edit::Text(2, unbroken),
        width(300.),
        Edit::Text(4, 7),
        Edit::Text(2, 2),
        Edit::Text(2, 9),
    ];
    for display in KINDS {
        let given = BoxStyle {
            flex_basis: px(150.),
            ..shrinking(display, 1.)
        };
        let most = BoxStyle {
            max_size: [px(130.), LengthValue::Auto],
            ..shrinking(display, 1.)
        };
        let grows = BoxStyle {
            flex_grow: 1.,
            ..shrinking(display, 1.)
        };
        for other in [
            shrinking(Display::Block, 0.),
            shrinking(Display::Block, 1.),
            shrinking(Display::Block, 0.25),
            given.clone(),
        ] {
            for item in [
                shrinking(display, 1.),
                shrinking(display, 3.),
                shrinking(display, 0.5),
                given.clone(),
                most.clone(),
                grows.clone(),
            ] {
                for height in [LengthValue::Auto, px(60.)] {
                    let mut items = [item.clone(), other.clone()];
                    items.iter_mut().for_each(|item| item.size[1] = height);
                    assert_fresh(page(row(240.), items.clone()), &edits);
                    items.reverse();
                    assert_fresh(page(row(240.), items), &edits);
                }
            }
        }
        let mut wraps = row(240.);
        wraps.flex_wrap = FlexWrap::Wrap;
        let items = || [shrinking(display, 1.), shrinking(display, 1.)];
        assert_fresh(page(wraps, items()), &edits);
    }
}

/// A margin widens the content of an item and changes neither its height nor its overflow, so that
/// only the widths in the item's record tell the row of it.
#[test]
fn an_edit_shows_in_items_whose_margins_change() {
    let held = |margin| {
        let mut held = sized(px(20.), px(10.));
        held.margin[1] = px(margin);
        held
    };
    let own = [LengthValue::Auto, LengthValue::Percent(1.), px(150.)];
    for (display, own) in [Display::Block, Display::Flex]
        .into_iter()
        .flat_map(|display| own.map(|own| (display, own)))
    {
        for others_factor in [0., 1.] {
            for words in [1, 6] {
                let item = |factor| {
                    let mut item = shrinking(display, factor);
                    item.size[0] = own;
                    item.flex_direction = FlexDirection::Column;
                    let words = text(style(Display::Block), words);
                    node(item, vec![words, node(held(0.), vec![])])
                };
                let page = node(row(240.), vec![item(1.), item(others_factor)]);
                let edits = [170., 0., 230., 20., 90., 0.].map(|margin| {
                    // The first item's second box.
                    Edit::Style(3, held(margin))
                });
                assert_fresh(page, &edits);
            }
        }
    }
}

/// In an item of a given height, an edit that leaves the content narrower than the item tells the
/// row of it by that width alone.
#[test]
fn an_edit_shows_in_an_item_that_no_longer_shrinks() {
    for display in KINDS {
        let mut item = shrinking(display, 1.);
        item.size[1] = px(60.);
        let mut fixed = sized(px(40.), px(20.));
        fixed.flex_shrink = 0.;
        let item = node(item, vec![text(style(Display::Block), 9)]);
        let page = node(row(240.), vec![item, node(fixed, vec![])]);
        assert_fresh(page, &[8, 2, 9, 3].map(|n| Edit::Text(2, n)));
    }
}

/// Exactly as wide as the row, an item leaves its line to an empty one that wrapped before.
#[test]
fn an_edit_shows_in_an_item_that_filled_its_line() {
    for display in KINDS {
        let mut wraps = row(80.);
        wraps.flex_wrap = FlexWrap::Wrap;
        let item = BoxStyle {
            size: [LengthValue::Auto, px(60.)],
            ..style(display)
        };
        let words = text(style(Display::Block), 3);
        let empty = node(sized(px(0.), px(10.)), vec![]);
        let page = node(wraps, vec![node(item, vec![words]), empty]);
        assert_fresh(
            page,
            &[Edit::Text(2, 4), Edit::Text(2, 2), Edit::Text(2, 3)],
        );
    }
}

/// Factors that sum to less than 1 leave an item more room once another has reached its maximum. A
/// least width between the size it had before and the one it ends at then moves the line.
#[test]
fn an_edit_shows_in_an_item_that_first_shrank_below_its_least_width() {
    let given = |basis, factor, least: f32, most: f32| BoxStyle {
        flex_basis: px(basis),
        flex_shrink: factor,
        min_size: [px(least), LengthValue::Auto],
        max_size: [px(most), LengthValue::Auto],
        ..style(Display::Block)
    };
    for display in KINDS {
        let item = BoxStyle {
            size: [LengthValue::Auto, px(60.)],
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.4,
            ..style(display)
        };
        let least = |width| sized(px(width), px(10.));
        let words = text(style(Display::Block), 11);
        let item = node(item, vec![words, node(least(60.), vec![])]);
        let others = [given(40., 0.6, 30., 900.), given(290., 0.1, 0., 110.)];
        let [second, third] = others.map(|s| node(s, vec![]));
        let page = node(row(250.), vec![item, second, third]);
        let edits = [70., 110., 200., 60., 20., 150.].map(|width| Edit::Style(3, least(width)));
        assert_fresh(page, &edits);
    }
}

/// The only item that shrinks has the room that is left. An edit that leaves its content wider
/// than that does not lay out the row again, and costs what it does at a given width. So does one
/// in an item with a width of its own, which hides the width of its content. The rows decline a
/// grid.
#[test]
fn an_edit_stays_in_the_only_item_that_shrinks() {
    let row_with = |item: &BoxStyle, beside: usize| {
        let fixed = BoxStyle {
            flex_shrink: 0.,
            ..sized(px(4.), px(20.))
        };
        let words = text(style(Display::Block), 9);
        let mut items = vec![node(item.clone(), vec![words])];
        items.extend((0..beside).map(|_| node(fixed.clone(), vec![])));
        let page = node(row(126. + 4. * beside as f32), items);
        let edits = [8, 7, 9].map(|n| Edit::Text(2, n));
        assert_fresh(page, &edits)[0][1..].to_vec()
    };
    let own = [LengthValue::Auto, LengthValue::Percent(1.), px(200.)];
    for (display, own) in [Display::Block, Display::Flex]
        .into_iter()
        .flat_map(|display| own.map(|own| (display, own)))
    {
        for flex_grow in [0., 1.] {
            let mut shrinks = BoxStyle {
                flex_grow,
                ..shrinking(display, 1.)
            };
            shrinks.size[0] = own;
            let work = row_with(&shrinks, 1);
            assert_eq!(
                work,
                row_with(&shrinks, 9),
                "{display:?} {own:?} {flex_grow}"
            );
            let given = BoxStyle {
                flex_shrink: 0.,
                size: [px(120.), LengthValue::Auto],
                ..shrinks
            };
            let given = row_with(&given, 1);
            let least = work
                .iter()
                .zip(&given)
                .all(|(work, given)| *work <= given + 1);
            assert!(least, "{display:?} {own:?} {flex_grow}: {work:?} {given:?}");
        }
    }
}

/// An item of a given height with a flex basis below its own width holds that basis while its
/// longest word fits in it, so an edit that keeps the word costs the same beside more items. A wider box in the item
/// widens it up to its own width.
#[test]
fn an_edit_stays_in_an_item_whose_basis_is_below_its_width() {
    let page = |display, beside: usize| {
        let mut item = shrinking(display, 1.);
        (item.flex_basis, item.size) = (px(100.), [px(200.), px(120.)]);
        let words = text(style(Display::Block), 9);
        let inside = vec![words, node(sized(px(10.), px(10.)), vec![])];
        let small = || node(sized(px(4.), px(20.)), vec![]);
        let items = core::iter::once(node(item, inside)).chain((0..beside).map(|_| small()));
        node(row(300.), items.collect())
    };
    for display in [Display::Block, Display::Flex] {
        let work = |beside| {
            let edits = [8, 7, 9].map(|n| Edit::Text(2, n));
            assert_fresh(page(display, beside), &edits)[0][1..].to_vec()
        };
        assert_eq!(work(1), work(9), "{display:?}");
        let inside = |width| Edit::Style(3, sized(px(width), px(10.)));
        let edits = [150., 90., 250., 97., 40.].map(inside);
        assert_fresh(page(display, 1), &edits);
        assert_kept(&page(display, 1), &edits);
    }
}

/// The record of an item holds the width of its content and a limit for its least width. An edit
/// beside the item changes that limit alone, and the width must stay in the record: with a text of
/// a given height, only the widths tell the row of the next edit.
#[test]
fn an_edit_shows_in_an_item_that_an_edit_beside_it_shrank_more() {
    let line = text(sized(LengthValue::Auto, px(16.)), 9);
    let factor = |flex_shrink| BoxStyle {
        flex_shrink,
        ..style(Display::Block)
    };
    let beside = |shrink| Edit::Style(3, factor(shrink));
    let words = |n| Edit::Text(2, n);
    for display in [Display::Block, Display::Flex] {
        for shrink in [0.4, 0.5, 1.] {
            let item = BoxStyle {
                display,
                ..factor(shrink)
            };
            for [first, then] in [[1., 0.4], [1., 0.5], [2., 1.], [0.4, 1.], [1., 2.]] {
                let items = vec![
                    node(item.clone(), vec![line.clone()]),
                    text(factor(first), 1),
                    text(style(Display::Block), 1),
                ];
                let page = node(row(400.), items);
                assert_fresh(page.clone(), &[beside(then), words(4), words(9), words(8)]);
                assert_fresh(
                    page,
                    &[words(8), beside(then), words(9), beside(first), words(4)],
                );
            }
        }
    }
}

/// Fitted to the row, the base size of an item is not the width of its content.
#[test]
fn an_edit_shows_in_a_fitted_item_beside_one_that_shrinks_too() {
    let mut fitted = shrinking(Display::Flex, 1.);
    fitted.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
    let hidden = sized(px(30.), LengthValue::Auto);
    let hidden = BoxStyle {
        display: Display::None,
        ..hidden
    };
    let words = text(style(Display::Block), 7);
    let item = node(fitted, vec![node(hidden.clone(), vec![]), words]);
    let page = node(
        row(320.),
        vec![item, node(shrinking(Display::Block, 1.), vec![])],
    );
    let taller = BoxStyle {
        size: [px(40.), LengthValue::Auto],
        ..hidden
    };
    let edits = [
        Edit::Style(0, row(250.)),
        Edit::Style(2, taller),
        Edit::Style(0, row(310.)),
    ];
    assert_fresh(page, &edits);
}

/// The item ends wider than its own size, which holds its minimum below the width of its longest
/// word, whether the row shrinks it or not.
#[test]
fn an_edit_shows_in_an_item_whose_size_holds_its_minimum() {
    let page = |width| sized(px(width), LengthValue::Auto);
    for display in KINDS {
        for size in [px(11.), LengthValue::Percent(0.5)] {
            for outer in [Display::Block, Display::Flex, Display::Grid] {
                let mut item = style(display);
                item.flex_basis = px(38.);
                item.size[0] = size;
                let mut row = style(Display::Flex);
                row.size[0] = LengthValue::Percent(0.5);
                let item = node(item, vec![text(style(Display::Block), 5)]);
                let around = node(style(outer), vec![node(row, vec![item])]);
                let edits = [
                    Edit::Text(4, 7),
                    Edit::Style(0, page(88.)),
                    Edit::Style(0, page(44.)),
                    Edit::Text(4, 2),
                    Edit::Style(0, page(60.)),
                    Edit::Text(4, 5),
                    Edit::Style(0, page(44.)),
                ];
                assert_fresh(node(page(44.), vec![around]), &edits);
            }
        }
    }
}

/// A text with a width of its own answers with that width, whatever its words are. Its record holds
/// no limit that the width is over, which would send every edit in it to the row.
#[test]
fn a_row_records_no_limit_that_the_width_of_an_item_is_over() {
    let given = sized(px(100.), LengthValue::Auto);
    let items = [given, style(Display::Block)].map(|s| text(s, 4));
    let row = node(style(Display::Flex), items.into());
    let around = node(style(Display::Block), vec![row]);
    let page = |w| sized(px(w), LengthValue::Auto);
    let edits = [
        Edit::Style(0, page(125.)),
        Edit::Text(3, 2),
        Edit::Text(3, 9),
    ];
    assert_kept(&node(page(200.), vec![around]), &edits);
}

/// The item is wider than its row, so that an edit in it changes the size it shrinks from and lays
/// out the row again. The boxes in it are laid out once then, at the width of the row, whether or
/// not the item has a minimum.
#[test]
fn an_edit_lays_out_the_content_of_an_item_that_fills_its_row_once() {
    let wraps = BoxStyle {
        flex_wrap: FlexWrap::Wrap,
        ..style(Display::Flex)
    };
    let work = [LengthValue::Auto, px(0.)].map(|least| {
        let item = BoxStyle {
            min_size: [least, LengthValue::Auto],
            ..wraps.clone()
        };
        let words =
            (0..12).map(|_| node(style(Display::Flex), vec![text(style(Display::Block), 2)]));
        let around = BoxStyle {
            size: [px(200.), LengthValue::Auto],
            ..wraps.clone()
        };
        let page = node(
            around,
            vec![text(style(Display::Block), 1), node(item, words.collect())],
        );
        let edits = [3, 2, 3, 2].map(|n| Edit::Text(4, n));
        assert_fresh(page, &edits)[0].clone()
    });
    for turn in 2..5 {
        let [automatic, none] = [0, 1].map(|n: usize| work[n][turn]);
        assert!(automatic <= none + 2, "{turn}: {work:?}");
    }
}

/// The outer row reads the least and the most width of the item, and the inner row the most alone.
/// An edit that changes them asks for both at once, and so measures the boxes in the item once.
#[test]
fn an_edit_measures_an_item_that_two_rows_read_once() {
    let words = |n| text(style(Display::Block), n);
    let grows = BoxStyle {
        flex_grow: 1.,
        ..style(Display::Block)
    };
    let boxes = (0..16).map(|_| node(style(Display::Flex), vec![words(2)]));
    let inside = [words(4)].into_iter().chain(boxes).collect();
    let fixed = BoxStyle {
        flex_shrink: 0.,
        ..sized(px(60.), px(10.))
    };
    let inner = vec![node(grows, inside), node(fixed, vec![words(3)])];
    let page = node(row(200.), vec![node(style(Display::Flex), inner)]);
    let work = assert_fresh(page, &[6, 5, 6, 4].map(|n| Edit::Text(3, n)))[0].clone();
    // Measured twice, the boxes cost more than two fifths of the first layout.
    let once = |edit: &u32| edit * 5 <= work[0] * 2;
    assert!(work[1..].iter().all(once), "{work:?}");
}

/// The item's content gave the row its height in one layout, and the last one is at that height.
/// Between them the row laid the item out at another width, which hides neither.
#[test]
fn an_edit_moves_the_height_of_a_row_that_laid_its_item_out_three_times() {
    let words = |n| text(style(Display::Block), n);
    for direction in [FlexDirection::Row, FlexDirection::Column] {
        for height in [LengthValue::Auto, LengthValue::Percent(0.5)] {
            let clipped = BoxStyle {
                overflow: [Overflow::Hidden; 2],
                ..sized(px(60.), height)
            };
            let item = BoxStyle {
                flex_direction: direction,
                size: [LengthValue::Auto, LengthValue::Percent(1.)],
                ..style(Display::Flex)
            };
            let item = node(item, vec![text(clipped, 9), words(4)]);
            let inner = node(style(Display::Flex), vec![item, words(8)]);
            let page = node(style(Display::Flex), vec![inner]);
            assert_fresh(page, &[Edit::Text(3, 2), Edit::Text(3, 9)]);
        }
    }
}

/// Only the row's layouts asked the item's text for the height that measured the item. After an
/// edit that kept the item's size, the general solver took that measure from the cache, and the
/// layout that followed asked the text only for the row's height.
#[test]
fn an_edit_moves_the_height_of_an_item_measured_before_an_edit() {
    let clipped = BoxStyle {
        overflow: [Overflow::Hidden; 2],
        ..sized(px(144.), LengthValue::Percent(1.))
    };
    let columns = |second: f32| {
        let mut s = style(Display::Grid);
        s.grid.columns = [110., second]
            .map(|n| GridTrackSize::Length(px(n)))
            .to_vec();
        s
    };
    let item = node(style(Display::Flex), vec![text(clipped, 1)]);
    let inner = vec![item, text(style(Display::Block), 7)];
    let page = node(columns(210.), vec![node(style(Display::Flex), inner)]);
    let edits = [
        Edit::Style(0, columns(120.)),
        Edit::Text(3, 2),
        Edit::Text(3, 2),
        Edit::Text(4, 1),
        Edit::Text(3, 8),
    ];
    assert_fresh(page, &edits);
}

/// The undone layout of the inner row is one between two that share their records.
#[test]
fn a_rollback_takes_back_the_layouts_between_those_of_a_row() {
    let words = |n| text(style(Display::Block), n);
    let clipped = BoxStyle {
        overflow: [Overflow::Hidden; 2],
        min_size: [px(99.), LengthValue::Auto],
        ..sized(px(144.), LengthValue::Auto)
    };
    let inner = node(style(Display::Flex), vec![text(clipped, 7), words(8)]);
    let column = node(flex(FlexDirection::Column), vec![inner]);
    let outer = node(style(Display::Flex), vec![column, words(9)]);
    let page = node(row(320.), vec![outer]);
    let edits = [
        Edit::Style(0, row(200.)),
        Edit::Text(4, 6),
        Edit::Text(4, 1),
        Edit::Undone(vec![Edit::Text(6, 6)]),
        Edit::Text(4, 1),
    ];
    assert_fresh(page, &edits);
}
