//! KTX2 pictures that glTF's `KHR_texture_basisu` allows: one 2D picture in
//! ETC1S under BasisLZ, or in UASTC, plain or under Zstandard. The
//! sizes, offsets and lengths of the header and of the level to be decoded are
//! checked against the file before memory for texels is allocated.

use crate::etc1s::{self, Codebooks};
use crate::{png, uastc, zstd, Fault};
use std::ops::Range;

pub const SIGNATURE: [u8; 12] = *b"\xabKTX 20\xbb\r\n\x1a\n";

type Result<T> = std::result::Result<T, &'static str>;

const ENDS: &str = "a part of it is outside the file";

fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    let word = bytes.get(at..).and_then(|b| b.first_chunk());
    word.map(|w| u32::from_le_bytes(*w)).ok_or(ENDS)
}

/// The bytes at a stated offset and length.
fn part(bytes: &[u8], offset: u64, length: u64) -> Result<&[u8]> {
    let end = offset.checked_add(length).ok_or(ENDS)?;
    let range = usize::try_from(offset).ok().zip(usize::try_from(end).ok());
    range.and_then(|(at, end)| bytes.get(at..end)).ok_or(ENDS)
}

#[derive(Clone, Copy, PartialEq)]
enum Scheme {
    Plain,
    BasisLz,
    Zstandard,
}

/// A checked header.
pub struct Texture<'a> {
    bytes: &'a [u8],
    pub size: [u32; 2],
    levels: u32,
    scheme: Scheme,
    alpha: bool,
    /// What BasisLZ keeps for all levels.
    global: &'a [u8],
}

pub fn fault(why: impl std::fmt::Display) -> Fault {
    Fault::new(
        "A-model-picture",
        format!("KTX2: {why}"),
        "export the picture as `KHR_texture_basisu` describes, in ETC1S or UASTC, or as a PNG or JPEG",
    )
}

impl<'a> Texture<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self> {
        if !bytes.starts_with(&SIGNATURE) {
            return Err("its first twelve bytes are not KTX2's signature");
        }
        let word = |at| u32_at(bytes, at);
        let long = |at| Ok(u64::from(word(at)?) | u64::from(word(at + 4)?) << 32);
        let mut words = [0; 9];
        for (i, w) in words.iter_mut().enumerate() {
            *w = word(12 + 4 * i)?;
        }
        let [format, _, width, height, depth, layers, faces, levels, scheme] = words;
        if format != 0 {
            return Err("it holds a format for one kind of device, not ETC1S or UASTC");
        }
        if width.max(height) > 1 << 16 {
            return Err("it is wider or higher than 65536 pixels");
        }
        if width == 0 || height == 0 || depth != 0 || layers != 0 || faces != 1 {
            return Err("it is not one 2D picture");
        }
        // No levels asks the reader to make them, as is done for every picture.
        let levels = levels.max(1);
        if levels > width.max(height).ilog2() + 1 {
            return Err("it states more levels than its size has");
        }
        let descriptor = part(bytes, word(48)?.into(), word(52)?.into())?;
        let (colour_model, flags) = match descriptor.get(12..16) {
            Some([model, _, _, flags]) => (*model, *flags),
            _ => return Err("its data format descriptor is cut short"),
        };
        if flags & 1 != 0 {
            return Err("its colour is multiplied by its alpha");
        }
        let samples = (u32_at(descriptor, 8)? >> 16) as usize;
        let samples = descriptor.get(28..4 + samples).unwrap_or(&[]);
        let channel = |i: usize| samples.get(16 * i + 3).map(|c| c & 15);
        let scheme = match (colour_model, scheme) {
            (163, 1) => Scheme::BasisLz,
            (166, 0) => Scheme::Plain,
            (166, 2) => Scheme::Zstandard,
            (163 | 166, _) => return Err("its supercompression is not one its format has"),
            _ => return Err("its colour model is not ETC1S or UASTC"),
        };
        let alpha = match (colour_model, channel(0), channel(1), samples.len() / 16) {
            (163, Some(0 | 3), None, 1) | (166, Some(0 | 4), None, 1) => false,
            (163, Some(0), Some(15), 2) | (166, Some(3), None, 1) => true,
            _ => return Err("its channels are not red, RGB or RGBA"),
        };
        let mut metadata = part(bytes, word(56)?.into(), word(60)?.into())?;
        while !metadata.is_empty() {
            let length = u32_at(metadata, 0)? as usize;
            let entry = metadata[4..].get(..length).ok_or(ENDS)?;
            let end = 4 + length.next_multiple_of(4);
            metadata = metadata.get(end..).unwrap_or(&[]);
            let mut entry = entry.splitn(2, |b| *b == 0);
            let (key, value) = (entry.next(), entry.next().unwrap_or(&[]));
            match key {
                Some(b"KTXorientation") if !value.starts_with(b"rd") => {
                    return Err("its rows do not run from the top left")
                }
                Some(b"KTXswizzle") if !value.starts_with(b"rgba") => {
                    return Err("its channels are not in RGBA order")
                }
                _ => (),
            }
        }
        let global = part(bytes, long(64)?, long(72)?)?;
        let size = [width, height];
        let texture = Self {
            bytes,
            size,
            levels,
            scheme,
            alpha,
            global,
        };
        for level in 0..levels {
            texture.level(level)?;
        }
        Ok(texture)
    }

    /// A level's blocks across and down, and its bytes in the file.
    fn level(&self, level: u32) -> Result<([usize; 2], &'a [u8])> {
        let row = part(self.bytes, 80 + 24 * u64::from(level), 24)?;
        let long = |at: usize| u64::from_le_bytes(row[at..at + 8].try_into().expect("eight bytes"));
        let data = part(self.bytes, long(0), long(8))?;
        let blocks = self.side(level).map(|n| n.div_ceil(4) as usize);
        let whole = whole(blocks);
        let plain = self.scheme == Scheme::Plain;
        if self.scheme != Scheme::BasisLz && long(16) != whole
            || plain && data.len() as u64 != whole
        {
            return Err("a level's length is not its size's");
        }
        Ok((blocks, data))
    }

    fn side(&self, level: u32) -> [u32; 2] {
        self.size.map(|n| (n >> level).max(1))
    }

    /// The smallest level that has every texel a square of `side` can show.
    pub fn level_for(&self, side: u32) -> u32 {
        let enough = |level: &u32| self.side(*level).iter().all(|n| *n >= side);
        (0..self.levels).rev().find(enough).unwrap_or(0)
    }

    /// The most bytes that decoding a level and halving it hold, beside the file.
    pub fn decoding(&self, level: u32) -> u64 {
        let [width, height] = self.side(level).map(u64::from);
        let blocks = width.div_ceil(4) * height.div_ceil(4);
        let more = match self.scheme {
            Scheme::Plain => 0,
            Scheme::Zstandard => blocks * 16 + zstd::HELD as u64,
            Scheme::BasisLz => {
                let entries: u64 = self.counts().map_or(0, |n| n.map(u64::from).iter().sum());
                entries * 4 + width.div_ceil(4) * 16 + etc1s::HELD as u64
            }
        };
        let texels = width * height * 4;
        // The resampler holds two indices and weights for each column.
        (texels + more).max(texels + texels / 2 + width * 32)
    }

    /// The colours and patterns in the codebooks.
    fn counts(&self) -> Result<[u16; 2]> {
        let counts = u32_at(self.global, 0)?;
        Ok([counts as u16, (counts >> 16) as u16])
    }

    pub fn decode(&self, level: u32) -> Result<png::Image> {
        let (blocks, data) = self.level(level)?;
        let [width, height] = self.side(level);
        let out = || Out::new(width, height);
        let rgba = match self.scheme {
            Scheme::BasisLz => self.etc1s(level, blocks, data, out)?,
            Scheme::Plain => self.uastc(blocks[0], data, out()?)?,
            Scheme::Zstandard => {
                let out = out()?;
                let mut held = filled(whole(blocks), 0)?;
                zstd::frame(data, &mut held)?;
                self.uastc(blocks[0], &held, out)?
            }
        };
        Ok(png::Image {
            width,
            height,
            rgba,
        })
    }

    fn uastc(&self, columns: usize, data: &[u8], mut out: Out) -> Result<Vec<u8>> {
        // Without alpha, what a block says of it is ignored.
        let channels = if self.alpha { 0..4 } else { 0..3 };
        for (i, block) in data.as_chunks::<16>().0.iter().enumerate() {
            let texels = uastc::texels(*block).ok_or("a block is not UASTC")?;
            out.put([i % columns, i / columns], &texels, channels.clone(), 0);
        }
        Ok(out.rgba)
    }

    fn etc1s(
        &self,
        level: u32,
        size: [usize; 2],
        data: &[u8],
        out: impl FnOnce() -> Result<Out>,
    ) -> Result<Vec<u8>> {
        let word = |at| u32_at(self.global, at);
        let mut at = 20 + 20 * u64::from(self.levels);
        let mut parts = [&[][..]; 3];
        for (i, bytes) in parts.iter_mut().enumerate() {
            let length = word(4 + 4 * i)?.into();
            *bytes = part(self.global, at, length)?;
            at += length;
        }
        let row = 20 + 20 * level as usize;
        if word(row)? & 2 != 0 {
            return Err("it is a frame of a video");
        }
        let books = Codebooks::read(self.counts()?, parts)?;
        let slice = |at| part(data, word(at)?.into(), word(at + 4)?.into());
        let colour = slice(row + 4)?;
        // The second slice may be not quite grey, and its green is the alpha.
        let alpha = self.alpha.then(|| slice(row + 12)).transpose()?;
        let mut out = out()?;
        books.image(colour, size, |place, texels| {
            out.put(place, &texels, 0..3, 0);
        })?;
        if let Some(alpha) = alpha {
            books.image(alpha, size, |place, texels| {
                out.put(place, &texels, 1..2, 3);
            })?;
        }
        Ok(out.rgba)
    }
}

/// The bytes of a level's blocks.
fn whole([across, down]: [usize; 2]) -> u64 {
    across as u64 * down as u64 * 16
}

/// `length` bytes of `value`, or a refusal where memory has no room for them.
fn filled(length: u64, value: u8) -> Result<Vec<u8>> {
    const FULL: &str = "it has more pixels than memory has room for";
    let length = usize::try_from(length).map_err(|_| FULL)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).map_err(|_| FULL)?;
    bytes.resize(length, value);
    Ok(bytes)
}

struct Out {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Out {
    fn new(width: u32, height: u32) -> Result<Self> {
        let rgba = filled(u64::from(width) * u64::from(height) * 4, 255)?;
        let [width, height] = [width, height].map(|n| n as usize);
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Writes some channels of a block's texels, from channel `to` on. Texels
    /// past the picture's edge are dropped.
    fn put(&mut self, [x, y]: [usize; 2], texels: &[[u8; 4]; 16], from: Range<usize>, to: usize) {
        for (i, texel) in texels.iter().enumerate() {
            let (column, row) = (4 * x + i % 4, 4 * y + i / 4);
            if column < self.width && row < self.height {
                let at = (row * self.width + column) * 4 + to;
                self.rgba[at..at + from.len()].copy_from_slice(&texel[from.clone()]);
            }
        }
    }
}
