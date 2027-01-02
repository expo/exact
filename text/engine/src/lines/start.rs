//! Breaking a line again without the lines before it.
use super::{LayoutUnit, LineJob};

/// Where a line begins.
#[derive(Clone, Copy, Default)]
pub struct LineStart {
    start: usize,
    block: LayoutUnit,
    break_cursor: usize,
}

impl LineJob {
    /// Where the next line begins. Read it between two lines.
    pub fn line_start(&self) -> LineStart {
        LineStart {
            start: self.start,
            block: self.block,
            break_cursor: self.break_cursor,
        }
    }

    /// A job whose next line is the one that begins at `at`.
    pub fn from_line(at: LineStart) -> Self {
        Self {
            start: at.start,
            block: at.block,
            continuation: at.start > 0,
            break_cursor: at.break_cursor,
            ..Self::default()
        }
    }

    /// The next line stays at this block offset, although its first word may no longer
    /// fit beside a float that stands after some of its content.
    pub fn stay(mut self, block: LayoutUnit) -> Self {
        self.block = block;
        self.stays = true;
        self
    }
}
