use crate::MAX_DESCRIPTION_BYTES;
use std::ops::Range;

/// Rows of text that the picture shows, for a screen reader that reads them one by one.
/// Places are in points, as those of [`Input`](crate::Input) are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    /// The rows from the top one on, with a line feed between two of them.
    pub text: String,
    /// How far the first row begins below the top of the canvas. Negative for one that is cut.
    pub top: f32,
    /// The height of a row.
    pub height: f32,
    /// The bytes of `text` that are selected. An empty range is the place of the cursor.
    pub selected: Option<Range<usize>>,
}
impl Rows {
    /// Keeps what every host has room for.
    pub(crate) fn cut(mut self) -> Self {
        let room = self.text.floor_char_boundary(MAX_DESCRIPTION_BYTES);
        self.text.truncate(room);
        let fits = |range: &Range<usize>| self.text.get(range.clone()).is_some();
        self.selected = self.selected.filter(fits);
        self
    }
}
