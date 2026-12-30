//! Images that a row stretches to the height they already have.
use super::images::{loaded, UNLOADED};
use super::*;

/// A row as high as an image of a given width stretches it to the height it has. An edit that keeps
/// that height ends in the image, however many boxes the row has. One that changes it shows, and so
/// does one beside the image that makes the row higher.
#[test]
fn an_edit_ends_in_an_image_that_is_as_high_as_its_row() {
    let mut image = sized(px(40.), LengthValue::Auto);
    image.flex_shrink = 0.;
    image.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: true,
    };
    let page = |beside| {
        let image = Node(image.clone(), loaded(4, 2), vec![]);
        let small = || node(sized(px(4.), px(4.)), vec![]);
        let items = core::iter::once(image).chain((0..beside).map(|_| small()));
        block(vec![node(flex(FlexDirection::Row), items.collect())])
    };
    let work = |beside| {
        let edits = [loaded(8, 4), loaded(6, 3), loaded(4, 2)].map(|source| Edit::Text(2, source));
        assert_fresh(page(beside), &edits)[0].clone()
    };
    assert_eq!(work(1)[1..], work(9)[1..]);
    let taller = |height| Edit::Style(3, sized(px(4.), px(height)));
    let edits = [
        Edit::Text(2, loaded(2, 2)),
        taller(60.),
        Edit::Text(2, loaded(8, 2)),
        Edit::Text(2, UNLOADED),
        taller(4.),
        Edit::Text(2, loaded(1, 1)),
    ];
    assert_fresh(page(1), &edits);
    assert_kept(&page(1), &edits);
}
