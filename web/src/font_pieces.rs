//! Split one face by script, so that a page downloads only the scripts it draws. Each piece is
//! an `@font-face` rule with a [`unicode-range`](https://www.w3.org/TR/css-fonts-4/#unicode-range-desc).

use read_fonts::{
    collections::IntSet,
    types::{NameId, Tag},
    FontRef, TableProvider as _,
};
use skera::{subset_font, Plan, SubsetFlags};
use std::{collections::BTreeSet, fmt::Write as _};

type Ranges = &'static [(u32, u32)];

/// The first piece: the letters of every Latin alphabet and the signs common to all text. Letters
/// from two files are not kerned, so the alphabets stay together: "Tę" and "Từ" need it.
const LATIN: Ranges = &[
    (0x00, 0x2ff),
    (0x1d00, 0x1dbf),
    (0x1e00, 0x1eff),
    (0x2000, 0x206f),
    (0x20a0, 0x20cf),
    (0x2100, 0x214f),
    (0x2190, 0x2193),
    (0x2212, 0x2212),
    (0x2248, 0x2248),
    (0x2260, 0x2260),
    (0x2264, 0x2265),
    (0x2c60, 0x2c7f),
    (0xa720, 0xa7ff),
    (0xab30, 0xab6f),
    (0xfb00, 0xfb06),
    (0xfeff, 0xfeff),
    (0xfffd, 0xfffd),
];

/// The pieces with a fixed range. No two ranges here or in `LATIN` overlap.
const SCRIPTS: [(&str, Ranges); 2] = [
    ("greek", &[(0x370, 0x3ff), (0x1f00, 0x1fff)]),
    (
        "cyrillic",
        &[
            (0x400, 0x52f),
            (0x1c80, 0x1c8f),
            (0x2de0, 0x2dff),
            (0xa640, 0xa69f),
            (0x1e030, 0x1e08f),
        ],
    ),
];

/// Combining marks and joiners. A browser draws a letter and its mark from one file, so every
/// piece has them.
const SHARED: Ranges = &[(0x300, 0x36f), (0x200c, 0x200d), (0x25cc, 0x25cc)];

/// A script with fewer characters travels in the first piece: a file of its own saves less
/// than its request costs.
const FEW: usize = 24;

/// The tables that a piece keeps, and those that a browser does not need. A face with any other,
/// such as color layers or `CFF ` outlines, stays whole.
const KEPT: [&[u8; 4]; 23] = [
    b"head", b"hhea", b"maxp", b"OS/2", b"hmtx", b"cmap", b"cvt ", b"fpgm", b"prep", b"glyf",
    b"loca", b"name", b"post", b"gasp", b"GDEF", b"GPOS", b"GSUB", b"HVAR", b"MVAR", b"STAT",
    b"avar", b"fvar", b"gvar",
];
const UNNEEDED: [&[u8; 4]; 7] = [
    b"DSIG", b"FFTM", b"LTSH", b"TTFA", b"VDMX", b"hdmx", b"meta",
];

pub(crate) struct Piece {
    /// What the file name adds to the name of the face. Empty for the first piece.
    pub name: &'static str,
    /// The value of `unicode-range`.
    pub range: String,
    pub sfnt: Vec<u8>,
}

fn has(ranges: Ranges, c: u32) -> bool {
    ranges
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&c))
}

fn css(ranges: impl IntoIterator<Item = (u32, u32)>) -> String {
    let mut out = String::new();
    for (first, last) in ranges {
        let comma = if out.is_empty() { "" } else { "," };
        write!(out, "{comma}U+{first:X}").unwrap();
        if last > first {
            write!(out, "-{last:X}").unwrap();
        }
    }
    out
}

/// `ranges`, in order, with those that touch as one.
fn joined(ranges: impl IntoIterator<Item = (u32, u32)>) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (first, last) in ranges {
        match out.last_mut() {
            Some(before) if first <= before.1 + 1 => before.1 = last,
            _ => out.push((first, last)),
        }
    }
    out
}

/// The pieces of `sfnt`, the first piece first. `None` keeps the face whole: it has one script, or
/// a table that a piece would lose.
pub(crate) fn split(sfnt: &[u8]) -> Option<Vec<Piece>> {
    let font = FontRef::new(sfnt).ok()?;
    let known = |tag: Tag| {
        let mut tables = KEPT.iter().chain(&UNNEEDED);
        tables.any(|known| Tag::new(known) == tag)
    };
    let mut tables = font.table_directory().table_records().iter();
    if font.glyf().is_err() || !tables.all(|table| known(table.tag())) {
        return None;
    }
    let (_, _, cmap) = font.cmap().ok()?.best_subtable()?;
    let glyphs = cmap.iter().filter(|(_, glyph)| glyph.to_u32() != 0);
    let characters: BTreeSet<u32> = glyphs.map(|(c, _)| c).collect();

    // `scripts[0]` is the first piece. The last one has what no range names.
    let mut scripts = vec![Vec::new(); SCRIPTS.len() + 2];
    for &c in characters.iter().filter(|&&c| !has(SHARED, c)) {
        if has(LATIN, c) {
            scripts[0].push(c);
        } else {
            let named = SCRIPTS.iter().position(|(_, ranges)| has(ranges, c));
            scripts[named.unwrap_or(SCRIPTS.len()) + 1].push(c);
        }
    }
    // A font for one script often has a few Latin signs. Its pages would load both pieces.
    if scripts.iter().filter(|s| s.len() >= FEW).count() < 2 {
        return None;
    }
    let mut strays = Vec::new();
    for few in scripts[1..].iter_mut().filter(|s| s.len() < FEW) {
        strays.append(few);
    }
    strays.sort_unstable();

    // A shaper draws nothing for a joiner by means of the space.
    let shared: Vec<u32> = characters
        .iter()
        .copied()
        .filter(|&c| has(SHARED, c))
        .chain([0x20])
        .collect();
    // The notices of a font stay with its letters.
    let names = [
        NameId::COPYRIGHT_NOTICE,
        NameId::LICENSE_DESCRIPTION,
        NameId::LICENSE_URL,
    ];
    let trim = |own: &[u32]| {
        let plan = Plan::new(
            &IntSet::empty(),
            &own.iter().chain(&shared).copied().collect(),
            &font,
            SubsetFlags::SUBSET_FLAGS_NOTDEF_OUTLINE,
            &IntSet::empty(),
            &IntSet::all(),
            &IntSet::all(),
            &names.into_iter().collect(),
            &[0x409].into_iter().collect(),
        );
        subset_font(&font, &plan).ok()
    };
    scripts[0].extend(&strays);
    let mut pieces = Vec::new();
    for (index, own) in scripts.iter().enumerate() {
        if index > 0 && own.is_empty() {
            continue;
        }
        let (name, ranges) = match index {
            0 => {
                let strays = joined(strays.iter().map(|&c| (c, c)));
                ("", [LATIN, &strays].concat())
            }
            _ => match SCRIPTS.get(index - 1) {
                Some((name, ranges)) => (*name, ranges.to_vec()),
                // Whole blocks of 256: a few bytes then name the thousands of characters of a script.
                None => ("other", joined(own.iter().map(|c| (c & !0xff, c | 0xff)))),
            },
        };
        pieces.push(Piece {
            name,
            range: css(ranges.into_iter().chain(SHARED.iter().copied())),
            sfnt: trim(own)?,
        });
    }
    Some(pieces)
}

#[cfg(test)]
#[path = "font_pieces_tests.rs"]
mod tests;
