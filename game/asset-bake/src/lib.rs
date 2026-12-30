//! The bake's asset part (LLP 1183.006 B2, B4, B8): it reads a game's `assets/`
//! directory and the description its logic build exported, checks every name
//! against the files, decodes pictures and sounds, and lays out each picture.
//! It writes the records, catalogue, requested facts and ledger. Embedded model
//! pictures have their own records. Only the native tool links the bake.
//!
//! [`bake`] is a function of its inputs: the same files, settings and tool give
//! the same bytes from any directory and on any machine. [`Memo`] holds what an
//! earlier bake made, keyed by the source bytes, settings and format version.

#![forbid(unsafe_code)]
#![allow(clippy::result_large_err)]

mod aseprite;
pub mod astc;
mod bake;
pub mod compress;
mod disk;
pub mod facts;
pub mod layout;
pub mod model_picture;
pub mod settings;
pub mod wav;

pub use bake::{bake, Baked, Inputs, Made, Memo, Named, Work};
pub use disk::{bake_dir, prepare_dir, write_dir, write_dir_between, Prepared, Report};
pub use exact_game_glb::{gltf, inflate, png, Fault, Seed, Seeds};
use std::fmt;

/// What the bake adds to a refusal: the nearest known name, and its file.
pub(crate) trait Placed {
    fn nearest(self, nearest: Option<String>) -> Fault;
    fn at(self, file: impl Into<String>, line: u32) -> Refusal;
}

impl Placed for Fault {
    fn nearest(mut self, nearest: Option<String>) -> Fault {
        if let Some(n) = &nearest {
            self.fix = format!("write `{n}`");
        }
        self.nearest = nearest;
        self
    }

    fn at(self, file: impl Into<String>, line: u32) -> Refusal {
        let file = file.into();
        Refusal {
            file,
            line,
            fault: self,
        }
    }
}

/// A refusal in a file: the file, the line (zero for the file as a whole) and
/// what is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub file: String,
    pub line: u32,
    pub fault: Fault,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fault = &self.fault;
        write!(
            f,
            "{}:{}: {}: {}",
            self.file, self.line, fault.id, fault.message
        )?;
        if let Some(n) = &fault.nearest {
            write!(f, "\n  nearest  `{n}`")?;
        }
        write!(f, "\n  fix  {}", fault.fix)
    }
}

/// The nearest of `known` to `word`: the least edit distance, at most a third of
/// the word's length and at least two, ties broken by name order.
pub fn nearest<'a>(word: &str, known: impl Iterator<Item = &'a str>) -> Option<String> {
    let bound = (word.chars().count() / 3).max(2);
    let mut best: Option<(usize, &str)> = None;
    for k in known {
        let d = distance(word, k);
        if d <= bound && best.is_none_or(|(bd, bk)| (d, k) < (bd, bk)) {
            best = Some((d, k));
        }
    }
    best.map(|(_, k)| k.to_string())
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let here = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != b[j]))
                .min(row[j] + 1)
                .min(here + 1);
            prev = here;
        }
    }
    row[b.len()]
}
