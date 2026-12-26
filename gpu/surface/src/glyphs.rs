/// The face that a [`Glyphs`] draws with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font<'a> {
    /// A CSS family name, such as `ui-monospace`.
    pub family: &'a str,
    /// From 100 to 900.
    pub weight: u16,
    pub italic: bool,
    /// Pixels for each em.
    pub size: f32,
}

/// The measures of a monospaced font in pixels. Both distances are positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub advance: f32,
    /// From the baseline to the top of a line.
    pub ascent: f32,
    /// From the baseline to the bottom of a line.
    pub descent: f32,
}

/// One drawn cluster.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// Width and height in pixels.
    pub size: [u32; 2],
    /// From the pen to the left edge.
    pub left: i32,
    /// From the baseline up to the top edge.
    pub top: i32,
    pub pixels: Pixels,
}

/// Rows from the top, with no padding between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pixels {
    /// One byte of coverage for each pixel.
    Alpha(Vec<u8>),
    /// Four bytes for each pixel: red, green, blue and alpha, premultiplied.
    Color(Vec<u8>),
}

/// Draws text on the CPU, for a surface that keeps its own glyph atlas.
pub trait Glyphs {
    fn metrics(&mut self, font: &Font<'_>) -> Metrics;
    /// Draws one cluster: the characters that a reader sees as one. None when no font has it.
    fn rasterize(&mut self, cluster: &str, font: &Font<'_>) -> Option<Bitmap>;
}
