//! The HTML table model as a grid: the slots of its cells, its tracks and what its parts'
//! sizes mean.
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use crate::placement::Item;
use crate::sizing::TrackFit;
use crate::table_columns::{CellWidths, TableColumns};
use crate::table_rows::{Holder, TableRows};
use crate::tracks::{Contribution, Track};
use crate::{box_geometry::BoxGeometry, GridFrame, MAX_GRID_TRACKS};
use exact_layout::*;
use exact_sort::SmallSort;

/// The most columns a table's grid has. Cells past them share the last one.
pub const MAX_TABLE_COLUMNS: u32 = MAX_GRID_TRACKS as u32;

/// The grid slots a table part covers. No columns means every column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableArea {
    pub row: u32,
    pub rows: u32,
    pub column: u32,
    pub columns: u32,
}

impl TableArea {
    pub fn whole_rows(row: u32, rows: u32) -> Self {
        Self {
            row,
            rows,
            ..Self::default()
        }
    }

    /// Place a part in its table's grid of `columns`. One that covers no row is not laid out.
    pub fn place(self, columns: u32, out: &mut BoxStyle) {
        let at = |n: u32| {
            GridLine::Line(i32::try_from(n.saturating_add(1)).unwrap_or(i32::from(i16::MAX)))
        };
        let inline = if self.columns > 0 {
            let start = self.column.min(MAX_TABLE_COLUMNS - 1);
            let span = self.columns.min(MAX_TABLE_COLUMNS - start);
            [at(start), GridLine::Span(span)]
        } else if columns == 0 {
            [GridLine::Line(1), GridLine::Span(1)]
        } else {
            [GridLine::Line(1), GridLine::Line(-1)]
        };
        let block = [at(self.row), GridLine::Span(self.rows.max(1))];
        out.grid_item.placement = [inline, block];
        if self.rows == 0 {
            out.display = Display::None;
        }
    }
}

/// A cell that reaches rows below its own.
#[derive(Clone, Copy)]
struct Downward {
    start: u32,
    end: u32,
    end_row: u32,
}

/// Assigns slots to the cells of one row group, in document order (HTML §4.9.12.1). A cell
/// skips the slots that cells of earlier rows reach into.
#[derive(Default)]
pub struct TableGroup {
    first_row: u32,
    rows: u32,
    /// The rows started so far.
    started: u32,
    column: u32,
    cursor: usize,
    /// Sorted by start, without cells that another one covers.
    downward: Vec<Downward>,
    /// The current row's own, which only later rows skip.
    next: Vec<Downward>,
    first_end: u32,
}

impl TableGroup {
    pub fn new(first_row: u32, rows: u32) -> Self {
        Self {
            first_row,
            rows,
            first_end: u32::MAX,
            ..Self::default()
        }
    }

    pub fn start_row(&mut self) {
        if !self.next.is_empty() {
            self.merge_next();
        }
        let row = self.started;
        if row >= self.first_end {
            self.downward.retain(|cell| cell.end_row > row);
            let ends = self.downward.iter().map(|cell| cell.end_row);
            self.first_end = ends.min().unwrap_or(u32::MAX);
        }
        self.started += 1;
        self.column = 0;
        self.cursor = 0;
    }

    /// Place the row's next cell. A row span of zero reaches the end of the group.
    pub fn cell(&mut self, columns: u32, rows: u32) -> TableArea {
        while let Some(cell) = self.downward.get(self.cursor) {
            if cell.start > self.column {
                break;
            }
            self.column = self.column.max(cell.end);
            self.cursor += 1;
        }
        let row = self.started - 1;
        let left = self.rows - row;
        let rows = if rows == 0 { left } else { rows.min(left) };
        let start = self.column;
        self.column = start.saturating_add(columns);
        if rows > 1 {
            self.next.push(Downward {
                start,
                end: self.column,
                end_row: row + rows,
            });
        }
        TableArea {
            row: self.first_row + row,
            rows,
            column: start,
            columns,
        }
    }

    fn merge_next(&mut self) {
        for cell in &self.next {
            self.first_end = self.first_end.min(cell.end_row);
        }
        self.downward.append(&mut self.next);
        self.downward
            .small_sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
        self.downward.dedup_by(|cell, prev| {
            let joins = prev.end_row == cell.end_row && prev.end >= cell.start;
            if joins {
                prev.end = prev.end.max(cell.end);
            }
            joins || prev.end >= cell.end && prev.end_row >= cell.end_row
        });
    }
}

/// Give `out` the tracks and the spacing of a table with `columns`. Its cells fill their
/// slots, so the alignment it has for its items does not apply (CSS Align 3 §5.2, §6.2).
/// Spacing separates cells (CSS 2 §17.6.1), so rows in a table without one have none.
pub fn set_table_tracks(columns: u32, spacing: [f32; 2], out: &mut BoxStyle) {
    out.display = Display::Table;
    out.gap = spacing.map(|px| LengthValue::Px(if columns == 0 { 0. } else { px }));
    out.align_items = AlignItems::Stretch;
    out.grid_container.justify_items = GridAlignment::default();
    let count = columns.min(MAX_TABLE_COLUMNS) as usize;
    out.grid.columns = vec![GridTrackSize::Auto; count];
}

/// Set what the sizes of a row, row group or cell mean. The part always fills its slots and
/// its height is a minimum (CSS 2.2 §17.5.3). A cell's inline sizes go to the columns, and
/// those of a row or group have no effect (§17.5.2). A sum of a length and a percentage
/// counts as `auto`, as browsers have it (CSS Values 3 §8.1.3).
pub fn set_part_sizes(part: BoxPart, calc: &CalcTable, out: &mut BoxStyle) {
    let sizes = [&mut out.size, &mut out.min_size, &mut out.max_size];
    for size in sizes.into_iter().flatten() {
        if matches!(size, LengthValue::Calc(_)) && size.reads_basis(calc) {
            *size = LengthValue::Auto;
        }
    }
    out.min_size[1] = core::mem::take(&mut out.size[1]);
    out.max_size[1] = LengthValue::Auto;
    if part != BoxPart::TableCell {
        for size in [&mut out.size, &mut out.min_size, &mut out.max_size] {
            size[0] = LengthValue::Auto;
        }
    }
    out.part = Some(part);
    out.align_self = AlignSelf::Auto;
    out.grid_item.align_self = GridAlignment::default();
    out.grid_item.justify_self = GridAlignment::default();
}

/// The rules for a table's tracks, in place of the grid's (CSS Tables 3 §3.8–3.10).
pub(crate) enum TableTracks {
    Columns(TableColumns),
    Rows(TableRows),
}

impl TableTracks {
    #[cold]
    pub fn new(
        axis: usize,
        count: usize,
        ctx: &StepContext<'_>,
        kind: &QuestionKind,
        geometry: &BoxGeometry,
        again: bool,
    ) -> Box<Self> {
        let style = ctx.tree.style(ctx.node);
        Box::new(if axis == 0 {
            // A table as wide as its `max-content` leaves the percentages out, as in browsers.
            let shares = style.size[0] != LengthValue::Keyword(SizeKeyword::MaxContent)
                && (style.part != Some(BoxPart::NestedTable)
                    || !matches!(kind, QuestionKind::Intrinsic(input) if !input.fits_nested_table));
            Self::Columns(TableColumns::new(count, shares))
        } else {
            // The caption is outside an authored height, and inside the size a parent
            // gives the table (CSS Tables 3 §2.1) or an earlier pass found.
            let given = match kind {
                QuestionKind::Layout(space) | QuestionKind::Measure(space) => space.fixed[1],
                QuestionKind::Intrinsic(_) => None,
            };
            let inside = again || given.is_some();
            // `TableArea::place` hides a row group without a visible row.
            let is_empty_group = |&&child: &&NodeKey| {
                let part = ctx.tree.style(child);
                let group = matches!(
                    part.part,
                    Some(BoxPart::TableHead | BoxPart::TableBody | BoxPart::TableFoot)
                );
                group && part.display == Display::None && in_flow(part)
            };
            let sized = inside
                || !style.size[1].is_auto()
                || !style.min_size[1].is_auto()
                || style.aspect_ratio.is_some();
            let children = ctx.tree.children(ctx.node).iter();
            let empty = children.filter(|_| sized).filter(is_empty_group).count();
            let mut rows = TableRows::new(count, inside, empty);
            rows.in_column = matches!(
                kind,
                QuestionKind::Layout(space) | QuestionKind::Measure(space)
                    if space.fixed[1].is_some() && space.ignore_own_bounds[1]
            ) && !style.has_intrinsic_bounds(1);
            rows.given = given.filter(|_| !again).map(|(height, _)| {
                let height = (height - geometry.edges[1]).max(LayoutUnit::ZERO);
                (height, geometry.repeat_limits[1])
            });
            Self::Rows(rows)
        })
    }

    #[cold]
    pub fn step(&mut self, fit: &mut TrackFit, tracks: &mut [Track]) -> bool {
        match self {
            Self::Columns(columns) => columns.step(fit.gap, fit.basis, fit.min_content, tracks),
            Self::Rows(rows) => {
                if let Some((height, limits)) = rows.given.take() {
                    let captions = rows.captions(fit.gap);
                    let [min, max] = limits;
                    let max = if fit.intrinsic_bounds[1] { min } else { max };
                    fit.set_height((height - captions).max(min).min(max) + captions);
                } else if fit.intrinsic_bounds[1] {
                    fit.set_height(fit.min);
                }
                let done = rows.step(fit.gap, fit.basis.unwrap_or(fit.min), tracks);
                // As in Chromium, what a cell over several rows adds to the shared rows sticks out.
                fit.intrinsic_bounds[0] &= !(done && rows.in_column && rows.content <= fit.min);
                if done && rows.may_leave_height() {
                    fit.keep_below(rows.captions_outside(fit.gap));
                }
                done
            }
        }
    }
}

impl GridFrame {
    /// A top caption covers the table's inline edges and the spacing before the next row.
    /// Deduct that much during track sizing and restore it when laying out the caption.
    pub(super) fn caption_extra(&self, item: Item, axis: usize) -> LayoutUnit {
        if axis == 0 {
            return self.geometry.as_ref().unwrap().edges[0];
        }
        let rows = self.axes[1].as_ref().unwrap();
        if self.range(item, 1).end < rows.count() {
            rows.gap()
        } else {
            LayoutUnit::ZERO
        }
    }

    /// Returns whether the item's height still counts towards a table's rows.
    #[cold]
    pub(crate) fn read_table_item(
        &mut self,
        ctx: &StepContext<'_>,
        axis: usize,
        item: Item,
        contribution: Contribution,
    ) -> Result<bool, UnitDiagnostic> {
        let range = self.range(item, axis);
        let calc = ctx.tree.calc_table();
        let style = ctx.tree.style(item.node);
        let sized = !ctx.tree.style(ctx.node).size[1].is_auto();
        match self.axes[axis].as_mut().unwrap().table.as_deref_mut() {
            Some(TableTracks::Rows(rows)) => {
                if sized && style.part == Some(BoxPart::TableCell) {
                    rows.contents.insert(item.node, contribution.min_content);
                }
                rows.read(range, style, calc)
            }
            Some(TableTracks::Columns(columns)) => {
                if matches!(style.part, None | Some(BoxPart::TableCell)) {
                    let content = MinMaxSizes {
                        min_content: contribution.min_content,
                        max_content: contribution.max_content,
                    };
                    let edges = box_edges(style, None, calc)?[0];
                    columns.cell(range, CellWidths::new(style, content, edges, calc)?);
                } else {
                    columns.caption(contribution.min_content);
                }
                Ok(false)
            }
            None => Ok(true),
        }
    }

    fn table_rows(&self) -> Option<&TableRows> {
        match self.axes[1].as_ref()?.table.as_deref()? {
            TableTracks::Rows(rows) => Some(rows),
            TableTracks::Columns(_) => None,
        }
    }

    /// How far the insets of a part and of the row and row group around it move the part
    /// (CSS Position 3 §3.3). The next child is its fragment.
    #[cold]
    #[inline(never)]
    pub(crate) fn part_shift(
        &mut self,
        ctx: &StepContext<'_>,
        item: Item,
    ) -> Result<LayoutPoint, UnitDiagnostic> {
        let style = ctx.tree.style(item.node);
        let rows = self.range(item, 1);
        let level = match style.part {
            Some(
                BoxPart::TableCaption
                | BoxPart::TableHead
                | BoxPart::TableBody
                | BoxPart::TableFoot,
            ) => 0,
            Some(BoxPart::TableRow) => 1,
            _ => 2,
        };
        let parts = self.table_rows().unwrap();
        let around = parts.around(rows.start, level).next();
        let mut shift = around.map_or_else(LayoutPoint::default, |part| part.shift);
        if style.position == Position::Relative {
            let geometry = self.geometry.as_ref().unwrap();
            // The table's content box counts the spacing at its edges.
            let spacing = |axis: usize| geometry.edges[axis] - geometry.box_edges[axis];
            let inner = self.axes[0].as_ref().unwrap().fit.inner;
            let basis = if level == 0 {
                // The box around caption and table has a height only where its container gives it
                // one (CSS 2 §17.4). For a row group the height by the table's ratio counts too.
                let counts = match &self.kind {
                    QuestionKind::Layout(space) | QuestionKind::Measure(space)
                        if style.part == Some(BoxPart::TableCaption) =>
                    {
                        geometry.definite_block && space.fixed[1].is_some()
                    }
                    _ => geometry.definite_block || ctx.tree.style(ctx.node).aspect_ratio.is_some(),
                };
                let height = geometry.basis[1].filter(|_| counts);
                [
                    Some(inner + spacing(0)),
                    height.map(|height| height + spacing(1)),
                ]
            } else {
                [Some(inner), parts.own_height(rows.start, level == 1)]
            };
            let own = relative_offset(style.inset, basis, geometry.writing, ctx.tree.calc_table())?;
            shift.x = shift.x + own.x;
            shift.y = shift.y + own.y;
        }
        if level < 2
            && style.part != Some(BoxPart::TableCaption)
            && (style.contains_fixed || style.position != Position::Static)
        {
            let at = self.children.len();
            if let Some(TableTracks::Rows(parts)) =
                self.axes[1].as_mut().unwrap().table.as_deref_mut()
            {
                parts.holders[level].push(Holder { rows, at, shift });
            }
        }
        Ok(shift)
    }

    /// The row, or else the row group, that contains a box of that `position` in this `part` of
    /// the table, which has been placed.
    #[cold]
    #[inline(never)]
    pub(crate) fn row_container(
        &self,
        ctx: &StepContext<'_>,
        part: NodeKey,
        position: Position,
    ) -> Option<PositioningContainer> {
        let is_part = |&at: &usize| {
            let placed = self.children.get(at).unwrap();
            ctx.arena.with(placed.fragment, |f| f.node == part)
        };
        let at = (0..self.children.len()).rev().find(is_part)?;
        let row = self.range(self.item(at), 1).start;
        self.table_rows()?.around(row, 2).find_map(|part| {
            let placed = self.children.get(part.at)?;
            ctx.arena.with(placed.fragment, |fragment| {
                let style = ctx.tree.style(fragment.node);
                style
                    .contains_positioned(position)
                    .then(|| PositioningContainer::new(placed.offset, fragment, style))
            })
        })
    }

    /// Whether the table's own height makes a cell higher than its contents. Percentages in
    /// the cell then have a basis, as in the pinned browser.
    pub(crate) fn table_grows_cell(&self, cell: NodeKey, height: LayoutUnit) -> bool {
        self.table_rows()
            .is_some_and(|rows| rows.contents.get(&cell).is_some_and(|v| *v < height))
    }
}
