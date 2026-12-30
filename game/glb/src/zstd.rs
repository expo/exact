//! Zstandard (RFC 8878) for one frame of a known length. The output is the only
//! memory that grows, and a stream that yields more or less than it is refused.
//! A dictionary is refused, and a content checksum is not compared.

type Result<T> = std::result::Result<T, &'static str>;

const SHORT: &str = "its Zstandard data ends early";
const LONG: &str = "its Zstandard data yields more than its level holds";
const DAMAGED: &str = "its Zstandard data is damaged";

/// The most a block yields.
const BLOCK: usize = 128 << 10;
/// The most bytes [`frame`] holds beside its input and output.
pub const HELD: usize = BLOCK + (32 << 10);

/// The base and extra bits of the literal length codes from 16.
const LITERALS: [(u32, u8); 20] = [
    (16, 1),
    (18, 1),
    (20, 1),
    (22, 1),
    (24, 2),
    (28, 2),
    (32, 3),
    (40, 3),
    (48, 4),
    (64, 6),
    (128, 7),
    (256, 8),
    (512, 9),
    (1024, 10),
    (2048, 11),
    (4096, 12),
    (8192, 13),
    (16384, 14),
    (32768, 15),
    (65536, 16),
];
/// The base and extra bits of the match length codes from 32.
const MATCHES: [(u32, u8); 21] = [
    (35, 1),
    (37, 1),
    (39, 1),
    (41, 1),
    (43, 2),
    (47, 2),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 5),
    (131, 7),
    (259, 8),
    (515, 9),
    (1027, 10),
    (2051, 11),
    (4099, 12),
    (8195, 13),
    (16387, 14),
    (32771, 15),
    (65539, 16),
];
const LITERAL_ODDS: [i16; 36] = [
    4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1,
    -1, -1, -1, -1,
];
const OFFSET_ODDS: [i16; 29] = [
    1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
];
const MATCH_ODDS: [i16; 53] = [
    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
];

fn split<'a>(data: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (head, tail) = data.split_at_checked(n).ok_or(SHORT)?;
    *data = tail;
    Ok(head)
}

/// The next `n` bytes, at most eight, as a number.
fn number(data: &mut &[u8], n: usize) -> Result<u64> {
    let mut word = [0; 8];
    word[..n].copy_from_slice(split(data, n)?);
    Ok(u64::from_le_bytes(word))
}

/// Eight bytes from `at`, with zeros past the end.
fn word(data: &[u8], at: usize) -> u64 {
    match data.get(at..at + 8) {
        Some(bytes) => u64::from_le_bytes(bytes.try_into().expect("eight bytes")),
        None => (data[at.min(data.len())..].iter().zip(0..))
            .fold(0, |w, (b, i)| w | u64::from(*b) << (8 * i)),
    }
}

/// Bits read from the end of the data to its start.
struct Backward<'a> {
    data: &'a [u8],
    /// The bits left. Below zero, bits were taken that are not there.
    left: isize,
}

impl<'a> Backward<'a> {
    /// The highest bit set in the last byte marks the end.
    fn new(data: &'a [u8]) -> Result<Self> {
        let last = *data.last().ok_or(SHORT)?;
        let mark = last.checked_ilog2().ok_or(DAMAGED)?;
        let left = (data.len() * 8 - 8) as isize + mark as isize;
        Ok(Self { data, left })
    }

    /// The next `n` bits, at most 32, with zeros before the start.
    fn peek(&self, n: u32) -> u32 {
        let start = self.left - n as isize;
        let from = start.max(0) as usize;
        let bits = word(self.data, from / 8) >> (from % 8);
        let missing = (from as isize - start).min(n as isize) as u32;
        ((bits << missing) & ((1 << n) - 1)) as u32
    }

    fn take(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.left -= n as isize;
        v
    }
}

/// A state of a finite state entropy table: its symbol, and the next state as a
/// base and a number of bits to add.
#[derive(Clone, Copy, Default)]
struct State {
    symbol: u8,
    bits: u8,
    base: u16,
}

#[derive(Default)]
struct Table {
    states: Vec<State>,
    log: u32,
}

impl Table {
    /// A table of one symbol, which takes no bits.
    fn one(symbol: u8) -> Self {
        let state = State {
            symbol,
            ..State::default()
        };
        let (states, log) = (vec![state], 0);
        Self { states, log }
    }

    /// `odds` are each symbol's share of `1 << log` states, or -1 for less than one.
    fn new(odds: &[i16], log: u32) -> Self {
        let size = 1usize << log;
        let mut states = vec![State::default(); size];
        let mut high = size;
        for (symbol, _) in odds.iter().enumerate().filter(|(_, n)| **n == -1) {
            high -= 1;
            states[high].symbol = symbol as u8;
        }
        let (step, mut at) = ((size >> 1) + (size >> 3) + 3, 0);
        for (symbol, n) in odds.iter().enumerate() {
            for _ in 0..*n {
                states[at].symbol = symbol as u8;
                at = (at + step) & (size - 1);
                while at >= high {
                    at = (at + step) & (size - 1);
                }
            }
        }
        let mut next = [0u32; 256];
        for (next, n) in next.iter_mut().zip(odds) {
            *next = n.unsigned_abs().into();
        }
        for state in &mut states {
            let n = &mut next[state.symbol as usize];
            let bits = log - n.ilog2();
            state.bits = bits as u8;
            state.base = ((*n << bits) - size as u32) as u16;
            *n += 1;
        }
        Self { states, log }
    }

    /// Reads a table's description, which says how many bytes it took.
    fn read(data: &mut &[u8], symbols: usize, most: u32) -> Result<Self> {
        let mut at = 0;
        let peek = |at: usize, n: u32| (word(data, at / 8) >> (at % 8)) as i32 & ((1 << n) - 1);
        let log = peek(at, 4) as u32 + 5;
        at += 4;
        if log > most {
            return Err(DAMAGED);
        }
        let mut odds = [0i16; 256];
        let (mut count, mut left) = (0, 1i32 << log);
        while left > 0 {
            if count >= symbols {
                return Err(DAMAGED);
            }
            // The lowest values take one bit less than the rest.
            let bits = (left + 1).ilog2() + 1;
            let short = (1 << bits) - 2 - left;
            let mut value = peek(at, bits - 1);
            at += bits as usize - 1;
            if value >= short {
                value = peek(at + 1 - bits as usize, bits);
                at += 1;
                if value >= 1 << (bits - 1) {
                    value -= short;
                }
            }
            odds[count] = value as i16 - 1;
            count += 1;
            left -= (value - 1).abs();
            // Zero odds are followed by how many more symbols have them.
            let mut more = if value == 1 { 3 } else { 0 };
            while more == 3 {
                more = peek(at, 2) as usize;
                at += 2;
                count += more;
            }
        }
        if left != 0 || count > symbols {
            return Err(DAMAGED);
        }
        split(data, at.div_ceil(8))?;
        Ok(Self::new(&odds[..count], log))
    }

    fn start(&self, bits: &mut Backward) -> State {
        self.states[bits.take(self.log) as usize]
    }

    fn next(&self, state: State, bits: &mut Backward) -> State {
        self.states[usize::from(state.base) + bits.take(state.bits.into()) as usize]
    }
}

/// The byte and the length of every code, by the next `log` bits.
#[derive(Default)]
struct Huffman {
    codes: Vec<[u8; 2]>,
    log: u32,
}

impl Huffman {
    fn read(data: &mut &[u8]) -> Result<Self> {
        let head = number(data, 1)? as usize;
        let mut weights = [0u8; 256];
        let mut count = 0;
        if head >= 128 {
            count = head - 127;
            let packed = split(data, count.div_ceil(2))?;
            for (i, w) in weights[..count].iter_mut().enumerate() {
                *w = packed[i / 2] >> (4 * (1 - i % 2)) & 15;
            }
        } else {
            let mut packed = split(data, head)?;
            let table = Table::read(&mut packed, 13, 6)?;
            let mut bits = Backward::new(packed)?;
            let mut states = [table.start(&mut bits), table.start(&mut bits)];
            if bits.left < 0 {
                return Err(DAMAGED);
            }
            // Two states take turns. The last symbol of each needs no more bits.
            loop {
                if count >= 254 {
                    return Err(DAMAGED);
                }
                let state = &mut states[count % 2];
                weights[count] = state.symbol;
                count += 1;
                *state = table.next(*state, &mut bits);
                if bits.left < 0 {
                    weights[count] = states[count % 2].symbol;
                    count += 1;
                    break;
                }
            }
        }
        // The last weight is not stored: it completes a power of two.
        let sum: u32 = weights[..count].iter().map(|w| 1 << w >> 1).sum();
        let log = sum.checked_ilog2().ok_or(DAMAGED)? + 1;
        let rest = (1 << log) - sum;
        if log > 11 || !rest.is_power_of_two() {
            return Err(DAMAGED);
        }
        weights[count] = rest.ilog2() as u8 + 1;
        let mut codes = Vec::with_capacity(1 << log);
        for weight in 1..=log as u8 {
            for (byte, _) in weights[..=count]
                .iter()
                .enumerate()
                .filter(|(_, w)| **w == weight)
            {
                let code = [byte as u8, log as u8 + 1 - weight];
                codes.extend(std::iter::repeat_n(code, 1 << (weight - 1)));
            }
        }
        Ok(Self { codes, log })
    }

    fn stream(&self, data: &[u8], out: &mut [u8]) -> Result<()> {
        let mut bits = Backward::new(data)?;
        for byte in out {
            let [value, length] = self.codes[bits.peek(self.log) as usize];
            bits.left -= isize::from(length);
            *byte = value;
        }
        if bits.left == 0 {
            Ok(())
        } else {
            Err(DAMAGED)
        }
    }
}

/// What a block may take over from the one before it.
struct Frame {
    huffman: Huffman,
    /// Literal lengths, offsets and match lengths.
    tables: [Table; 3],
    offsets: [usize; 3],
    literals: Vec<u8>,
}

/// Decodes the one frame in `data` into exactly `out`.
pub fn frame(mut data: &[u8], out: &mut [u8]) -> Result<()> {
    if number(&mut data, 4)? != 0xfd2f_b528 {
        return Err("its level is not a Zstandard frame");
    }
    let flags = number(&mut data, 1)?;
    let single = flags >> 5 & 1;
    if flags & 8 != 0 {
        return Err(DAMAGED);
    }
    if flags & 3 != 0 {
        return Err("its Zstandard data needs a dictionary");
    }
    split(&mut data, 1 - single as usize)?;
    let size = match flags >> 6 {
        0 if single == 0 => None,
        0 => Some(number(&mut data, 1)?),
        1 => Some(number(&mut data, 2)? + 256),
        2 => Some(number(&mut data, 4)?),
        _ => Some(number(&mut data, 8)?),
    };
    if size.is_some_and(|n| n != out.len() as u64) {
        return Err("its Zstandard data states another length than its level");
    }
    let mut state = Frame {
        huffman: Huffman::default(),
        tables: Default::default(),
        offsets: [1, 4, 8],
        literals: Vec::with_capacity(BLOCK),
    };
    let mut at = 0;
    loop {
        let head = number(&mut data, 3)? as usize;
        let size = head >> 3;
        match head >> 1 & 3 {
            0 => {
                let bytes = split(&mut data, size)?;
                let to = out.get_mut(at..at + size).ok_or(LONG)?;
                to.copy_from_slice(bytes);
                at += size;
            }
            1 => {
                let byte = number(&mut data, 1)? as u8;
                out.get_mut(at..at + size).ok_or(LONG)?.fill(byte);
                at += size;
            }
            2 => at = state.block(split(&mut data, size)?, out, at)?,
            _ => return Err(DAMAGED),
        }
        if head & 1 != 0 {
            break;
        }
    }
    if at != out.len() {
        return Err(SHORT);
    }
    let checksum = 4 * (flags >> 2 & 1) as usize;
    if data.len() != checksum {
        return Err(DAMAGED);
    }
    Ok(())
}

impl Frame {
    /// Decodes a compressed block to `out` from `at`, and says where it ends.
    fn block(&mut self, mut data: &[u8], out: &mut [u8], mut at: usize) -> Result<usize> {
        self.read_literals(&mut data)?;
        let held = std::mem::take(&mut self.literals);
        let mut literals = &held[..];
        let count = match number(&mut data, 1)? as usize {
            255 => number(&mut data, 2)? as usize + 0x7f00,
            n @ 128.. => (n - 128) << 8 | number(&mut data, 1)? as usize,
            n => n,
        };
        if count != 0 {
            let modes = number(&mut data, 1)?;
            if modes & 3 != 0 {
                return Err(DAMAGED);
            }
            let odds: [(&[i16], u32, u32); 3] = [
                (&LITERAL_ODDS, 6, 9),
                (&OFFSET_ODDS, 5, 8),
                (&MATCH_ODDS, 6, 9),
            ];
            for (i, (odds, log, most)) in odds.into_iter().enumerate() {
                let symbols = if i == 1 { 32 } else { odds.len() };
                match modes >> (6 - 2 * i) & 3 {
                    0 => self.tables[i] = Table::new(odds, log),
                    1 => {
                        let symbol = number(&mut data, 1)? as u8;
                        if usize::from(symbol) >= symbols {
                            return Err(DAMAGED);
                        }
                        self.tables[i] = Table::one(symbol);
                    }
                    2 => self.tables[i] = Table::read(&mut data, symbols, most)?,
                    _ if self.tables[i].states.is_empty() => return Err(DAMAGED),
                    _ => (),
                }
            }
            let mut bits = Backward::new(data)?;
            let mut states = [0, 1, 2].map(|i| self.tables[i].start(&mut bits));
            for i in 0..count {
                let [literal, offset, matched] = states.map(|s| u32::from(s.symbol));
                let offset = (1u32 << offset) + bits.take(offset);
                // The lowest codes are lengths; the rest have a row.
                let mut length = |code: u32, few, least, rows: &[(u32, u8)]| {
                    let row = code.checked_sub(few).map(|i| rows[i as usize]);
                    let (base, extra) = row.unwrap_or((code + least, 0));
                    (base + bits.take(extra.into())) as usize
                };
                let matched = length(matched, 32, 3, &MATCHES);
                let literal = length(literal, 16, 0, &LITERALS);
                if i + 1 < count {
                    for t in [0, 2, 1] {
                        states[t] = self.tables[t].next(states[t], &mut bits);
                    }
                }
                if bits.left < 0 {
                    return Err(DAMAGED);
                }
                let offset = self.offset(offset, literal == 0)?;
                at = copy(&mut literals, literal, out, at)?;
                if offset > at {
                    return Err(DAMAGED);
                }
                let end = at + matched;
                if end > out.len() {
                    return Err(LONG);
                }
                if offset >= matched {
                    out.copy_within(at - offset..end - offset, at);
                } else {
                    for i in at..end {
                        out[i] = out[i - offset];
                    }
                }
                at = end;
            }
            if bits.left != 0 {
                return Err(DAMAGED);
            }
        } else if !data.is_empty() {
            return Err(DAMAGED);
        }
        let rest = literals.len();
        at = copy(&mut literals, rest, out, at)?;
        self.literals = held;
        Ok(at)
    }

    /// The distance back that a sequence's offset value stands for: 1 to 3 name
    /// one of the last three distances. In a sequence without literals they name
    /// the second, the third, and one less than the first.
    fn offset(&mut self, value: u32, no_literals: bool) -> Result<usize> {
        let [first, second, third] = self.offsets;
        let (offset, kept) = match (value, no_literals) {
            (4.., _) => (value as usize - 3, [first, second]),
            (1, false) => return Ok(first),
            (1, true) | (2, false) => (second, [first, third]),
            (2, true) | (3, false) => (third, [first, second]),
            _ => (first - 1, [first, second]),
        };
        if offset == 0 {
            return Err(DAMAGED);
        }
        self.offsets = [offset, kept[0], kept[1]];
        Ok(offset)
    }

    fn read_literals(&mut self, data: &mut &[u8]) -> Result<()> {
        let head = *data.first().ok_or(SHORT)?;
        let (kind, format) = (head & 3, head >> 2 & 3);
        // The bytes of the header, and the bits of each length in it.
        let (bytes, bits) = match (kind, format) {
            (0 | 1, 0 | 2) => (1, 5),
            (0 | 1, 1) => (2, 12),
            (0 | 1, _) => (3, 20),
            (_, 0 | 1) => (3, 10),
            (_, 2) => (4, 14),
            _ => (5, 18),
        };
        let lengths = number(data, bytes)? >> (8 * bytes - if kind < 2 { bits } else { 2 * bits });
        let size = (lengths & ((1 << bits) - 1)) as usize;
        if size > BLOCK {
            return Err(DAMAGED);
        }
        self.literals.clear();
        if kind == 0 {
            self.literals.extend(split(data, size)?);
            return Ok(());
        }
        if kind == 1 {
            let byte = number(data, 1)? as u8;
            self.literals.resize(size, byte);
            return Ok(());
        }
        let mut packed = split(data, (lengths >> bits) as usize)?;
        if kind == 2 {
            self.huffman = Huffman::read(&mut packed)?;
        } else if self.huffman.codes.is_empty() {
            return Err(DAMAGED);
        }
        self.literals.resize(size, 0);
        if format == 0 {
            return self.huffman.stream(packed, &mut self.literals);
        }
        let ends = number(&mut packed, 6)?;
        let quarter = size.div_ceil(4);
        let mut out = &mut self.literals[..];
        for i in 0..3 {
            let stream = split(&mut packed, (ends >> (16 * i) & 0xffff) as usize)?;
            let (part, rest) = out.split_at_mut_checked(quarter).ok_or(DAMAGED)?;
            self.huffman.stream(stream, part)?;
            out = rest;
        }
        self.huffman.stream(packed, out)
    }
}

/// Moves `n` literals to `out` at `at`, and says where they end.
fn copy(literals: &mut &[u8], n: usize, out: &mut [u8], at: usize) -> Result<usize> {
    let bytes = split(literals, n).map_err(|_| DAMAGED)?;
    let to = out.get_mut(at..at + n).ok_or(LONG)?;
    to.copy_from_slice(bytes);
    Ok(at + n)
}
