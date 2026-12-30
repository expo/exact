//! ETC1S images under BasisLZ, to RGBA (KTX File Format Specification 2.0,
//! "BasisLZ/ETC1S Bitstream Specification"). A block names a base colour with an
//! intensity, and a pattern, in two codebooks that all images of the file share.

use crate::inflate::{Bits, Huffman};

type Result<T> = std::result::Result<T, &'static str>;

const DAMAGED: &str = "its ETC1S data is damaged";

/// The most bytes [`Codebooks`] holds beside four for each entry, and
/// [`Codebooks::image`] beside sixteen for each column of blocks: Huffman tables
/// and recent patterns.
pub const HELD: usize = 224 << 10;

/// How far the four levels of a pattern are from the base colour, by intensity.
const LEVELS: [[i32; 2]; 8] = [
    [2, 8],
    [5, 17],
    [9, 29],
    [13, 42],
    [18, 60],
    [24, 80],
    [33, 106],
    [47, 183],
];

pub struct Codebooks {
    /// Five-bit red, green and blue, and the intensity.
    colours: Vec<[u8; 4]>,
    /// Two bits a texel, in rows from the top left.
    patterns: Vec<u32>,
    predictions: Huffman,
    deltas: Huffman,
    names: Huffman,
    runs: Huffman,
    recent: usize,
}

fn table(bits: &mut Bits) -> Result<Huffman> {
    const ORDER: [usize; 21] = [
        17, 18, 19, 20, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15, 16,
    ];
    let mut lengths = vec![0; bits.take(14)? as usize];
    let count = bits.take(5)? as usize;
    let mut first = [0; 21];
    for at in ORDER.get(..count).ok_or(DAMAGED)? {
        first[*at] = bits.take(3)? as u8;
    }
    let code = Huffman::new(&first)?;
    let mut at = 0;
    while at < lengths.len() {
        let before = lengths[..at].last().copied().unwrap_or(0);
        let (length, run) = match code.decode(bits)? {
            length @ 0..=16 => (length as u8, 1),
            17 => (0, bits.take(3)? + 3),
            18 => (0, bits.take(7)? + 11),
            _ if before == 0 => return Err(DAMAGED),
            19 => (before, bits.take(2)? + 3),
            _ => (before, bits.take(7)? + 7),
        };
        let run = lengths.get_mut(at..at + run as usize).ok_or(DAMAGED)?;
        run.fill(length);
        at += run.len();
    }
    Huffman::new(&lengths)
}

/// A number in groups of `n` bits, each with a bit that says another follows.
fn grouped(bits: &mut Bits, n: u32) -> Result<u32> {
    let (mut value, mut at) = (0, 0);
    while at < 32 {
        let group = bits.take(n + 1)?;
        value |= (group & ((1 << n) - 1)) << at;
        if group >> n == 0 {
            return Ok(value);
        }
        at += n;
    }
    Err(DAMAGED)
}

impl Codebooks {
    pub fn read(counts: [u16; 2], [colours, patterns, tables]: [&[u8]; 3]) -> Result<Self> {
        let [colour_count, pattern_count] = counts.map(usize::from);
        let bits = &mut Bits::new(colours);
        let by_range = [table(bits)?, table(bits)?, table(bits)?];
        let intensities = table(bits)?;
        let grey = bits.take(1)? == 1;
        let mut colours = Vec::with_capacity(colour_count);
        let mut last = [16u8, 16, 16, 0];
        for _ in 0..colour_count {
            last[3] = last[3].wrapping_add(intensities.decode(bits)? as u8) & 7;
            for channel in &mut last[..if grey { 1 } else { 3 }] {
                let range = usize::from(*channel > 9) + usize::from(*channel > 21);
                let delta = by_range[range].decode(bits)?;
                *channel = (u16::from(*channel).wrapping_add(delta) & 31) as u8;
            }
            if grey {
                last = [last[0], last[0], last[0], last[3]];
            }
            colours.push(last);
        }

        let bits = &mut Bits::new(patterns);
        if bits.take(2)? != 0 {
            return Err(DAMAGED);
        }
        let plain = bits.take(1)? == 1;
        let changes = if plain { None } else { Some(table(bits)?) };
        let mut patterns = Vec::with_capacity(pattern_count);
        let mut last = [0; 4];
        for i in 0..pattern_count {
            for row in &mut last {
                *row = match &changes {
                    Some(changes) if i > 0 => *row ^ changes.decode(bits)? as u8,
                    _ => bits.take(8)? as u8,
                };
            }
            patterns.push(u32::from_le_bytes(last));
        }

        let bits = &mut Bits::new(tables);
        Ok(Self {
            colours,
            patterns,
            predictions: table(bits)?,
            deltas: table(bits)?,
            names: table(bits)?,
            runs: table(bits)?,
            recent: bits.take(13)? as usize,
        })
    }

    /// Decodes an image of `columns` by `rows` blocks, giving each block's place
    /// and its opaque texels to `put`.
    pub fn image(
        &self,
        data: &[u8],
        [columns, rows]: [usize; 2],
        mut put: impl FnMut([usize; 2], [[u8; 4]; 16]),
    ) -> Result<()> {
        let bits = &mut Bits::new(data);
        let names = self.patterns.len();
        // Patterns named lately. The later half takes new ones in turn, and one
        // named again moves half way to the front.
        let mut recent = vec![0usize; self.recent];
        let mut turn = self.recent / 2;
        let mut run = 0u32;
        // The colour of each block of the row above, and then of this one.
        let mut colours = vec![0usize; columns];
        // Two bits a block say where its colour comes from. One symbol holds
        // those of two by two blocks, and the lower two wait here.
        let mut below = vec![0u8; columns.div_ceil(2)];
        let (mut symbol, mut repeats) = (0, 0u32);
        let mut last = 0;
        for y in 0..rows {
            let (mut sources, mut above_left) = (0, 0);
            for x in 0..columns {
                if x % 2 == 0 {
                    if y % 2 == 0 {
                        if repeats > 0 {
                            repeats -= 1;
                        } else {
                            match self.predictions.decode(bits)? {
                                256 => repeats = grouped(bits, 4)?.saturating_add(2),
                                other => symbol = other as u8,
                            }
                        }
                        below[x / 2] = symbol >> 4;
                        sources = symbol;
                    } else {
                        sources = below[x / 2];
                    }
                }
                let above = colours[x];
                let colour = match sources & 3 {
                    0 if x > 0 => last,
                    1 if y > 0 => above,
                    2 if x > 0 && y > 0 => above_left,
                    3 => {
                        let next = last + usize::from(self.deltas.decode(bits)?);
                        next.checked_sub(self.colours.len()).unwrap_or(next)
                    }
                    _ => return Err(DAMAGED),
                };
                sources >>= 2;
                above_left = above;
                colours[x] = colour;
                last = colour;

                let mut name = names;
                if run > 0 {
                    run -= 1;
                } else {
                    name = self.names.decode(bits)?.into();
                    if name == names + recent.len() {
                        let count = self.runs.decode(bits)?.into();
                        run = match count {
                            63 => grouped(bits, 7)?.saturating_add(2),
                            _ => count + 2,
                        };
                        name = names;
                    }
                }
                let pattern = if let Some(at) = name.checked_sub(names) {
                    let pattern = *recent.get(at).ok_or(DAMAGED)?;
                    recent.swap(at, at / 2);
                    pattern
                } else {
                    if let Some(place) = recent.get_mut(turn) {
                        *place = name;
                        turn += 1;
                        if turn == recent.len() {
                            turn /= 2;
                        }
                    }
                    name
                };
                let colour = self.colours.get(colour).ok_or(DAMAGED)?;
                let pattern = self.patterns.get(pattern).ok_or(DAMAGED)?;
                put([x, y], texels(*colour, *pattern));
            }
        }
        Ok(())
    }
}

fn texels([red, green, blue, intensity]: [u8; 4], pattern: u32) -> [[u8; 4]; 16] {
    let [red, green, blue] = [red, green, blue].map(|c| i32::from(c << 3 | c >> 2));
    let [near, far] = LEVELS[usize::from(intensity)];
    let levels = [-far, -near, near, far];
    let colours = levels.map(|level| {
        let [red, green, blue] = [red, green, blue].map(|c| (c + level).clamp(0, 255) as u8);
        [red, green, blue, 255]
    });
    std::array::from_fn(|i| colours[(pattern >> (2 * i) & 3) as usize])
}
