//! Bounded JSON for the binary model's declaration.

use std::borrow::Cow;
use std::fmt::Display;

#[derive(Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

pub type Result<T> = std::result::Result<T, &'static str>;

/// Why a model is refused, and the path to the field at fault.
#[derive(Debug)]
pub struct Why {
    place: String,
    why: Cow<'static, str>,
}

impl From<&'static str> for Why {
    fn from(why: &'static str) -> Self {
        let (place, why) = (String::new(), why.into());
        Self { place, why }
    }
}

impl From<String> for Why {
    fn from(why: String) -> Self {
        let (place, why) = (String::new(), why.into());
        Self { place, why }
    }
}

impl Why {
    pub fn is(&self, why: &str) -> bool {
        self.why == why
    }
    /// Puts `place` before the path already named.
    pub fn under(self, place: impl Display) -> Self {
        let Self { place: inner, why } = self;
        let joined = inner.is_empty() || inner.starts_with('[');
        let dot = if joined { "" } else { "." };
        let place = format!("{place}{dot}{inner}");
        Self { place, why }
    }
}

impl Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.place.is_empty() {
            write!(f, "{}: ", self.place)?;
        }
        f.write_str(&self.why)
    }
}

pub type Located<T> = std::result::Result<T, Why>;

pub trait Within<T> {
    fn within(self, place: impl Display) -> Located<T>;
}

impl<T, E: Into<Why>> Within<T> for std::result::Result<T, E> {
    fn within(self, place: impl Display) -> Located<T> {
        self.map_err(|e| e.into().under(place))
    }
}

impl Json {
    pub fn get(&self, key: &str) -> &Self {
        match self {
            Self::Object(rows) => rows
                .iter()
                .find(|r| r.0 == key)
                .map_or(&Self::Null, |r| &r.1),
            _ => &Self::Null,
        }
    }
    pub fn list(&self) -> Result<&[Self]> {
        match self {
            Self::List(v) => Ok(v),
            _ => Err("expected an array"),
        }
    }
    pub fn optional_list(&self) -> Result<&[Self]> {
        if self.absent() {
            Ok(&[])
        } else {
            self.list()
        }
    }
    pub fn text(&self) -> Result<&str> {
        match self {
            Self::Text(v) => Ok(v),
            _ => Err("expected text"),
        }
    }
    pub fn index(&self) -> Result<usize> {
        match self {
            Self::Number(v) if *v >= 0.0 && *v <= u32::MAX as f64 && v.fract() == 0.0 => {
                Ok(*v as usize)
            }
            Self::Null => Err("missing; expected an index"),
            _ => Err("expected a bounded unsigned integer"),
        }
    }
    pub fn index_or(&self, default: usize) -> Result<usize> {
        if self.absent() {
            Ok(default)
        } else {
            self.index()
        }
    }
    pub fn float(&self) -> Result<f32> {
        match self {
            Self::Number(v) if (*v as f32).is_finite() => Ok(*v as f32),
            _ => Err("expected a finite float"),
        }
    }
    pub fn float_or(&self, default: f32) -> Result<f32> {
        if self.absent() {
            Ok(default)
        } else {
            self.float()
        }
    }
    pub fn floats<const N: usize>(&self, default: [f32; N]) -> Result<[f32; N]> {
        if self.absent() {
            return Ok(default);
        }
        let v = self.list()?;
        if v.len() != N {
            return Err("wrong vector length");
        }
        let mut out = default;
        for (o, v) in out.iter_mut().zip(v) {
            *o = v.float()?;
        }
        Ok(out)
    }
    pub fn flag(&self) -> Result<bool> {
        match self {
            Self::Null => Ok(false),
            Self::Bool(v) => Ok(*v),
            _ => Err("expected a boolean"),
        }
    }
    pub fn absent(&self) -> bool {
        matches!(self, Self::Null)
    }
    pub fn at(&self, i: usize) -> Result<&Self> {
        self.list()?.get(i).ok_or("index past its array")
    }
}

pub fn parse(bytes: &[u8]) -> Result<Json> {
    parse_within(bytes, usize::MAX)
}

/// Why [`parse_within`] refuses a declaration larger than its budget.
pub const OVER: &str = "JSON takes more memory than its budget";

/// Parses a declaration whose tree holds at most `room` bytes.
pub fn parse_within(bytes: &[u8], room: usize) -> Result<Json> {
    if bytes.len() > 32 << 20 {
        return Err("JSON exceeds 32 MiB");
    }
    let mut p = Parser {
        bytes,
        at: 0,
        values: 0,
        room,
    };
    let out = p.value(0)?;
    p.space();
    if p.at != bytes.len() {
        return Err("bytes after JSON");
    }
    Ok(out)
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    values: usize,
    room: usize,
}

impl Parser<'_> {
    fn charge(&mut self, bytes: usize) -> Result<()> {
        self.room = self.room.checked_sub(bytes).ok_or(OVER)?;
        Ok(())
    }
    /// Adds a row, charging the space a list or a string grows into before it is taken.
    fn grow<T>(&mut self, rows: &mut Vec<T>, row: T) -> Result<()> {
        if rows.len() == rows.capacity() {
            let more = rows.len().max(4);
            self.charge(more * std::mem::size_of::<T>())?;
            rows.reserve_exact(more);
        }
        rows.push(row);
        Ok(())
    }
    fn space(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| b" \t\r\n".contains(b))
        {
            self.at += 1;
        }
    }
    fn take(&mut self, b: u8) -> Result<()> {
        self.space();
        if self.bytes.get(self.at) != Some(&b) {
            return Err("malformed JSON");
        }
        self.at += 1;
        Ok(())
    }
    fn value(&mut self, depth: u32) -> Result<Json> {
        self.values += 1;
        if depth > 64 || self.values > 1_000_000 {
            return Err("JSON nesting or value count exceeds its bound");
        }
        self.space();
        match self.bytes.get(self.at).copied().ok_or("truncated JSON")? {
            b'"' => Ok(Json::Text(self.string()?)),
            b'[' | b'{' => {
                let object = self.bytes[self.at] == b'{';
                self.at += 1;
                let end = if object { b'}' } else { b']' };
                let (mut list, mut rows) = (Vec::new(), Vec::new());
                self.space();
                if self.bytes.get(self.at) != Some(&end) {
                    loop {
                        if object {
                            if rows.len() >= 512 {
                                return Err("JSON object exceeds 512 fields");
                            }
                            let key = self.string()?;
                            if rows.iter().any(|(k, _)| k == &key) {
                                return Err("duplicate JSON field");
                            }
                            self.take(b':')?;
                            let value = self.value(depth + 1)?;
                            self.grow(&mut rows, (key, value))?;
                        } else {
                            let value = self.value(depth + 1)?;
                            self.grow(&mut list, value)?;
                        }
                        self.space();
                        if self.bytes.get(self.at) == Some(&end) {
                            break;
                        }
                        self.take(b',')?;
                    }
                }
                self.take(end)?;
                Ok(if object {
                    Json::Object(rows)
                } else {
                    Json::List(list)
                })
            }
            b'n' | b't' | b'f' => {
                let (word, out): (&[u8], Json) = match self.bytes[self.at] {
                    b'n' => (b"null", Json::Null),
                    b't' => (b"true", Json::Bool(true)),
                    _ => (b"false", Json::Bool(false)),
                };
                if self.bytes.get(self.at..self.at + word.len()) != Some(word) {
                    return Err("malformed JSON literal");
                }
                self.at += word.len();
                Ok(out)
            }
            b'-' | b'0'..=b'9' => {
                let start = self.at;
                if self.bytes[self.at] == b'-' {
                    self.at += 1;
                }
                if self.bytes.get(self.at) == Some(&b'0') {
                    self.at += 1;
                } else {
                    self.digits()?;
                }
                if self.bytes.get(self.at) == Some(&b'.') {
                    self.at += 1;
                    self.digits()?;
                }
                if self
                    .bytes
                    .get(self.at)
                    .is_some_and(|b| *b == b'e' || *b == b'E')
                {
                    self.at += 1;
                    if self
                        .bytes
                        .get(self.at)
                        .is_some_and(|b| *b == b'+' || *b == b'-')
                    {
                        self.at += 1;
                    }
                    self.digits()?;
                }
                let v = std::str::from_utf8(&self.bytes[start..self.at])
                    .map_err(|_| "invalid JSON number")?
                    .parse::<f64>()
                    .map_err(|_| "invalid JSON number")?;
                if !v.is_finite() {
                    return Err("non-finite JSON number");
                }
                Ok(Json::Number(v))
            }
            _ => Err("malformed JSON value"),
        }
    }
    fn digits(&mut self) -> Result<()> {
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        if self.at == start {
            Err("missing JSON digits")
        } else {
            Ok(())
        }
    }
    fn hex(&mut self) -> Result<u32> {
        (0..4).try_fold(0, |value, _| {
            let digit = *self.bytes.get(self.at).ok_or("truncated unicode escape")?;
            self.at += 1;
            let digit = char::from(digit).to_digit(16);
            Ok(value << 4 | digit.ok_or("invalid unicode escape")?)
        })
    }
    fn string(&mut self) -> Result<String> {
        self.take(b'"')?;
        let mut out = Vec::new();
        loop {
            let b = *self.bytes.get(self.at).ok_or("unterminated string")?;
            self.at += 1;
            match b {
                b'"' => return String::from_utf8(out).map_err(|_| "invalid UTF-8"),
                0..=31 => return Err("control byte in JSON string"),
                b'\\' => {
                    let e = *self.bytes.get(self.at).ok_or("truncated escape")?;
                    self.at += 1;
                    match e {
                        b'"' | b'\\' | b'/' => self.grow(&mut out, e)?,
                        b'b' => self.grow(&mut out, 8)?,
                        b'f' => self.grow(&mut out, 12)?,
                        b'n' => self.grow(&mut out, 10)?,
                        b'r' => self.grow(&mut out, 13)?,
                        b't' => self.grow(&mut out, 9)?,
                        b'u' => {
                            let mut c = self.hex()?;
                            if (0xd800..=0xdbff).contains(&c) {
                                if self.bytes.get(self.at..self.at + 2) != Some(b"\\u") {
                                    return Err("missing low surrogate");
                                }
                                self.at += 2;
                                let low = self.hex()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err("invalid low surrogate");
                                }
                                c = 0x10000 + ((c - 0xd800) << 10) + low - 0xdc00;
                            }
                            let c = char::from_u32(c).ok_or("invalid unicode scalar")?;
                            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                                self.grow(&mut out, byte)?;
                            }
                        }
                        _ => return Err("invalid escape"),
                    }
                }
                _ => self.grow(&mut out, b)?,
            }
        }
    }
}
