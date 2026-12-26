//! A wrapping column breaks its line at a height once that is given, and gets wider.
use super::*;

/// A column with a height, which gives each item its own.
fn root(items: Vec<Node>) -> Node {
    let given = BoxStyle {
        size: [px(320.), px(400.)],
        ..column()
    };
    node(given, items)
}

fn row() -> BoxStyle {
    BoxStyle {
        flex_shrink: 0.,
        ..style(Display::Flex)
    }
}

fn limited(s: BoxStyle) -> BoxStyle {
    BoxStyle {
        max_size: [LengthValue::Auto, px(25.)],
        ..s
    }
}

fn wrapping(items: Vec<Node>) -> Node {
    let wraps = BoxStyle {
        flex_wrap: FlexWrap::Wrap,
        flex_shrink: 0.,
        min_size: [LengthValue::Auto, px(0.)],
        ..column()
    };
    node(wraps, items)
}

fn rigid(width: f32, height: f32) -> Node {
    let s = BoxStyle {
        flex_shrink: 0.,
        ..sized(px(width), px(height))
    };
    node(s, vec![])
}

/// The column is 26 high, and breaks once the 25 of the box around it are given.
#[test]
fn a_limit_that_becomes_a_height_breaks_the_line() {
    let around = BoxStyle {
        size: [px(90.), LengthValue::Auto],
        ..limited(row())
    };
    let items = vec![text(style(Display::Block), 2), rigid(200., 10.)];
    let centered = BoxStyle {
        align_items: AlignItems::Center,
        ..row()
    };
    let given = BoxStyle {
        size: [LengthValue::Auto, px(60.)],
        ..column()
    };
    assert_fresh(
        node(centered, vec![node(around, vec![wrapping(items)])]),
        &[Edit::Style(0, given)],
    );
}

/// The edited row keeps its size, and the one around it gives it that as a height all the
/// same. In Chromium the edited row is then 80 wide, for columns of 40 and 20 and a sibling.
#[test]
fn a_row_of_the_same_size_is_asked_for_the_height_it_is_given() {
    let given = BoxStyle {
        size: [LengthValue::Auto, px(60.)],
        ..row()
    };
    let inside = vec![
        wrapping(vec![rigid(40., 16.), rigid(20., 20.)]),
        rigid(20., 20.),
    ];
    let tall = rigid(20., 70.);
    assert_fresh(
        root(vec![node(row(), vec![node(given, inside), tall])]),
        &[Edit::Style(2, limited(row()))],
    );
}

/// The width of a grid in a row follows the height that the row gives it: 60 in Chromium.
#[test]
fn a_grid_around_a_wrapping_column_reads_its_height() {
    let grid = BoxStyle {
        flex_shrink: 0.,
        ..style(Display::Grid)
    };
    let around = node(grid, vec![wrapping(vec![rigid(40., 16.), rigid(20., 20.)])]);
    assert_fresh(
        root(vec![node(row(), vec![around])]),
        &[Edit::Style(1, limited(row()))],
    );
}

/// A search that finds no wrapping column keeps that for every box below, until a turn brings one
/// there or, undone, brings one back.
#[test]
fn a_wrapping_column_is_looked_for_again_in_a_turn_and_after_it_is_undone() {
    type Job = LayoutJob<SimpleTree>;
    let wraps = BoxStyle {
        flex_wrap: FlexWrap::Wrap,
        ..column()
    };
    let picture = BoxStyle {
        aspect_ratio: Some(AspectRatio::new(1., 1.)),
        ..style(Display::Block)
    };
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, style(Display::Block));
    let [outer, aside] = [(); 2].map(|_| tree.insert(Some(root), style(Display::Block)));
    let card = tree.insert(Some(outer), style(Display::Block));
    let first = tree.insert(Some(card), picture.clone());
    let wrapping = tree.insert(Some(aside), wraps.clone());
    let registry = SolverRegistry::new(exact_layout_block::block_factory_with_measured_leaves);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry);
    // The search from the outer box looks into the card.
    let holds =
        |job: &Job| [outer, card].map(|node| holds_wrapping_column(job.tree(), job.arena(), node));
    let undone = |job: &mut Job, change: &dyn Fn(&mut Job), before: bool| {
        assert_eq!(holds(job), [before; 2]);
        job.begin_txn();
        change(job);
        assert_eq!(holds(job), [!before; 2]);
        while job.rollback_txn(&mut Budget::new(u32::MAX)).is_none() {}
        assert_eq!(holds(job), [before; 2]);
    };
    undone(
        &mut job,
        &|job| job.txn_set_style(first, wraps.clone()),
        false,
    );
    undone(&mut job, &|job| job.txn_reparent(wrapping, card, 0), false);
    let add = |job: &mut Job| {
        job.txn_insert(Some(card), wraps.clone());
    };
    undone(&mut job, &add, false);
    job.begin_txn();
    job.txn_reparent(wrapping, card, 0);
    while !job.commit_txn(&mut Budget::new(u32::MAX)) {}
    let to_picture = |job: &mut Job| job.txn_set_style(wrapping, picture.clone());
    undone(&mut job, &to_picture, true);
    undone(&mut job, &|job| job.txn_reparent(wrapping, aside, 0), true);
    let remove = |job: &mut Job| {
        job.txn_remove_begin(wrapping);
        while !job.txn_remove_step() {}
    };
    undone(&mut job, &remove, true);
}

/// The row takes its height from a layout at the 100px that its column offers, where its boxes
/// have a line each at the larger maximum. It is then stretched to 120px, where they share one.
#[test]
fn a_stretched_row_follows_its_height_at_the_width_it_was_offered() {
    let wraps = |direction| BoxStyle {
        flex_wrap: FlexWrap::Wrap,
        ..flex(direction)
    };
    let mut narrow = wraps(FlexDirection::Column);
    narrow.max_size[0] = px(100.);
    let first = text(sized(px(40.), LengthValue::Auto), 2);
    let hidden = text(style(Display::None), 6);
    let row = node(wraps(FlexDirection::Row), vec![first, hidden]);
    let above = node(sized(px(120.), px(10.)), vec![]);
    let root = block(vec![node(narrow, vec![above, row])]);
    let edits = [0.6, 0.9].map(|share| {
        let mut shown = sized(px(70.), LengthValue::Auto);
        shown.max_size[0] = LengthValue::Percent(share);
        Edit::Style(5, shown)
    });
    assert_fresh(root, &edits);
}

/// A text by the widths of its words.
pub struct Uneven(&'static [i32]);
/// At 100px the second has a line more, and their content widths are the same.
pub const UNEVEN: [i32; 2] = [998, 999];
/// As wide as each other on one line. The first cannot break.
pub const UNBROKEN: [i32; 2] = [996, 997];
impl Uneven {
    pub fn of(n: i32) -> Option<Self> {
        let words: [&[i32]; 4] = [&[120], &[40, 40, 40], &[60, 40, 40, 40], &[60, 60, 60]];
        let at = [UNBROKEN, UNEVEN]
            .as_flattened()
            .iter()
            .position(|&uneven| uneven == n)?;
        Some(Self(words[at]))
    }
}
impl MeasureLeaf for Uneven {
    fn natural_block_is_final(&self) -> bool {
        true
    }
    fn baseline_stays_in_box(&self) -> bool {
        false
    }
    fn unwrapped_text(&self) -> Result<Option<[LayoutUnit; 3]>, LeafFailure> {
        Ok(Some([units(self.0.iter().sum()), units(16), units(12)]))
    }
    fn measure(&self, known: [Option<LayoutUnit>; 2]) -> Result<LeafMetrics, LeafFailure> {
        let width = known[0].unwrap_or(units(self.0.iter().sum()));
        let (mut lines, mut used) = (1, 0);
        for word in self.0 {
            if used > 0 && units(used + word) > width {
                (lines, used) = (lines + 1, 0);
            }
            used += word;
        }
        let height = units(16 * lines);
        let mut metrics = LeafMetrics::fixed([width, known[1].unwrap_or(height)]);
        metrics.contributions[1] = MinMaxSizes::fixed(height);
        metrics.baseline = Some(units(12));
        if known[0].is_none() {
            metrics.contributions[0].min_content = units(*self.0.iter().max().unwrap());
        }
        Ok(metrics)
    }
}

/// So does a text whose content widths, and whose lines at the width of 120px, stay as they are.
#[test]
fn a_stretched_text_follows_its_height_at_the_width_it_was_offered() {
    let mut narrow = column();
    narrow.flex_wrap = FlexWrap::Wrap;
    narrow.max_size[0] = px(100.);
    let above = node(sized(px(120.), px(10.)), vec![]);
    let words = text(style(Display::Block), 1);
    let root = block(vec![node(narrow, vec![above, words])]);
    assert_fresh(root, &UNEVEN.map(|words| Edit::Text(3, words)));
}
