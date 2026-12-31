//! What the host paints itself: a clear sheet of pixels over the page, and one over each dialog and
//! popover. The window gets only the parts of a sheet that differ from the one it shows.
use display::{frame::Drawn, Frame};
use exact_uniform_windows::Patch;

type Boxes = Vec<(u32, (f32, f32))>;

/// The pixels of a sheet, and where something was drawn on them.
struct Painted {
    pixels: Vec<u32>,
    drawn: Drawn,
    size: (u32, u32),
}

#[derive(Default)]
struct Sheet {
    shown: Option<Painted>,
    /// The memory of the sheet before that, for the next one.
    spare: Option<Painted>,
}

/// One storey of a window after a walk.
pub(super) struct Storey {
    /// The boxes below the sheet, each with the place of its left top corner. The page has none.
    pub boxes: Boxes,
    pub changes: Vec<Patch>,
}

#[derive(Default)]
pub(super) struct Sheets {
    /// The lowest first.
    sheets: Vec<Sheet>,
    storeys: Vec<Storey>,
}

impl Sheets {
    pub fn begin(&mut self) {
        self.storeys.clear();
    }

    /// Nothing shows any of the sheets.
    pub fn forget(&mut self) {
        for sheet in &mut self.sheets {
            sheet.shown = None;
        }
    }

    /// Give the frame a clear sheet over `boxes`, and over all that was drawn before.
    pub fn lift(&mut self, frame: &mut Frame, boxes: &[(u32, (f32, f32))]) {
        self.take(frame);
        let at = self.storeys.len();
        if self.sheets.len() == at {
            self.sheets.push(Sheet::default());
        }
        let size = (frame.width, frame.height);
        let spare = self.sheets[at].spare.take();
        frame.pixels = match spare.filter(|spare| spare.size == size) {
            Some(mut spare) => {
                spare.drawn.restore(&mut spare.pixels, 0);
                spare.pixels
            }
            None => clear(size),
        };
        frame.drawn = Drawn::new(size.0, size.1);
        self.storeys.push(Storey {
            boxes: boxes.to_vec(),
            changes: Vec::new(),
        });
    }

    /// The storeys of the walk, which is over. The frame shows nothing then.
    pub fn end(&mut self, frame: &mut Frame) -> Vec<Storey> {
        self.take(frame);
        self.sheets.truncate(self.storeys.len());
        std::mem::take(&mut self.storeys)
    }

    /// Take the pixels of the storey that the walk was at.
    fn take(&mut self, frame: &mut Frame) {
        let at = self.storeys.len();
        let Some(storey) = self.storeys.last_mut() else {
            return;
        };
        let size = (frame.width, frame.height);
        let new = Painted {
            pixels: std::mem::replace(&mut frame.pixels, vec![0]),
            drawn: std::mem::take(&mut frame.drawn),
            size,
        };
        let sheet = &mut self.sheets[at - 1];
        let shown = sheet.shown.take();
        let (same, other) = match shown {
            Some(shown) if shown.size == size => (Some(shown), None),
            other => (None, other),
        };
        drop(other);
        let before = same.unwrap_or_else(|| Painted {
            pixels: clear(size),
            drawn: Drawn::new(size.0, size.1),
            size,
        });
        let changes = new
            .drawn
            .changes(&new.pixels, (&before.drawn, &before.pixels));
        let width = size.0 as usize;
        storey.changes.extend(changes.into_iter().map(|part| {
            let [x, y, w, h] = [part.x, part.y, part.w, part.h].map(|side| side as usize);
            let rows = new.pixels[y * width..].chunks(width).take(h);
            Patch {
                edges: [part.x, part.y, part.x + part.w, part.y + part.h],
                pixels: rows.flat_map(|row| &row[x..x + w]).copied().collect(),
            }
        }));
        sheet.shown = Some(new);
        sheet.spare = Some(before);
    }
}

/// The system gives memory for the pixels that are written.
fn clear((width, height): (u32, u32)) -> Vec<u32> {
    vec![0; width as usize * height as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use display::Rect;

    fn walk(sheets: &mut Sheets, fills: &[&[(i32, u32)]]) -> Vec<Vec<([i32; 4], u32)>> {
        let mut frame = Frame::new(128, 64, 0);
        sheets.begin();
        for (at, fills) in (0..).zip(fills) {
            sheets.lift(&mut frame, &[(at, (0., 0.))]);
            for &(x, colour) in *fills {
                let area = Rect::snap(x as f32, 0., 2., 16.);
                let clip = display::frame::Clip::to(frame.bounds());
                frame.fill(area, [(0, 0); 4], clip, colour);
            }
        }
        let storeys = sheets.end(&mut frame);
        let changes = |storey: Storey| {
            let one = |patch: Patch| {
                assert!(patch.pixels.iter().all(|&pixel| pixel == patch.pixels[0]));
                (patch.edges, patch.pixels[0])
            };
            storey.changes.into_iter().map(one).collect()
        };
        storeys.into_iter().map(changes).collect()
    }

    #[test]
    fn a_window_gets_what_differs_from_the_sheet_that_it_shows() {
        let mut sheets = Sheets::default();
        let (red, blue) = (0xff00_00ff, 0x0000_ffff);
        let red_there = ([0, 0, 2, 16], 0xffff_0000);
        let blue_there = ([4, 0, 6, 16], 0xff00_00ff);
        assert_eq!(walk(&mut sheets, &[&[(0, red)]]), [vec![red_there]]);
        assert_eq!(walk(&mut sheets, &[&[(0, red)]]), [vec![]]);
        let both: &[&[_]] = &[&[(0, red)], &[(4, blue)]];
        assert_eq!(walk(&mut sheets, both), [vec![], vec![blue_there]]);
        // The first sheet clears, and the second goes.
        assert_eq!(walk(&mut sheets, &[&[]]), [vec![([0, 0, 2, 16], 0)]]);
        assert_eq!(walk(&mut sheets, both), [vec![red_there], vec![blue_there]]);
        sheets.forget();
        assert_eq!(walk(&mut sheets, both), [vec![red_there], vec![blue_there]]);
    }
}
