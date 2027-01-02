//! The letters that an app's start draws. The host keeps them in a file, and the next start takes them from it.
use crate::QuickMap;
use exact_uniform_text::{Face, GlyphKey, Mask, rasterize};
use std::sync::{Mutex, PoisonError};

/// The most bytes that a start keeps, which are more than the letters of a few pages.
const MOST: usize = 512 << 10;

/// The letters of the last start, and those that this one has drawn or taken so far.
#[derive(Default)]
struct Kept {
    last: QuickMap<GlyphKey, Option<Mask>>,
    now: Vec<u8>,
    /// Whether the last start did not have one of them.
    new: bool,
}

impl Kept {
    /// Reads what [`Self::end`] gave. Of a file that is damaged it takes the letters before the damage.
    fn read(mut bytes: &[u8]) -> Self {
        let mut kept = Self::default();
        while let Some((words, rest)) = bytes.split_first_chunk::<32>() {
            let word = |at: usize| {
                let word = words[4 * at..].first_chunk().expect("one of eight");
                u32::from_le_bytes(*word)
            };
            let (width, height) = (word(6), word(7));
            let Some((coverage, rest)) = (width as usize)
                .checked_mul(height as usize)
                .and_then(|area| rest.split_at_checked(area))
            else {
                break;
            };
            let key = GlyphKey {
                face: Face::of(word(0)),
                glyph: word(1) as u16,
                size: word(2),
                scale: word(3),
                quarter: (word(1) >> 16) as u8,
            };
            let mask = Mask {
                left: word(4) as i32,
                top: word(5) as i32,
                width,
                height,
                coverage: coverage.to_vec(),
            };
            let drawn = !mask.coverage.is_empty();
            kept.last.insert(key, drawn.then_some(mask));
            bytes = rest;
        }
        kept
    }

    fn letter(&mut self, key: &GlyphKey) -> Option<Mask> {
        let last = self.last.get(key).cloned();
        self.new |= last.is_none();
        let mask = last.unwrap_or_else(|| rasterize(key));
        if self.now.len() < MOST {
            let none = Mask::default();
            let of = mask.as_ref().unwrap_or(&none);
            let glyph = u32::from(key.glyph) | u32::from(key.quarter) << 16;
            let words = [key.face.index(), glyph, key.size, key.scale];
            let at = [of.left as u32, of.top as u32, of.width, of.height];
            let words = words.into_iter().chain(at);
            self.now.extend(words.flat_map(u32::to_le_bytes));
            self.now.extend(&of.coverage);
        }
        mask
    }

    fn end(self) -> Option<Vec<u8>> {
        self.new.then_some(self.now)
    }
}

/// None before the start and after it.
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// Begins a start with the bytes that [`end_start`] gave at an earlier one, or with none.
pub fn begin_start(last: &[u8]) {
    let kept = Kept::read(last);
    *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = Some(kept);
}

/// Ends the start, and gives the bytes of its letters if the last one did not have them all.
pub fn end_start() -> Option<Vec<u8>> {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.take()?.end()
}

/// Draws a letter, or takes it from the last start. A font of the platform can have another number in this one.
pub(crate) fn letter(key: &GlyphKey) -> Option<Mask> {
    if key.face.platform().is_none() {
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kept) = &mut *kept {
            return kept.letter(key);
        }
    }
    rasterize(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(glyph: u16, size: f32) -> GlyphKey {
        GlyphKey {
            face: Face::of(400),
            glyph,
            size: size.to_bits(),
            scale: 2f32.to_bits(),
            quarter: 3,
        }
    }

    #[test]
    fn a_start_takes_the_letters_of_the_last_one() {
        let mut first = Kept::default();
        let drawn: Vec<_> = (0..60).map(|at| first.letter(&key(at, 17.))).collect();
        assert!(drawn.iter().any(Option::is_some) && drawn.iter().any(Option::is_none));
        let file = first.end().expect("All were new");

        let mut next = Kept::read(&file);
        assert_eq!(next.last.len(), 60);
        for (at, mask) in drawn.iter().enumerate().take(50) {
            assert_eq!(next.letter(&key(at as u16, 17.)), *mask);
        }
        assert!(!next.new, "It drew one again");
        // Only what this start used is kept, so that the file does not grow with each one.
        next.letter(&key(1, 18.));
        let file = next.end().expect("One was new");
        assert_eq!(Kept::read(&file).last.len(), 51);
    }

    #[test]
    fn a_start_with_nothing_new_writes_nothing() {
        let mut first = Kept::default();
        first.letter(&key(40, 17.));
        let mut next = Kept::read(&first.end().unwrap());
        next.letter(&key(40, 17.));
        assert_eq!(next.end(), None);
    }

    #[test]
    fn a_damaged_file_gives_the_letters_before_the_damage() {
        let mut first = Kept::default();
        for at in 40..50 {
            first.letter(&key(at, 17.));
        }
        let mut file = first.end().unwrap();
        file.truncate(file.len() - 1);
        assert_eq!(Kept::read(&file).last.len(), 9);
        file.truncate(31);
        assert!(Kept::read(&file).last.is_empty());
        // A size that no file can have.
        file.resize(32, 0);
        file[24..32].fill(0xff);
        assert!(Kept::read(&file).last.is_empty());
    }
}
