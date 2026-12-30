//! Edits and resizes that take a word across the width of its box. The overflow is Chromium's.
use super::*;

/// The source of a text of one word a line, this wide and 16 high, with a line more for each 1000.
pub const WORD: i32 = 4_000_000;

pub struct Word(pub i32);
impl MeasureLeaf for Word {
    fn natural_block_is_final(&self) -> bool {
        true
    }
    fn text_can_overflow(&self) -> bool {
        true
    }
    fn measure(&self, known: [Option<LayoutUnit>; 2]) -> Result<LeafMetrics, LeafFailure> {
        MEASURED.set(MEASURED.get() + 1);
        let (line, height) = (units(self.0 % 1000), units(16 * (1 + self.0 / 1000)));
        let mut metrics =
            LeafMetrics::fixed([known[0].unwrap_or(line), known[1].unwrap_or(height)]);
        metrics.contributions[1] = MinMaxSizes::fixed(height);
        metrics.widest_line = line;
        Ok(metrics)
    }
}

/// How far the root's content reaches to the right after each edit.
fn reaches(root: &Node, edits: &[Edit]) -> Vec<i32> {
    let (after, _) = turns(&in_width(320), root, edits, Lay::Edited);
    let reach = |boxes: &Boxes| boxes[0].3 .0.width.raw() / 64;
    after.iter().map(reach).collect()
}

/// Boxes of each kind around a box of 100 at the right edge, whose text fills it.
fn around(clips: bool) -> [Node; 5] {
    let mut held = sized(px(100.), LengthValue::Auto);
    held.margin[3] = px(220.);
    if clips {
        held.overflow = [Overflow::Hidden; 2];
    }
    let mut lifted = style(Display::Block);
    lifted.position = Position::Absolute;
    lifted.inset[3] = px(0.);
    lifted.size[0] = LengthValue::Percent(1.);
    let kinds = [
        (style(Display::Block), style(Display::Block)),
        (column(), style(Display::Block)),
        (flex(FlexDirection::Row), {
            let mut fills = style(Display::Block);
            (fills.flex_grow, fills.flex_basis) = (1., px(0.));
            fills.min_size[0] = px(0.);
            fills
        }),
        (grid(Display::Grid, 1), style(Display::Block)),
        (
            BoxStyle {
                position: Position::Relative,
                size: [LengthValue::Auto, px(16.)],
                ..style(Display::Block)
            },
            lifted,
        ),
    ];
    kinds.map(|(outer, own)| {
        let inner = node(outer, vec![text(own, WORD + 60)]);
        node(style(Display::Block), vec![node(held.clone(), vec![inner])])
    })
}

#[test]
fn a_word_that_no_longer_fits_reaches_past_the_boxes_around_it() {
    let edits = [130, 60, 150, 140, 90].map(|w| Edit::Text(3, WORD + w));
    for root in around(false) {
        assert_eq!(reaches(&root, &edits), [320, 350, 320, 370, 360, 320]);
        assert_fresh(root, &edits);
    }
}

#[test]
fn a_box_narrower_than_a_word_shows_the_rest_of_it() {
    let edits = [40., 80., 50., 60.].map(|width| {
        let mut held = sized(px(width), LengthValue::Auto);
        held.margin[3] = px(300.);
        Edit::Style(1, held)
    });
    for root in around(false) {
        assert_eq!(reaches(&root, &edits), [320, 360, 380, 360, 360]);
        assert_fresh(root, &edits);
    }
}

/// Boxes of each kind around a text that is at most 20 high, in one that scrolls and so reads its lines.
fn low() -> [Node; 5] {
    let fixed = sized(px(100.), px(20.));
    let free = sized(px(100.), LengthValue::Auto);
    let mut cut = free.clone();
    cut.min_size[1] = px(0.);
    let within = |mut outer: BoxStyle| {
        outer.size[1] = px(20.);
        outer
    };
    let mut row = grid(Display::Grid, 1);
    row.grid.rows = vec![GridTrackSize::Length(px(20.))].into();
    [
        (style(Display::Block), fixed.clone()),
        (within(column()), cut),
        (within(flex(FlexDirection::Row)), free),
        (row, sized(px(100.), LengthValue::Percent(1.))),
        (flex(FlexDirection::Row), fixed),
    ]
    .map(|(outer, own)| {
        let mut scrolls = style(Display::Block);
        scrolls.overflow = [Overflow::Auto; 2];
        node(scrolls, vec![node(outer, vec![text(own, WORD + 60)])])
    })
}

/// A text shorter than its lines shows them below, from the first edit that gives it more on.
#[test]
fn a_text_that_outgrows_its_height_reaches_below() {
    let edits = [2060, 60, 1060, 3060, 90].map(|w| Edit::Text(2, WORD + w));
    for root in low() {
        let (after, _) = turns(&in_width(320), &root, &edits, Lay::Edited);
        let below = after.iter().map(|b| b[1].3 .0.height.raw() / 64);
        assert_eq!(below.collect::<Vec<_>>(), [20, 48, 20, 32, 64, 20]);
        assert_fresh(root, &edits);
    }
}

/// A box that clips takes the change in: the boxes above it cost nothing, however many they are.
#[test]
fn a_longer_word_changes_nothing_above_a_box_that_clips() {
    let edits = [130, 60, 150].map(|w| Edit::Text(3, WORD + w));
    let deep = |root: Node, levels: usize| {
        (0..levels).fold(root, |inner, _| node(style(Display::Block), vec![inner]))
    };
    for root in around(true) {
        assert_eq!(reaches(&root, &edits), [320; 4]);
        assert_fresh(root.clone(), &edits);
        let work = [2, 40].map(|levels| {
            let edits = [130, 60, 150].map(|w| Edit::Text(3 + levels, WORD + w));
            let [whole, _] = assert_fresh(deep(root.clone(), levels), &edits);
            whole[1..].to_vec()
        });
        assert_eq!(work[0], work[1]);
    }
}
