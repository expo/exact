//! What the host paints itself: a clear sheet of pixels over the page, and one over each dialog and
//! popover. The window gets only the parts of a sheet that differ from the one it shows.
use display::{frame::Drawn, Frame, Rect};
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
    /// By how many device pixels it blurs all that is under it, or 0.
    pub blur: f32,
    /// The boxes below the sheet, each with the place of its left top corner. The page has none.
    pub boxes: Boxes,
    pub changes: Vec<Patch>,
    /// The nodes of those boxes that are over something on the sheet, and where each is.
    pub raised: Vec<(u32, Rect)>,
}

#[derive(Default)]
pub(super) struct Sheets {
    /// The lowest first.
    sheets: Vec<Sheet>,
    storeys: Vec<Storey>,
    /// Where the host has painted something on the sheet that the walk is at.
    painted: Vec<Rect>,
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
            blur: 0.,
            boxes: boxes.to_vec(),
            changes: Vec::new(),
            raised: Vec::new(),
        });
        self.painted.clear();
    }

    /// Give the frame a clear sheet over all that was drawn before, which is blurred by so many device pixels.
    pub fn blur(&mut self, frame: &mut Frame, by: f32) {
        self.lift(frame, &[]);
        self.storeys.last_mut().expect("the new one").blur = by;
    }

    /// The host paints something in a part of the sheet.
    pub fn paint(&mut self, seen: Rect) {
        if !seen.is_empty() {
            self.painted.push(seen);
        }
    }

    /// A node that the renderer draws shows in a part of the page. `hides` is whether it hides all that is under it
    /// there, which the walk then takes from the sheet.
    pub fn show(&mut self, node: u32, seen: Rect, hides: bool) {
        let Some(storey) = self.storeys.last_mut().filter(|_| !seen.is_empty()) else {
            return;
        };
        let meets = |other: &Rect| !other.intersect(seen).is_empty();
        if storey.raised.iter().any(|(_, other)| meets(other)) {
            storey.raised.push((node, seen));
        } else if hides {
            self.painted.retain(|other| other.intersect(seen) != *other);
        } else if self.painted.iter().any(meets) {
            storey.raised.push((node, seen));
        }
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

    #[test]
    fn a_node_over_what_the_host_paints_is_raised_with_what_is_over_it() {
        let mut frame = Frame::new(128, 64, 0);
        let mut sheets = Sheets::default();
        let at = |x: i32| Rect::snap(x as f32, 0., 10., 10.);
        sheets.begin();
        sheets.lift(&mut frame, &[]);
        sheets.show(1, at(0), false);
        sheets.paint(at(0));
        sheets.paint(at(40));
        sheets.show(2, at(10), false);
        sheets.show(3, at(5), false);
        // This hides what the host painted under it.
        sheets.show(4, at(40), true);
        sheets.show(5, at(45), false);
        // This is over a node that is raised.
        sheets.show(6, at(12), true);
        // A dialog is over all of them.
        sheets.lift(&mut frame, &[]);
        sheets.show(7, at(0), false);
        let storeys = sheets.end(&mut frame).into_iter();
        let raised = storeys.map(|it| it.raised.iter().map(|(node, _)| *node).collect::<Vec<_>>());
        assert_eq!(raised.collect::<Vec<_>>(), [vec![3, 6], vec![]]);
    }
}
