//! UASTC blocks to RGBA (Khronos Data Format Specification 1.4, "Universal ASTC
//! Compressed Texture Images"). A block is 16 bytes and holds 4×4 texels.

/// How a mode packs its endpoints: plain bits, or bits with a trit or a quint each.
#[derive(Clone, Copy, PartialEq)]
enum Pack {
    Bits,
    Trits,
    Quints,
}
use Pack::{Bits, Quints, Trits};

struct Mode {
    /// The mode's code in the lowest bits of the block, and its length.
    code: (u8, u32),
    /// Bits of the hints for other formats, which follow the code.
    hints: u32,
    /// Endpoint channels: luminance and alpha, RGB, or RGBA.
    channels: usize,
    subsets: usize,
    planes: usize,
    pack: Pack,
    endpoint_bits: u32,
    weight_bits: u32,
}

const fn mode(
    code: (u8, u32),
    hints: u32,
    [channels, subsets, planes]: [usize; 3],
    pack: Pack,
    [endpoint_bits, weight_bits]: [u32; 2],
) -> Mode {
    Mode {
        code,
        hints,
        channels,
        subsets,
        planes,
        pack,
        endpoint_bits,
        weight_bits,
    }
}

const SOLID: usize = 8;

const MODES: [Mode; 19] = [
    mode((0x01, 4), 15, [3, 1, 1], Trits, [6, 4]),
    mode((0x35, 6), 15, [3, 1, 1], Bits, [8, 2]),
    mode((0x1d, 5), 15, [3, 2, 1], Bits, [4, 3]),
    mode((0x03, 5), 15, [3, 3, 1], Trits, [2, 2]),
    mode((0x13, 5), 15, [3, 2, 1], Quints, [3, 2]),
    mode((0x0b, 5), 15, [3, 1, 1], Bits, [8, 3]),
    mode((0x1b, 5), 15, [3, 1, 2], Quints, [5, 2]),
    mode((0x07, 5), 15, [3, 2, 1], Quints, [3, 2]),
    mode((0x17, 5), 0, [4, 1, 1], Bits, [8, 0]),
    mode((0x0f, 5), 23, [4, 2, 1], Bits, [4, 2]),
    mode((0x02, 3), 17, [4, 1, 1], Trits, [4, 4]),
    mode((0x00, 2), 17, [4, 1, 2], Trits, [4, 2]),
    mode((0x06, 3), 17, [4, 1, 1], Trits, [6, 3]),
    mode((0x1f, 5), 23, [4, 1, 2], Bits, [8, 1]),
    mode((0x0d, 5), 23, [4, 1, 1], Bits, [8, 2]),
    mode((0x05, 7), 23, [2, 1, 1], Bits, [8, 4]),
    mode((0x15, 6), 23, [2, 2, 1], Bits, [8, 2]),
    mode((0x25, 6), 23, [2, 1, 2], Bits, [8, 2]),
    mode((0x09, 4), 15, [3, 1, 1], Bits, [5, 5]),
];

/// The texels of the second subset, a bit each, for modes with two subsets.
const PAIRS: [u16; 30] = [
    0xcccc, 0x8888, 0x1111, 0xecc8, 0x377f, 0xfeec, 0x0137, 0x137f, 0xc800, 0x0013, 0xfe80, 0x17ff,
    0x0017, 0x00ff, 0xfff0, 0x0fff, 0xff71, 0x8eff, 0x08ce, 0x008c, 0x7310, 0xceff, 0x7331, 0x088c,
    0xceef, 0x6666, 0xf00f, 0x5555, 0x0f0f, 0x36c9,
];
/// The same for mode 7.
const PAIRS_7: [u16; 19] = [
    0x00f0, 0x4444, 0x0133, 0xcc80, 0xf0ff, 0x2222, 0xffc8, 0xccce, 0x3c03, 0x00ee, 0x7700, 0x3003,
    0x00ce, 0xff80, 0x6fff, 0x1333, 0x11ff, 0x136c, 0x00ef,
];
/// The subset of each texel, two bits each, for the mode with three.
const TRIPLES: [u32; 11] = [
    0xa5a5_0000,
    0xaa00_5555,
    0xaa00_0055,
    0x0000_aa55,
    0x2525_2525,
    0x9494_9494,
    0x5858_5858,
    0x5656_0202,
    0x9292_9292,
    0x55aa_0055,
    0xa050_50a0,
];

/// A block's bits, from the lowest.
struct Block(u128);

impl Block {
    fn take(&mut self, n: u32) -> u32 {
        let v = self.0 as u32 & ((1 << n) - 1);
        self.0 >>= n;
        v
    }
}

/// An endpoint value of `bits` bits and a trit or quint `digit`, as eight bits
/// (ASTC, "Endpoint Unquantization").
fn unquantized(pack: Pack, bits: u32, digit: u32, m: u32) -> u8 {
    let high = m >> 1;
    let (b, c) = match (pack, bits) {
        (Bits, 8) => return m as u8,
        (Bits, 5) => return (m << 3 | m >> 2) as u8,
        (Bits, _) => return (m * 17) as u8,
        (Trits, 2) => (high * 0b1_0001_0110, 93),
        (Trits, 4) => (high << 6 | high, 22),
        (Trits, _) => (high << 4 | high >> 4, 5),
        (Quints, 3) => (high << 7 | high << 1 | high >> 1, 26),
        (Quints, _) => (high << 5 | high >> 3, 6),
    };
    let a = (m & 1) * 0x1ff;
    let t = (digit * c + b) ^ a;
    (a & 0x80 | t >> 2) as u8
}

/// A weight of `bits` bits, on a scale of 0 to 64.
fn weight(bits: u32, v: u32) -> u32 {
    let six = match bits {
        1 => v * 63,
        2 => v * 21,
        3 => v * 9,
        4 => v << 2 | v >> 2,
        _ => v << 1 | v >> 4,
    };
    six + u32::from(six > 32)
}

/// A block's texels in rows from the top left, or none if it is no UASTC block.
pub fn texels(block: [u8; 16]) -> Option<[[u8; 4]; 16]> {
    let mut block = Block(u128::from_le_bytes(block));
    let low = block.0 as u32;
    let index = (MODES.iter()).position(|m| low & ((1 << m.code.1) - 1) == m.code.0.into())?;
    let mode = &MODES[index];
    block.take(mode.code.1);
    if index == SOLID {
        return Some([(block.0 as u32).to_le_bytes(); 16]);
    }
    block.take(mode.hints);

    // Two bits a texel; the first texel of a subset is its anchor.
    let mut subsets = 0u32;
    // The channel the second plane of weights is for.
    let mut second = 3;
    match (mode.subsets, index) {
        (3, _) => subsets = *TRIPLES.get(block.take(4) as usize)?,
        (2, _) => {
            let table = if index == 7 { &PAIRS_7[..] } else { &PAIRS };
            let ones = *table.get(block.take(5) as usize)?;
            subsets = (0..16).map(|i| u32::from(ones >> i & 1) << (2 * i)).sum();
        }
        (_, 6 | 11 | 13) => second = block.take(2) as usize,
        _ => (),
    }
    let subset = |texel: usize| (subsets >> (2 * texel) & 3) as usize;

    let count = mode.channels * mode.subsets * 2;
    let mut digits = [0; 18];
    let (radix, group) = match mode.pack {
        Bits => (0, count),
        Trits => (3, 5),
        Quints => (5, 3),
    };
    if radix != 0 {
        for group in digits[..count].chunks_mut(group) {
            let mut packed = block.take(match (radix, group.len()) {
                (5, _) => 7,
                (_, 5) => 8,
                (_, 3) => 5,
                _ => 2,
            });
            for digit in group {
                *digit = packed % radix;
                packed /= radix;
            }
        }
    }
    // The low and high end of each channel of each subset.
    let mut ends = [[[255u32; 4]; 2]; 3];
    for (i, digit) in digits[..count].iter().enumerate() {
        let bits = block.take(mode.endpoint_bits);
        let v = u32::from(unquantized(mode.pack, mode.endpoint_bits, *digit, bits));
        let (pair, end) = (i / 2, i % 2);
        let ends = &mut ends[pair / mode.channels][end];
        match (mode.channels, pair % mode.channels) {
            (2, 0) => ends[..3].fill(v),
            (2, _) => ends[3] = v,
            (_, channel) => ends[channel] = v,
        }
    }

    let mut out = [[0; 4]; 16];
    let mut anchored = 0u32;
    for (i, texel) in out.iter_mut().enumerate() {
        let subset = subset(i);
        let anchor = u32::from(anchored >> subset & 1 == 0);
        anchored |= 1 << subset;
        let mut weights = [0; 2];
        for w in &mut weights[..mode.planes] {
            *w = weight(mode.weight_bits, block.take(mode.weight_bits - anchor));
        }
        let [low, high] = &ends[subset];
        for (c, value) in texel.iter_mut().enumerate() {
            let w = weights[usize::from(mode.planes == 2 && c == second)];
            *value = (((low[c] * (64 - w) + high[c] * w) * 257 + 32) >> 14) as u8;
        }
    }
    Some(out)
}
