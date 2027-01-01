//! Underlines at a distance of the app's own. Pango has no attribute for it, so the presenters draw
//! them over the letters, as Pango draws its own.
use super::pango;
use crate::paint::LineLook;
#[cfg(any(feature = "wayland-desktop", feature = "frames"))]
use pangocairo::cairo;
use pangocairo::pango::prelude::FontExt;

pub(crate) fn px(units: i32) -> f64 {
    f64::from(units) / f64::from(pango::SCALE)
}

/// The underline of some bytes of a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Moved {
    start: i32,
    end: i32,
    /// From the baseline to the top of the line, in layout pixels.
    offset: f32,
    /// In RGBA order, or the colour of the whole text. Like the lines of Pango, it is as opaque as
    /// the letters.
    ink: Option<u32>,
}

impl Moved {
    pub fn new(look: &LineLook, bytes: std::ops::Range<u32>, letters: Option<u32>) -> Option<Self> {
        let own = look.inks[0].map(|ink| ink & !255 | letters.map_or(255, |ink| ink & 255));
        Some(Self {
            start: bytes.start as i32,
            end: bytes.end as i32,
            offset: look.offset?,
            ink: own.or(letters),
        })
    }
}

/// A part of an underline in one line of a text, in layout pixels.
pub(crate) struct Stroke {
    pub ink: Option<u32>,
    left: f64,
    right: f64,
    top: f64,
    thickness: f64,
}

impl Stroke {
    /// Add those in a line that starts at `x` and has its baseline at `y`.
    pub fn collect(
        line: &pango::LayoutLine,
        (x, y): (f64, f64),
        moved: &[Moved],
        out: &mut Vec<Self>,
    ) {
        let (start, end) = (line.start_index(), line.start_index() + line.length());
        // Pango reports these ranges from the left end of the layout.
        let left = line.x_ranges(start, end).first().copied().unwrap_or(0);
        for m in moved {
            let (a, b) = (m.start.max(start), m.end.min(end));
            if a >= b {
                continue;
            }
            let runs = line.runs();
            let items = runs.iter().map(|run| run.item());
            let items = items.filter(|i| i.offset() < b && i.offset() + i.length() > a);
            let fonts = items.map(|i| i.analysis().font().metrics(None).underline_thickness());
            let thickness = px(fonts.max().unwrap_or(0));
            for pair in line.x_ranges(a, b).chunks_exact(2) {
                let [from, to] = [pair[0], pair[1]].map(|at| x + px(at - left));
                if from < to {
                    out.push(Self {
                        ink: m.ink,
                        left: from,
                        right: to,
                        top: y + f64::from(m.offset),
                        thickness,
                    });
                }
            }
        }
    }

    /// The left, top, right and bottom edge in whole device pixels.
    pub fn edges(&self, device: impl Fn(f64, f64) -> (f64, f64)) -> [f64; 4] {
        let (left, top) = device(self.left, self.top);
        let (right, bottom) = device(self.right, self.top + self.thickness);
        let thickness = (bottom - top).round().max(1.);
        let top = top.round();
        [left.round(), top, right.round(), top + thickness]
    }

    /// Draw it from the corner `(x, y)` of its control, in the colour that `ctx` has if it has none.
    #[cfg(any(feature = "wayland-desktop", feature = "frames"))]
    pub fn draw(&self, ctx: &cairo::Context, x: f64, y: f64) -> Result<(), cairo::Error> {
        let [left, top, right, bottom] = self.edges(|dx, dy| ctx.user_to_device(x + dx, y + dy));
        ctx.save()?;
        if let Some(ink) = self.ink {
            let [r, g, b, a] = ink.to_be_bytes().map(|n| f64::from(n) / 255.);
            ctx.set_source_rgba(r, g, b, a);
        }
        ctx.identity_matrix();
        ctx.rectangle(left, top, right - left, bottom - top);
        ctx.fill()?;
        ctx.restore()
    }
}
