//! Breaking a line again without the lines before it.
use super::{
    unit, whitespace, Budget, LayoutUnit, Line, LineJob, Measure, Prepared, PreparedCore,
    PreparedRef, Rounding,
};

/// Where a line begins.
#[derive(Clone, Copy, Default)]
pub struct LineStart {
    start: usize,
    block: LayoutUnit,
    break_cursor: usize,
    keeps_places: bool,
}

impl LineStart {
    /// Whether the positioned boxes and empty inlines that begin the line stay beside a float
    /// when the word after them moves below it.
    pub fn keep_places(mut self, keeps: bool) -> Self {
        self.keeps_places |= keeps;
        self
    }
}

impl LineJob {
    /// Where the next line begins. Read it between two lines.
    pub fn line_start(&self) -> LineStart {
        LineStart {
            start: self.start,
            block: self.block,
            break_cursor: self.break_cursor,
            keeps_places: false,
        }
    }

    /// A job whose next line is the one that begins at `at`.
    pub fn from_line(at: LineStart) -> Self {
        Self {
            start: at.start,
            block: at.block,
            keeps_places: at.keeps_places,
            continuation: at.start > 0,
            break_cursor: at.break_cursor,
            ..Self::default()
        }
    }

    /// The next line begins at this block offset.
    pub fn at(mut self, block: LayoutUnit) -> Self {
        self.block = block;
        self
    }

    /// The next line stays at its block offset although its first word may not fit there, and
    /// takes no break from `until` on (`breaks_read`).
    pub fn stay(mut self, until: usize) -> Self {
        self.stays = Some(until);
        self
    }

    /// How many breaks stand up to the end of the last line.
    pub fn breaks_read(&self) -> usize {
        self.break_cursor
    }

    /// Where the empty inlines and positioned boxes end that stay beside a float when the
    /// first word, which ends at the cell `end`, moves below it. None if there are none or a
    /// box around them goes on.
    pub(super) fn leading_positions(&self, p: PreparedRef<'_>, end: usize) -> Option<usize> {
        let count = |stays: &dyn Fn(usize) -> bool| {
            let stay = (self.start..end).take_while(|&i| stays(i)).count();
            self.start + stay
        };
        let cells = &p.flow.cells;
        let place = |i: usize| cells[i].is_place() && p.itemization.context(i).is_none();
        let mut last = count(&|i| cells[i].is_empty_inline());
        if self.keeps_places {
            last = last.max(count(&|i| cells[i].is_undecorated_empty() || place(i)));
        } else if last == 0 {
            last = count(&place);
        }
        if last == self.start {
            return None;
        }
        let mut owner = p.itemization.context(last - 1);
        while let Some(index) = owner {
            let bx = &p.itemization.boxes[index];
            if bx.cells.end > last {
                return None;
            }
            owner = bx.parent;
        }
        Some(last)
    }
}

impl PreparedCore {
    /// The cell after a float at this source offset, if the line that starts at the byte
    /// `line` has content before the float. Removed spaces, empty inlines without edges and
    /// positioned boxes are no content.
    fn float_after_content(&self, line: usize, source: usize) -> (usize, bool) {
        let flow = &self.flow;
        let cells = flow.index(line)..flow.cells.len();
        let end = cells.start
            + flow.cells[cells.clone()]
                .iter()
                .enumerate()
                .take_while(|&(i, _)| flow.source_start(cells.start + i) < source)
                .count();
        let content = (cells.start..end).any(|i| {
            self.is_content(i) || flow.opening_decorations_at(flow.byte(i)).any(|edge| edge)
        });
        (end, content)
    }
    fn is_content(&self, i: usize) -> bool {
        let cell = self.flow.cells[i];
        !(self.collapsible_space(i)
            || cell.is_place()
            || cell.is_undecorated_empty()
            || cell.is_bidi_control())
    }
    /// Whether a line has no text but removed spaces. A tab, a soft hyphen and a directional
    /// mark of the text are text without a glyph.
    pub fn is_blank(&self, line: &Line) -> bool {
        !self.cells(line).any(|i| {
            let cell = self.flow.cells[i];
            let mark = cell.is_bidi_control() && !self.flow.source(i).is_empty();
            mark || !cell.is_atomic() && self.is_content(i)
        })
    }
    /// Whether a line has only removed spaces, empty inlines and positioned boxes.
    pub fn is_bare(&self, line: &Line) -> bool {
        !self.cells(line).any(|i| self.is_content(i))
    }
    fn cells(&self, line: &Line) -> core::ops::Range<usize> {
        self.flow.index(line.bytes.start)..self.flow.index(line.bytes.end)
    }
}

/// A float among the text of a paragraph.
#[derive(Clone, Copy, Debug)]
pub struct FloatPlace {
    pub source: usize,
    /// The widths of all edges of inline boxes that stand before it in the paragraph.
    pub edges: LayoutUnit,
}

impl Prepared {
    /// The widths of what stands before a float on the line that starts at the byte `line`
    /// in this gap: as it is, and without the spaces that a line end here would remove. None
    /// if nothing but removed spaces, empty inlines without edges and positioned boxes does.
    pub fn width_before_float(
        &self,
        line: usize,
        float: FloatPlace,
        gap: (LayoutUnit, LayoutUnit),
        indent: LayoutUnit,
    ) -> Option<[LayoutUnit; 2]> {
        let p = self.as_ref();
        let start = p.flow.index(line);
        let (end, content) = self.float_after_content(line, float.source);
        let before = p.edge_prefix().get(start).copied().unwrap_or(0.);
        if !content && float.edges.to_f64() == before {
            return None;
        }
        let inset = if p.base_at(start) == 1 {
            p.settings.width - gap.1
        } else {
            gap.0
        };
        let mut measure = Measure::new(p, start, inset.to_f64() + indent.to_f64());
        let end = end.max(measure.start);
        // Edges with no cell before the float yet, like an opening one just before it.
        let counted = p.edge_prefix().get(end).copied().unwrap_or(0.);
        let edges = float.edges.to_f64() - counted;
        measure
            .advance_tabs(p, end, &mut Budget::new(u32::MAX))
            .expect("the tab count fits the paragraph index range");
        let mut used = measure.x - measure.origin + p.prefix[end] - p.prefix[measure.settled]
            + edges
            + indent.to_f64();
        let whole = unit(used, Rounding::Trunc);
        let last = (measure.start..end).rev().find(|&i| self.is_content(i));
        for i in last.map_or(measure.start, |i| i + 1)..end {
            if p.collapsible_space(i) {
                let (open, close) = p.edge_width_at(i);
                used -= p.prefix[i + 1] - p.prefix[i] - open - close;
            }
        }
        // A word that could end the line at a soft hyphen is offered with the hyphen.
        let hyphen = last.and_then(|i| p.spaced_hyphens().iter().find(|h| h.cell == i));
        if let Some(hyphen) = hyphen.filter(|h| {
            whitespace::wraps(whitespace::wrapping_mode(&p.styles[p.flow.style(h.cell)]))
        }) {
            used += hyphen.width;
        }
        Some([whole, unit(used, Rounding::Trunc)])
    }
}
