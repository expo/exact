//! An absolute grid in a column that goes back into the flow, on a page that breaks its own lines.
use super::*;
use exact_layout_block::BlockFrame;

/// As an absolute box, the grid answers the question that a column as wide as its content asks it
/// next: the column finds a layout of the grid before it knows its own width. A grid that reads a
/// percentage of a height cannot come here, as its absolute layout is kept for the height it read.
#[test]
fn an_absolute_grid_with_a_width_goes_back_into_a_column_as_wide_as_its_content() {
    let flex = |direction| BoxStyle {
        display: Display::Flex,
        flex_direction: direction,
        ..block()
    };
    let grid = BoxStyle {
        display: Display::Grid,
        ..block()
    };
    let mut absolute = grid.clone();
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(30.);

    let mut tree = SimpleTree::default();
    let page = tree.insert(None, block());
    let row = tree.insert(Some(page), flex(FlexDirection::Row));
    let column = tree.insert(Some(row), flex(FlexDirection::Column));
    let node = tree.insert(Some(column), absolute);
    let text = tree.insert(Some(node), block());
    tree.set_text(text, "word".into());
    let registry = registry().with_factory_beside_fast_paths(|q| {
        (q.solver == Solver::Block).then(|| {
            let shaper = Box::new(DeterministicShaper::default());
            let frame = BlockFrame::new(&q.kind).with_font_services(shaper);
            Ok(Box::new(frame) as Box<dyn SolverFrame>)
        })
    });
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry);
    job.set_shaper(Some(Box::new(DeterministicShaper::default())));
    let boxes = |job: &LayoutSession| {
        [row, column, node, text].map(|node| {
            let size = job.arena().get(job.accepted_fragment(node).unwrap()).size;
            [size.width, size.height].map(|side| side.raw() / 64)
        })
    };

    job.begin_txn();
    lay_out(&mut job, page, space(320), true);
    while !job.commit_txn(&mut Budget::new(u32::MAX)) {}
    assert_eq!(boxes(&job), [[320, 0], [0, 0], [30, 16], [64, 16]]);

    job.begin_txn();
    job.txn_set_style(node, grid);
    lay_out(&mut job, page, space(320), true);
    while !job.commit_txn(&mut Budget::new(u32::MAX)) {}
    assert_eq!(boxes(&job), [[320, 16], [64, 16], [64, 16], [64, 16]]);
}
