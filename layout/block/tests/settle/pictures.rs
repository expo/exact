//! What a resize asks the pictures of a grid.
use super::*;
use std::{cell::Cell, rc::Rc};

/// A picture of 40 by 20, and how often it was asked with both of its sizes given, and without.
struct Picture(bool, Rc<Cell<[u32; 2]>>);
impl MeasureLeaf for Picture {
    fn is_picture(&self) -> bool {
        self.0
    }
    fn measure(&self, known: [Option<LayoutUnit>; 2]) -> Result<LeafMetrics, LeafFailure> {
        let mut asked = self.1.get();
        asked[usize::from(known.contains(&None))] += 1;
        self.1.set(asked);
        let mut picture = LeafMetrics::fixed([px(40), px(20)]);
        picture.ratio = Some(2.);
        picture.measure(known)
    }
}

/// What a resize asks the six pictures of a grid of three columns, each in a square or an item.
fn asked(square: bool, is_picture: bool) -> [u32; 2] {
    let (full, square_ratio) = (LengthValue::Percent(1.), Some(AspectRatio::new(1., 1.)));
    let mut image = block();
    image.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: square,
    };
    image.size[0] = full;
    if square {
        image.size[1] = full;
    } else {
        image.aspect_ratio = square_ratio;
    }
    let tile = BoxStyle {
        aspect_ratio: square_ratio,
        ..block()
    };
    let grid = BoxStyle {
        display: Display::Grid,
        grid: GridStyle {
            columns: vec![GridTrackSize::Fr(1.); 3],
            ..Default::default()
        },
        ..block()
    };
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, block());
    let grid = tree.insert(Some(root), grid);
    let asked = Rc::new(Cell::new([0; 2]));
    let mut last = grid;
    for _ in 0..6 {
        let around = match square {
            true => tree.insert(Some(grid), tile.clone()),
            false => grid,
        };
        last = tree.insert(Some(around), image.clone());
        let source: Rc<dyn MeasureLeaf> = Rc::new(Picture(is_picture, asked.clone()));
        tree.set_measured_leaf(last, tree.epoch(last), Some(source))
            .unwrap();
    }
    let mut registry = SolverRegistry::new(exact_layout_block::block_factory_with_measured_leaves);
    exact_layout_grid::register_grid(&mut registry);
    registry.register_measured_leaves();
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry);
    for width in [300, 240] {
        asked.set([0; 2]);
        job.begin_txn();
        lay_out(&mut job, root, space(width), true);
        while !job.commit_txn(&mut Budget::new(u32::MAX)) {}
        job.settle();
        let picture = job.accepted_fragment(last).unwrap();
        let side = px(width / 3);
        let size = job.arena().with(picture, |f| [f.size.width, f.size.height]);
        assert_eq!(size, [side; 2]);
    }
    asked.get()
}

/// The pictures give the columns no width that a resize could change, so none is asked for its
/// natural size again. At a given size a picture is not asked at all; another box may have a
/// baseline.
#[test]
fn a_resize_asks_pictures_only_for_sizes_that_follow_from_theirs() {
    // A debug build lays out each square again, to check the layout that it keeps.
    let checks = if cfg!(debug_assertions) { 6 } else { 0 };
    assert_eq!(asked(true, true), [checks, 0]);
    assert_eq!(asked(true, false), [checks + 6, 0]);
    // The ratio in the style gives the height. The natural size is read once for it.
    assert_eq!(asked(false, true), [0, 6]);
}
