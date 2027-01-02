//! Images in a row that has no room for them. Each shrinks down to its automatic minimum, which its
//! natural size gives (CSS Flexbox 1 §4.5).
use super::images::{drawing, loaded, video, UNLOADED};
use super::*;

fn image(size: [LengthValue; 2], max_width: LengthValue) -> BoxStyle {
    BoxStyle {
        max_size: [max_width, LengthValue::Auto],
        leaf_sizing: LeafSizing::Replaced {
            ratio_from_host: true,
        },
        ..sized(size[0], size[1])
    }
}

/// Sources of every kind.
const NATURAL: [i32; 6] = [
    UNLOADED,
    loaded(4, 2),
    loaded(40, 4),
    loaded(1, 9),
    drawing(2, 1),
    video(30, 15),
];

/// An image under or over its minimum loads, changes, and goes, beside boxes that shrink or do not.
#[test]
fn a_shrinking_row_follows_the_natural_size_of_its_image() {
    let [auto, all, half] = [
        LengthValue::Auto,
        LengthValue::Percent(1.),
        LengthValue::Percent(0.5),
    ];
    let rigid = BoxStyle {
        flex_shrink: 0.,
        ..sized(px(200.), px(10.))
    };
    let beside: [&dyn Fn() -> Node; 3] = [
        &|| node(rigid.clone(), vec![]),
        &|| text(style(Display::Block), 9),
        &|| block(vec![text(style(Display::Block), 9)]),
    ];
    let widths = [px(250.), px(90.), all];
    for (width, height) in widths
        .into_iter()
        .flat_map(|width| [auto, px(30.), half].map(|height| (width, height)))
    {
        for most in [auto, all] {
            let mut photo = image([width, height], most);
            if most == all {
                photo.box_sizing = BoxSizing::BorderBox;
                photo.padding = [px(7.); 4];
            }
            for (other, align) in beside
                .into_iter()
                .flat_map(|b| [AlignItems::Stretch, AlignItems::FlexStart].map(|a| (b, a)))
            {
                let mut row = flex(FlexDirection::Row);
                row.align_items = align;
                let photo = Node(photo.clone(), NATURAL[1], vec![]);
                let row = node(row, vec![photo, other()]);
                let mut column = flex(FlexDirection::Column);
                if align == AlignItems::Stretch {
                    // That makes the height of the row definite.
                    column.size[1] = px(200.);
                }
                let tree = block(vec![node(column, vec![row])]);
                let mut edits: Vec<_> = NATURAL.map(|source| Edit::Text(3, source)).into();
                edits.extend([Edit::Window(280), Edit::Text(3, NATURAL[2])]);
                edits.extend([Edit::Window(320), Edit::Text(3, NATURAL[1])]);
                assert_fresh(tree, &edits);
            }
        }
    }
}

/// The only image that shrinks gets another source in the first edit, or in the first one after a
/// resize, where the records of the fast path still stand.
#[test]
fn the_only_image_that_shrinks_gets_another_source() {
    let [auto, all] = [LengthValue::Auto, LengthValue::Percent(1.)];
    let rigid = BoxStyle {
        flex_shrink: 0.,
        ..sized(px(200.), px(10.))
    };
    let mut row = flex(FlexDirection::Row);
    row.align_items = AlignItems::FlexStart;
    for (height, most, ratio) in [auto, px(30.)]
        .into_iter()
        .flat_map(|height| [auto, all].map(|most| (height, most)))
        .flat_map(|(height, most)| [false, true].map(|ratio| (height, most, ratio)))
    {
        let mut photo = image([px(250.), height], most);
        if ratio {
            photo.aspect_ratio = Some(AspectRatio::new(1., 1.));
            photo.leaf_sizing = LeafSizing::Replaced {
                ratio_from_host: false,
            };
        }
        for (from, to) in NATURAL
            .into_iter()
            .flat_map(|from| NATURAL.map(|to| (from, to)))
        {
            let photo = Node(photo.clone(), from, vec![]);
            let tree = block(vec![node(
                row.clone(),
                vec![photo, node(rigid.clone(), vec![])],
            )]);
            assert_fresh(tree.clone(), &[Edit::Text(2, to)]);
            assert_fresh(tree, &[Edit::Window(280), Edit::Text(2, to)]);
        }
    }
}

/// An image with a ratio loads and goes while the column around it gets and loses a height, which a
/// percentage of it needs to hold.
#[test]
fn an_image_with_a_ratio_follows_the_height_of_its_column() {
    let auto = LengthValue::Auto;
    let rigid = BoxStyle {
        flex_shrink: 0.,
        ..sized(px(10.), px(200.))
    };
    let sizes = [
        [auto, LengthValue::Percent(0.5)],
        [auto, px(250.)],
        [px(250.), auto],
        [LengthValue::Percent(1.), auto],
        [auto; 2],
    ];
    for (size, align) in sizes
        .into_iter()
        .flat_map(|size| [AlignItems::Stretch, AlignItems::FlexStart].map(|align| (size, align)))
    {
        let mut photo = image(size, auto);
        photo.aspect_ratio = Some(AspectRatio::new(1., 1.));
        photo.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: false,
        };
        let column = |height| BoxStyle {
            align_items: align,
            size: [auto, height],
            ..flex(FlexDirection::Column)
        };
        let photo = Node(photo, UNLOADED, vec![]);
        let inner = node(column(auto), vec![photo, node(rigid.clone(), vec![])]);
        let tree = block(vec![node(flex(FlexDirection::Row), vec![inner])]);
        let [given, free] = [px(300.), auto].map(|height| Edit::Style(2, column(height)));
        let edits = [
            given.clone(),
            free.clone(),
            given.clone(),
            Edit::Text(3, loaded(4, 2)),
            Edit::Text(3, UNLOADED),
            free,
            Edit::Window(280),
            given,
            Edit::Window(320),
        ];
        assert_fresh(tree, &edits);
    }
}
