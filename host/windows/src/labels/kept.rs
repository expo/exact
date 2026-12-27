//! The drawn pixels of labels, kept while frames show them.
use super::{lay, words, Ink, Software};
use display::{Frame, Rect};
use std::{collections::HashMap, ops::Range};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::{Direct2D::Common::D2D1_COLOR_F, DirectWrite::IDWriteTextLayout},
};
use windows_numerics::Matrix3x2;

pub(super) struct Drawn {
    /// Held so that no other layout can take its address.
    _layout: IDWriteTextLayout,
    color: D2D1_COLOR_F,
    transform: Matrix3x2,
    /// What was drawn. Its `y` counts from the whole pixel where the layout starts.
    area: Rect,
    /// Premultiplied `0xAARRGGBB`.
    pub pixels: Vec<u32>,
    /// The line of `area` and the part of `pixels` that each run of ink takes, from the top.
    runs: Vec<(i32, Range<usize>)>,
    frame: u64,
}

/// Labels by the address of their layout and their place across. The same text can stand in
/// several columns of one frame.
#[derive(Default)]
pub(super) struct Kept {
    pub labels: HashMap<(usize, u32), Drawn>,
    /// How many pixels `labels` holds.
    size: usize,
}

impl Kept {
    /// Forget what no frame since `recent` drew.
    pub fn begin(&mut self, recent: u64) {
        self.labels.retain(|_, drawn| drawn.frame >= recent);
        self.size = self.labels.values().map(|drawn| drawn.pixels.len()).sum();
    }

    /// Paint the label from its kept pixels, and draw them first if they are missing. Return
    /// false if the label would take more pixels than the frame has left for all of them.
    pub fn paint(
        &mut self,
        software: &mut Software,
        frame: &mut Frame,
        ink: &Ink,
        now: u64,
    ) -> Result<bool> {
        // Glyphs keep their pixels when a label moves down by whole pixels. Across, a new
        // place can round a glyph to another subpixel.
        let top = ink.transform.M32.floor();
        let transform = Matrix3x2 {
            M32: ink.transform.M32 - top,
            ..ink.transform
        };
        let top = top as i32;
        let level = |r: Rect| Rect { y: r.y - top, ..r };
        let seen = level(ink.bounds);
        let place = (ink.layout.as_raw() as usize, transform.M31.to_bits());
        let current = self.labels.get(&place).is_some_and(|drawn| {
            drawn.color == ink.color
                && drawn.transform == transform
                && drawn.area.intersect(seen) == seen
        });
        if !current {
            if let Some(old) = self.labels.remove(&place) {
                self.size -= old.pixels.len();
            }
            let width = ink.whole.w as usize;
            let size = width * ink.whole.h as usize;
            if self.size + size > frame.width as usize * frame.height as usize {
                return Ok(false);
            }
            let mut pixels = vec![0; size];
            software.rows(ink, ink.whole, |x, y, row| {
                let start = (y - ink.whole.y) as usize * width + (x - ink.whole.x) as usize;
                for (kept, drawn) in pixels[start..].iter_mut().zip(words(row)) {
                    *kept = drawn;
                }
            })?;
            let runs = runs(&pixels, width);
            self.size += size;
            let drawn = Drawn {
                _layout: ink.layout.clone(),
                color: ink.color,
                transform,
                area: level(ink.whole),
                pixels,
                runs,
                frame: now,
            };
            self.labels.insert(place, drawn);
        }
        let drawn = self.labels.get_mut(&place).unwrap();
        drawn.frame = now;
        let area = drawn.area;
        for (line, run) in &drawn.runs {
            let x = area.x + run.start as i32 - line * area.w;
            let row = drawn.pixels[run.clone()].iter().copied();
            lay(frame, ink, x, area.y + top + line, row);
        }
        Ok(true)
    }
}

/// Where each line of `pixels` has ink, in blocks of eight, because a run costs more to start than
/// a few clear pixels cost to blend.
fn runs(pixels: &[u32], width: usize) -> Vec<(i32, Range<usize>)> {
    let mut runs: Vec<(i32, Range<usize>)> = Vec::new();
    for (line, row) in (0..).zip(pixels.chunks_exact(width)) {
        let mut end = line as usize * width;
        for block in row.chunks(8) {
            let start = end;
            end += block.len();
            if block.iter().fold(0, |all, ink| all | ink) == 0 {
                continue;
            }
            match runs.last_mut() {
                Some((last, run)) if *last == line && run.end == start => run.end = end,
                _ => runs.push((line, start..end)),
            }
        }
    }
    runs
}
