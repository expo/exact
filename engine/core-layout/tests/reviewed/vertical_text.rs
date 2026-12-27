//! Vertical text with a percentage height, edited and fresh.
use super::*;
use exact_core::style_ir::literal::{value, Literal};

type Page = Vec<(Option<usize>, &'static str, &'static str)>;

const TEXT: &str = "writing-mode: vertical-rl; height: 50%";
const COLUMN: &str = "display: flex; flex-direction: column";
const WORDS: &str = "one two six ten all";

fn css(declarations: &str) -> StyleSite {
    let rules: Vec<_> = declarations
        .split(';')
        .filter_map(|line| line.split_once(':'))
        .map(|(name, of)| {
            let property = match name.trim() {
                "align-items" => StylePropId::ALIGN,
                "align-self" => StylePropId::ALIGN_SELF,
                "display" => StylePropId::DISPLAY,
                "flex-direction" => StylePropId::FLEX_DIRECTION,
                "flex-grow" => StylePropId::FLEX_GROW,
                "flex-wrap" => StylePropId::WRAP,
                "height" => StylePropId::HEIGHT,
                "max-height" => StylePropId::MAX_HEIGHT,
                "max-width" => StylePropId::MAX_WIDTH,
                "min-width" => StylePropId::MIN_WIDTH,
                "width" => StylePropId::WIDTH,
                "writing-mode" => StylePropId::WRITING_MODE,
                name => panic!("{name}"),
            };
            let of = of.trim();
            let literal = of.parse().map_or(Literal::Str(of), Literal::Number);
            (property, value(property, literal).unwrap())
        })
        .collect();
    site(&rules)
}

fn boxes(s: &CoreSession, ids: &[SlotId]) -> Vec<Rect> {
    ids.iter().map(|&id| rect(s, id)).collect()
}

fn lay_out(page: &Page) -> (CoreSession, Vec<SlotId>) {
    let mut s = session();
    let ids = s
        .turn(|t| {
            let mut ids: Vec<SlotId> = Vec::new();
            for &(parent, text, style) in page {
                let (kind, space) = match (parent, text) {
                    (None, _) => (LayoutKind::Container, Constraints::new(320 * 64, 480 * 64)),
                    (_, "") => (LayoutKind::Container, NONE),
                    _ => (LayoutKind::Text, NONE),
                };
                let parent = parent.map(|p| ids[p]);
                ids.push(t.layout_node(text, parent, kind, space, css(style))?);
            }
            Ok(ids)
        })
        .unwrap();
    (s, ids)
}

/// A row of a grid is as high as the vertical text in it, not as that is wide, also after an
/// edit of the text below: the boxes of Chromium and Firefox.
#[test]
fn an_edit_below_vertical_text_in_a_grid_keeps_its_row() {
    use exact_core_layout::templates::{install, Breadth::Px, Track::Size};
    let mut s = CoreSession::new(1);
    let columns = [(1, vec![Size(Px(40.))])];
    let driver = install(driver_all_without_inline(), columns.into()).unwrap();
    s.set_layout_driver(Some(driver));
    let ids = s
        .turn(|t| {
            let grid = site(&[
                (StylePropId::DISPLAY, StyleValue::Display(Display::Grid)),
                (StylePropId::GRID_COLUMNS, StyleValue::GridTracks(1)),
            ]);
            let space = Constraints::new(320 * 64, 480 * 64);
            let page = t.layout_node("", None, LayoutKind::Container, space, css(""))?;
            let grid = t.layout_node("", Some(page), LayoutKind::Container, NONE, grid)?;
            let mut ids = vec![page];
            for style in ["", "", "writing-mode: vertical-rl", ""] {
                ids.push(t.layout_node("one", Some(grid), LayoutKind::Text, NONE, css(style))?);
            }
            Ok(ids)
        })
        .unwrap();
    s.turn(|t| t.set_text(ids[4], "one two")).unwrap();
    let rows = [(0, 16), (16, 16), (32, 24), (56, 32)].map(|(y, height)| in_px(0, y, 40, height));
    assert_eq!(
        boxes(&s, &ids),
        [&[in_px(0, 0, 320, 88)], &rows[..]].concat()
    );
}

/// CSS Grid 2 §12.1: columns are sized as if a row had its fixed maximum. The lines of vertical
/// text are no longer than that, and the column is as wide as they are. A percentage of its width
/// changes nothing, nor does an edit that adds it or takes it away: Chromium's boxes. In Firefox no
/// row counts, and all columns are 156px wide.
#[test]
fn a_column_is_as_wide_as_vertical_text_in_its_row() {
    use exact_core_layout::templates::{install, Breadth::*, Track::*};
    let vertical = "writing-mode: vertical-rl";
    let narrow = ["max-width: 50%", "width: 50%", "min-width: 10%"]
        .map(|size| format!("{vertical}; {size}").leak() as &str);
    for (row, width, height) in [
        (Size(Auto), 156, 152),
        (Size(Percent(5000)), 156, 76),
        (Size(Percent(15000)), 156, 228),
        (Size(FitPx(100.)), 156, 152),
        (Size(Px(100.)), 164, 100),
        (MinMax(Px(40.), Px(100.)), 164, 100),
        (MinMax(Auto, Px(100.)), 164, 100),
    ] {
        let edits = narrow.iter().flat_map(|&n| [(vertical, n), (n, vertical)]);
        for (before, after) in edits {
            let mut s = CoreSession::new(1);
            let tracks = [(1, vec![Size(Auto); 2]), (2, vec![row])];
            let driver = install(driver_all_without_inline(), tracks.into()).unwrap();
            s.set_layout_driver(Some(driver));
            let ids = s
                .turn(|t| {
                    let grid = site(&[
                        (StylePropId::DISPLAY, StyleValue::Display(Display::Grid)),
                        (StylePropId::GRID_COLUMNS, StyleValue::GridTracks(1)),
                        (StylePropId::GRID_ROWS, StyleValue::GridTracks(2)),
                    ]);
                    let (all, text) = (LayoutKind::Container, LayoutKind::Text);
                    let window = Constraints::new(320 * 64, 600 * 64);
                    let page = t.layout_node("", None, all, window, css(""))?;
                    let grid = t.layout_node("", Some(page), all, NONE, grid)?;
                    let cell = t.layout_node("", Some(grid), all, NONE, css(""))?;
                    let tall = t.layout_node(WORDS, Some(cell), text, NONE, css(before))?;
                    let beside = t.layout_node("one", Some(grid), text, NONE, css(""))?;
                    Ok([cell, tall, beside])
                })
                .unwrap();
            let cells = [
                in_px(0, 0, width, height),
                in_px(width, 0, 320 - width, height),
            ];
            assert_eq!([rect(&s, ids[0]), rect(&s, ids[2])], cells, "{before}");
            s.turn(|t| t.set_layout_style(ids[1], css(after))).unwrap();
            assert_eq!([rect(&s, ids[0]), rect(&s, ids[2])], cells, "{after}");
        }
    }
}

/// The first line of a list, which vertical text is not, gives the baseline for the text beside it,
/// also after an edit further down: Chromium's boxes. Firefox takes the upper edge of the
/// vertical text.
#[test]
fn a_text_beside_a_list_stays_on_its_first_horizontal_line() {
    let row = "display: flex; align-items: baseline";
    let mut page: Page = vec![(None, "", ""), (Some(0), "", row)];
    page.extend([(Some(1), "", "width: 80px"), (Some(1), "one", "")]);
    page.push((Some(2), "", "height: 10px"));
    page.push((Some(2), "one", "writing-mode: vertical-rl"));
    page.extend([(Some(2), "one", ""); 14]);
    let boxes = edited(page, &[(19, "one two six ten", "")]);
    assert_eq!(boxes[3], in_px(80, 34, 24, 16));
}

/// Vertical text that starts a wrapping row gives it its lower edge for a baseline, also after an
/// edit beside it: Chromium's boxes.
#[test]
fn a_text_beside_a_wrapping_row_stays_on_the_edge_of_its_vertical_text() {
    let row = "display: flex; align-items: baseline";
    let wraps = "display: flex; flex-wrap: wrap; width: 100px";
    let vertical = "writing-mode: vertical-rl; align-self: flex-start";
    let mut page: Page = vec![(None, "", ""), (Some(0), "", row)];
    page.extend([(Some(1), "", wraps), (Some(1), "one", "")]);
    page.push((Some(2), "one", vertical));
    page.extend([(Some(2), "", "width: 40px"); 15]);
    page.extend((5..20).map(|item| (Some(item), "one", "")));
    let boxes = edited(page, &[(20, "one two", "")]);
    assert_eq!(boxes[3], in_px(100, 12, 24, 16));
}

/// The boxes of the page after `edits`, each a turn, which are those of a fresh layout.
fn edited(mut page: Page, edits: &[(usize, &'static str, &'static str)]) -> Vec<Rect> {
    let (mut s, ids) = lay_out(&page);
    for &(at, text, style) in edits {
        s.turn(|t| {
            if page[at].1 != text {
                t.set_text(ids[at], text)?;
            }
            t.set_layout_style(ids[at], css(style))
        })
        .unwrap();
        (page[at].1, page[at].2) = (text, style);
        let (fresh, fresh_ids) = lay_out(&page);
        assert_eq!(boxes(&s, &ids), boxes(&fresh, &fresh_ids), "{page:?}");
    }
    boxes(&s, &ids)
}

/// A stretched block has a definite height for the text, and loses it again.
#[test]
fn a_row_that_stretches_a_block_changes_its_vertical_text() {
    let [start, stretch] = [
        "display: flex; align-items: flex-start",
        "display: flex; align-items: stretch",
    ];
    let page = vec![
        (None, "", ""),
        (Some(0), "", start),
        (Some(1), "", "width: 100px"),
        (Some(2), "one", TEXT),
    ];
    edited(page, &[(1, "", stretch), (1, "", start), (1, "", stretch)]);
}

/// Half of the block's maximum, in a row and in a column: 25px in Chromium and Firefox.
#[test]
fn vertical_text_keeps_half_of_a_maximum_when_a_row_becomes_a_column() {
    let page = vec![
        (None, "", COLUMN),
        (Some(0), "", ""),
        (Some(1), "", "display: flex; width: 50%"),
        (
            Some(2),
            "",
            "height: 100%; max-width: 25%; max-height: 50px",
        ),
        (Some(3), WORDS, TEXT),
    ];
    let column = "display: flex; flex-direction: column; max-width: 50%";
    let after = edited(page, &[(2, "", column)]);
    assert_eq!(after[4].height, 25 * 64);
}

/// A row with a height from its content gives none to the text.
#[test]
fn vertical_text_follows_the_text_beside_it_that_makes_the_row() {
    let page = vec![
        (None, "", COLUMN),
        (Some(0), "", "display: flex"),
        (Some(1), "", "width: 100px; height: 25%"),
        (Some(2), "one", TEXT),
        (Some(2), WORDS, ""),
    ];
    edited(page, &[(4, "one", ""), (4, WORDS, "")]);
}

/// A column's height from its content is no basis either, so the page shrinks with the text.
#[test]
fn a_column_shrinks_with_the_vertical_text_in_it() {
    let page = vec![
        (None, "", ""),
        (Some(0), "", COLUMN),
        (Some(1), "", "flex-grow: 1"),
        (Some(2), "one", TEXT),
    ];
    let first = lay_out(&page);
    let before = boxes(&first.0, &first.1);
    let after = edited(page, &[(3, WORDS, TEXT), (3, "one", TEXT)]);
    assert_eq!(after, before);
    assert_eq!(after[3].height, after[2].height);
}
