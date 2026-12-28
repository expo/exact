//! Edits in and beside boxes that are as wide as their content, as buttons are.
use super::*;

const KINDS: [Display; 3] = [Display::Block, Display::Flex, Display::Grid];

fn fitted(display: Display) -> BoxStyle {
    let mut s = style(display);
    s.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
    s.min_size = [px(100.), px(24.)];
    s.padding = [px(4.); 4];
    s
}

fn column(width: f32) -> BoxStyle {
    let mut s = sized(px(width), LengthValue::Auto);
    s.display = Display::Flex;
    s.flex_direction = FlexDirection::Column;
    s
}

fn block(width: f32) -> BoxStyle {
    sized(px(width), LengthValue::Auto)
}

const FLOWS: [fn(f32) -> BoxStyle; 2] = [column, block];

/// Cards of a text, a button and a text. The first button has the index 3, its title the 4.
fn page(outer: BoxStyle, button: &BoxStyle, cards: usize) -> Node {
    let words = |n| text(style(Display::Block), n);
    let card = || {
        let button = node(button.clone(), vec![words(2)]);
        node(style(outer.display), vec![words(3), button, words(1)])
    };
    let mut cards: Vec<_> = (0..cards).map(|_| card()).collect();
    for card in &mut cards {
        card.0.flex_direction = outer.flex_direction;
    }
    node(outer, cards)
}

#[test]
fn an_edit_shows_in_a_button_that_is_as_wide_as_its_title() {
    let [unbroken, broken] = wrapping_columns::UNBROKEN;
    for display in KINDS {
        let button = fitted(display);
        let mut widest = button.clone();
        widest.size[0] = LengthValue::Keyword(SizeKeyword::MaxContent);
        let mut automatic = button.clone();
        automatic.size[0] = LengthValue::Auto;
        for flow in FLOWS {
            let width = |w| Edit::Style(0, flow(w));
            let edits = [
                Edit::Text(4, 5),
                Edit::Text(4, 1),
                width(90.),
                Edit::Text(4, 7),
                Edit::Text(4, unbroken),
                width(320.),
                Edit::Text(4, broken),
                Edit::Style(3, widest.clone()),
                Edit::Text(4, 9),
                width(60.),
                Edit::Text(4, 2),
                Edit::Style(3, automatic.clone()),
                Edit::Text(4, 6),
                Edit::Style(3, button.clone()),
                Edit::Text(2, 7),
                Edit::Text(4, 3),
            ];
            assert_fresh(page(flow(200.), &button, 3), &edits);
        }
    }
}

/// The room is narrower than the one word of the title, which an edit breaks: its widest line stays.
#[test]
fn an_edit_shows_in_a_button_as_wide_as_its_longest_word() {
    let [unbroken, broken] = wrapping_columns::UNBROKEN;
    for display in KINDS {
        for flow in FLOWS {
            let mut button = fitted(display);
            button.min_size = [LengthValue::Auto; 2];
            let edits = [unbroken, broken, unbroken].map(|title| Edit::Text(4, title));
            assert_fresh(page(flow(60.), &button, 3), &edits);
        }
    }
}

/// In one turn the card's padding leaves less than the title's one word, then all the room, then
/// less again. The button keeps its layout, but only in the narrow card does its least width count.
#[test]
fn an_edit_shows_in_a_button_that_stood_while_its_room_changed() {
    let [unbroken, broken] = wrapping_columns::UNBROKEN;
    for display in KINDS {
        for flow in FLOWS {
            let mut button = fitted(display);
            button.min_size = [LengthValue::Auto; 2];
            let card = |padding| {
                let mut s = style(flow(320.).display);
                s.flex_direction = FlexDirection::Column;
                s.padding[1] = px(padding);
                Edit::Style(1, s)
            };
            let edits = [
                Edit::Text(4, unbroken),
                Edit::Together(vec![card(290.), card(0.), card(290.)]),
                Edit::Text(4, broken),
            ];
            assert_fresh(page(flow(320.), &button, 3), &edits);
        }
    }
}

/// The room changes and the button does not: only the boxes around it are laid out again.
#[test]
fn a_resize_that_keeps_the_width_of_a_button_leaves_it_as_it_is() {
    for display in KINDS {
        for flow in FLOWS {
            let work = |button: &BoxStyle| {
                let edits = [300., 280., 310.].map(|w| Edit::Style(0, flow(w)));
                assert_fresh(page(flow(320.), button, 20), &edits)[0][2..].to_vec()
            };
            let mut given = fitted(display);
            given.size[0] = px(108.);
            assert_eq!(work(&fitted(display)), work(&given), "{display:?}");
        }
    }
}

/// A title of one or two words is narrower than the least width of the button.
#[test]
fn an_edit_that_keeps_the_width_of_a_button_stays_in_it() {
    for display in KINDS {
        for flow in FLOWS {
            let work = |cards| {
                let edits = [1, 2, 1, 2].map(|n| Edit::Text(4, n));
                let page = page(flow(320.), &fitted(display), cards);
                assert_fresh(page, &edits)[0][1..].to_vec()
            };
            assert_eq!(work(2), work(20), "{display:?}");
        }
    }
}

/// A card holds a box as wide as its content, and that another one. An edit beside them costs what
/// it does where the inner one has no width of its own. An edit in the inner one asks it for that
/// width too.
#[test]
fn an_edit_costs_no_more_where_a_box_as_wide_as_its_content_holds_another() {
    let words = |n| text(style(Display::Block), n);
    for display in KINDS {
        let work = |width: LengthValue, edits: [Edit; 2]| {
            let mut inner = fitted(display);
            inner.size[0] = width;
            let mut outer = fitted(Display::Block);
            outer.min_size = [LengthValue::Auto; 2];
            let card = |_| {
                let inner = node(inner.clone(), vec![words(4)]);
                let outer = node(outer.clone(), vec![inner, words(1)]);
                node(style(Display::Block), vec![words(3), outer])
            };
            let page = node(block(320.), (0..4).map(card).collect());
            assert_fresh(page, &edits)[0][1..].to_vec()
        };
        for keyword in [SizeKeyword::FitContent, SizeKeyword::MaxContent].map(LengthValue::Keyword)
        {
            let beside = |width| work(width, [Edit::Text(2, 9), Edit::Text(8, 9)]);
            assert_eq!(beside(keyword.clone()), beside(LengthValue::Auto));
            let inside = |width| work(width, [Edit::Text(5, 6), Edit::Text(11, 2)]);
            let (fitted, automatic) = (inside(keyword), inside(LengthValue::Auto));
            if display != Display::Grid {
                assert!(fitted[0] <= automatic[0] + 4, "{fitted:?} {automatic:?}");
                assert!(fitted[1] <= automatic[1] + 4, "{fitted:?} {automatic:?}");
            }
        }
    }
}

/// A box may be no narrower than its longest word and no wider than its text on one line.
#[test]
fn an_edit_shows_in_a_box_whose_content_limits_its_width() {
    for display in KINDS {
        for keyword in [SizeKeyword::MinContent, SizeKeyword::MaxContent] {
            for limits in [[true, false], [false, true]] {
                let mut inner = style(display);
                if limits[0] {
                    inner.min_size[0] = LengthValue::Keyword(keyword);
                }
                if limits[1] {
                    inner.max_size[0] = LengthValue::Keyword(keyword);
                }
                let words = text(style(Display::Block), 3);
                let page = node(
                    block(30.),
                    vec![node(inner, vec![words]), text(style(Display::Block), 1)],
                );
                let edits = [
                    Edit::Text(2, 6),
                    Edit::Style(0, block(200.)),
                    Edit::Text(2, 2),
                ];
                assert_fresh(page, &edits);
            }
        }
    }
}

/// At `max-content` a row is as wide for a box around it that takes its least width as it is for
/// any other, also where a turn that was undone has measured the row's own least width.
#[test]
fn a_box_of_its_least_width_follows_a_row_of_max_content_width() {
    let keyword = |display, keyword| {
        let mut s = style(display);
        s.size[0] = LengthValue::Keyword(keyword);
        s
    };
    for levels in [0, 1, 4] {
        let words = || text(style(Display::Block), 1);
        let row = keyword(Display::Flex, SizeKeyword::MaxContent);
        let row = node(row, vec![words(), words()]);
        let held = (0..levels).fold(row, |inner, _| node(style(Display::Block), vec![inner]));
        let least = keyword(Display::Block, SizeKeyword::MinContent);
        let page = node(style(Display::Block), vec![node(least, vec![held])]);
        let [first, second] = [3, 4].map(|n| levels + n);
        let edits = [
            Edit::Text(second, 2),
            Edit::Undone(vec![Edit::Text(first, 2)]),
            Edit::Text(first, 3),
            Edit::Text(second, 1),
        ];
        assert_fresh(page, &edits);
    }
}

/// 0 page > { 1 row > { 2 field > 3 text, 4 field > 5 text, 6 button > 7 box > 8 image }, 9 text }
/// The row shrinks its fields, and the box is as wide as the image in it.
#[test]
fn a_resize_costs_no_more_after_an_edit_in_a_box_as_wide_as_its_content() {
    let resize = |width| Edit::Style(0, block(width));
    let image = |width, height| Edit::Text(8, images::loaded(width, height));
    let work = |around: LengthValue, sides: LengthValue, edits: &[Edit]| {
        let words = |n| text(style(Display::Block), n);
        let mut picture = sized(sides.clone(), sides);
        picture.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: true,
        };
        let icon = Node(picture, images::loaded(2, 2), vec![]);
        let mut field = style(Display::Flex);
        field.size = [px(300.), px(32.)];
        let field = || node(field.clone(), vec![words(2)]);
        let mut button = column(20.);
        button.align_items = AlignItems::Center;
        button.size = [LengthValue::Auto, px(32.)];
        let button = node(
            button,
            vec![node(sized(around, LengthValue::Auto), vec![icon])],
        );
        let row = row(vec![field(), field(), button]);
        assert_fresh(node(block(300.), vec![row, words(9)]), edits)[0].clone()
    };
    for sides in [px(20.), LengthValue::Auto] {
        let edits = [
            resize(290.),
            image(3, 3),
            resize(280.),
            resize(270.),
            Edit::Text(9, 11),
            image(1, 2),
            resize(260.),
            Edit::Together(vec![image(4, 1), resize(250.)]),
            resize(240.),
        ];
        let [fitted, given] = [LengthValue::Auto, px(20.)].map(|width| {
            let all = work(width, sides.clone(), &edits);
            [all[3], all[4], all[7], all[9]]
        });
        assert!(
            (0..4).all(|turn| fitted[turn] <= given[turn] + 6),
            "{fitted:?} boxes and questions, {given:?} in a box of a given width"
        );
    }
}

/// 0 page > 1 block > 2 row > 3 box > 4 text. The box is as wide as its text, and the text of one
/// line is as high at any width.
#[test]
fn an_edit_of_a_text_widens_the_box_as_wide_as_it() {
    let words = text(style(Display::Block), 3);
    let row = row(vec![node(style(Display::Block), vec![words])]);
    let root = node(block(300.), vec![node(style(Display::Block), vec![row])]);
    let edits = [5, 4, 2, 6, 1].map(|n| Edit::Text(4, n));
    assert_fresh(root, &edits);
}
