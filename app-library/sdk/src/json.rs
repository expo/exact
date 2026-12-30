//! Zero-dependency RFC 8259 JSON encoding and decoding for `app.rs` (P9, LLP 1279.000 D2).
//!
//! Decoding matches Exact's declared HTTP source rules (`engine/core-fetch` over
//! `engine/core-http::Tokens`): strict RFC 8259 whitespace, string escapes, surrogate pairs,
//! valid UTF-8, finite binary64 numbers (including inside skipped values), depth limit 127,
//! unknown object members skipped and validated, duplicate keys last-wins, and absent optional
//! fields decoded as `None`. Unused impls dead-strip completely under release LTO.

use std::{borrow::Cow, fmt};

/// Maximum JSON container nesting depth (matches `exact_plan::collection::FIELD_POINTER_DEPTH`).
pub const MAX_DEPTH: usize = 127;

/// Why JSON encoding or decoding failed, with the RFC 6901 path where it occurred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub path: String,
    pub message: String,
}

impl Error {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at {}: {}", self.path, self.message)
    }
}

impl std::error::Error for Error {}

/// Encodes `value` to compact UTF-8 JSON bytes.
pub fn encode<T: Encode + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
    let mut writer = Writer::new();
    value.encode(&mut writer)?;
    Ok(writer.into_bytes())
}

/// Encodes `value` to a compact JSON string.
pub fn to_string<T: Encode + ?Sized>(value: &T) -> Result<String, Error> {
    let bytes = encode(value)?;
    // SAFETY: `Writer` only pushes valid UTF-8 bytes.
    Ok(unsafe { String::from_utf8_unchecked(bytes) })
}

/// Decodes a UTF-8 JSON byte slice into `T`.
pub fn decode<T: Decode>(bytes: &[u8]) -> Result<T, Error> {
    let mut reader = Reader::new(bytes);
    let mut path = Path::new();
    let value = T::decode(&mut reader, &mut path)?;
    reader.end(&path)?;
    Ok(value)
}

/// Decodes a JSON string slice into `T`.
pub fn from_str<T: Decode>(text: &str) -> Result<T, Error> {
    decode(text.as_bytes())
}

/// Compact JSON byte writer.
pub struct Writer {
    out: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self { out: Vec::new() }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    #[inline]
    pub fn push_byte(&mut self, byte: u8) {
        self.out.push(byte);
    }

    #[inline]
    pub fn push_raw(&mut self, raw: &str) {
        self.out.extend_from_slice(raw.as_bytes());
    }

    pub fn write_str(&mut self, s: &str) {
        self.out.push(b'"');
        let bytes = s.as_bytes();
        let mut start = 0;
        for (i, &b) in bytes.iter().enumerate() {
            let esc = match b {
                b'"' => b"\\\"".as_slice(),
                b'\\' => b"\\\\".as_slice(),
                0x08 => b"\\b".as_slice(),
                0x0c => b"\\f".as_slice(),
                b'\n' => b"\\n".as_slice(),
                b'\r' => b"\\r".as_slice(),
                b'\t' => b"\\t".as_slice(),
                0..=0x1f => b"".as_slice(),
                _ => continue,
            };
            self.out.extend_from_slice(&bytes[start..i]);
            if esc.is_empty() {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                self.out.extend_from_slice(&[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    HEX[(b >> 4) as usize],
                    HEX[(b & 0xf) as usize],
                ]);
            } else {
                self.out.extend_from_slice(esc);
            }
            start = i + 1;
        }
        self.out.extend_from_slice(&bytes[start..]);
        self.out.push(b'"');
    }

    pub fn write_f64(&mut self, n: f64) -> Result<(), Error> {
        if !n.is_finite() {
            return Err(Error::new("/", "JSON cannot encode a non-finite number"));
        }
        if n == 0.0 {
            self.out.push(b'0');
            return Ok(());
        }
        use std::io::Write as _;
        let _ = write!(self.out, "{n}");
        Ok(())
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

/// Types that encode to JSON for `http::Request::json` and `json::encode`.
pub trait Encode {
    fn encode(&self, out: &mut Writer) -> Result<(), Error>;
}

impl<T: Encode + ?Sized> Encode for &T {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        (**self).encode(out)
    }
}

impl Encode for f64 {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.write_f64(*self)
    }
}

impl Encode for f32 {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.write_f64(f64::from(*self))
    }
}

macro_rules! impl_encode_int {
    ($($t:ty),+) => {$(
        impl Encode for $t {
            fn encode(&self, out: &mut Writer) -> Result<(), Error> {
                use std::io::Write as _;
                let _ = write!(out.out, "{self}");
                Ok(())
            }
        }
    )+};
}
impl_encode_int!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl Encode for bool {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.push_raw(if *self { "true" } else { "false" });
        Ok(())
    }
}

impl Encode for str {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.write_str(self);
        Ok(())
    }
}

impl Encode for String {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.write_str(self.as_str());
        Ok(())
    }
}

impl Encode for () {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.push_raw("null");
        Ok(())
    }
}

impl<T: Encode> Encode for Option<T> {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        match self {
            Some(v) => v.encode(out),
            None => {
                out.push_raw("null");
                Ok(())
            }
        }
    }
}

impl<T: Encode> Encode for [T] {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        out.push_byte(b'[');
        for (i, item) in self.iter().enumerate() {
            if i != 0 {
                out.push_byte(b',');
            }
            item.encode(out)?;
        }
        out.push_byte(b']');
        Ok(())
    }
}

impl<T: Encode> Encode for Vec<T> {
    fn encode(&self, out: &mut Writer) -> Result<(), Error> {
        self.as_slice().encode(out)
    }
}

enum Segment {
    Key(Cow<'static, str>),
    Index(usize),
}

/// Tracks the current RFC 6901 JSON Pointer path during decoding.
pub struct Path {
    segments: Vec<Segment>,
}

impl Path {
    pub fn new() -> Self {
        Self {
            segments: Vec::new(),
        }
    }

    pub fn push_static(&mut self, key: &'static str) {
        self.segments.push(Segment::Key(Cow::Borrowed(key)));
    }

    pub fn push_key(&mut self, key: String) {
        self.segments.push(Segment::Key(Cow::Owned(key)));
    }

    pub fn push_index(&mut self, index: usize) {
        self.segments.push(Segment::Index(index));
    }

    pub fn pop(&mut self) {
        self.segments.pop();
    }

    pub fn format(&self) -> String {
        if self.segments.is_empty() {
            return "/".into();
        }
        let mut out = String::new();
        for seg in &self.segments {
            out.push('/');
            match seg {
                Segment::Key(k) => {
                    for ch in k.chars() {
                        match ch {
                            '~' => out.push_str("~0"),
                            '/' => out.push_str("~1"),
                            c => out.push(c),
                        }
                    }
                }
                Segment::Index(i) => {
                    use std::fmt::Write as _;
                    let _ = write!(out, "{i}");
                }
            }
        }
        out
    }

    pub fn error(&self, message: impl Into<String>) -> Error {
        Error::new(self.format(), message)
    }

    pub fn missing(&mut self, key: &'static str) -> Error {
        self.push_static(key);
        let err = self.error("missing required field");
        self.pop();
        err
    }

    pub fn check_member(&self, value: &str, allowed: &[&str]) -> Result<(), Error> {
        if allowed.contains(&value) {
            Ok(())
        } else {
            Err(self.error(format!("unexpected enum value {value:?}")))
        }
    }
}

impl Default for Path {
    fn default() -> Self {
        Self::new()
    }
}

/// Saved reader cursor for tagged-enum two-pass object inspection.
#[derive(Clone, Copy)]
pub struct Mark {
    pos: usize,
    depth: usize,
}

/// Strict RFC 8259 JSON reader.
pub struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            depth: 0,
        }
    }

    pub fn mark(&self) -> Mark {
        Mark {
            pos: self.pos,
            depth: self.depth,
        }
    }

    pub fn restore(&mut self, mark: Mark) {
        self.pos = mark.pos;
        self.depth = mark.depth;
    }

    pub fn space(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\r' | b'\n' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    pub fn peek(&mut self) -> Option<u8> {
        self.space();
        self.bytes.get(self.pos).copied()
    }

    fn next_raw(&mut self, path: &Path) -> Result<u8, Error> {
        let &b = self
            .bytes
            .get(self.pos)
            .ok_or_else(|| path.error("unexpected end of JSON"))?;
        self.pos += 1;
        Ok(b)
    }

    pub fn take(&mut self, byte: u8) -> bool {
        self.space();
        if self.bytes.get(self.pos) == Some(&byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, byte: u8, path: &Path) -> Result<(), Error> {
        if self.take(byte) {
            Ok(())
        } else {
            Err(path.error(format!("expected `{}`", char::from(byte))))
        }
    }

    fn expect_literal(&mut self, lit: &[u8], path: &Path) -> Result<(), Error> {
        self.space();
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(path.error(format!(
                "invalid JSON token (expected {})",
                std::str::from_utf8(lit).unwrap_or("literal")
            )))
        }
    }

    pub fn end(&mut self, path: &Path) -> Result<(), Error> {
        self.space();
        if self.pos != self.bytes.len() {
            return Err(path.error("trailing bytes after JSON value"));
        }
        Ok(())
    }

    fn open(&mut self, byte: u8, expected: &str, path: &Path) -> Result<(), Error> {
        match self.peek() {
            Some(b) if b == byte => {
                if self.depth >= MAX_DEPTH {
                    return Err(path.error("JSON nests deeper than 127 levels"));
                }
                self.pos += 1;
                self.depth += 1;
                Ok(())
            }
            Some(other) => Err(self.mismatch(expected, other, path)),
            None => Err(path.error("unexpected end of JSON")),
        }
    }

    fn close(&mut self) {
        self.depth -= 1;
    }

    pub fn mismatch(&self, expected: &str, found: u8, path: &Path) -> Error {
        path.error(format!("expected {expected}, got {}", kind_of(found)))
    }

    pub fn read_null(&mut self, path: &Path) -> Result<(), Error> {
        match self.peek() {
            Some(b'n') => self.expect_literal(b"null", path),
            Some(other) => Err(self.mismatch("null", other, path)),
            None => Err(path.error("unexpected end of JSON")),
        }
    }

    pub fn read_bool(&mut self, path: &Path) -> Result<bool, Error> {
        match self.peek() {
            Some(b't') => {
                self.expect_literal(b"true", path)?;
                Ok(true)
            }
            Some(b'f') => {
                self.expect_literal(b"false", path)?;
                Ok(false)
            }
            Some(other) => Err(self.mismatch("a bool", other, path)),
            None => Err(path.error("unexpected end of JSON")),
        }
    }

    pub fn read_string(&mut self, path: &Path) -> Result<String, Error> {
        match self.peek() {
            Some(b'"') => self.pos += 1,
            Some(other) => return Err(self.mismatch("a string", other, path)),
            None => return Err(path.error("unexpected end of JSON")),
        }
        let start = self.pos;
        let mut out = String::new();
        let mut plain_start = start;
        loop {
            let b = self.next_raw(path)?;
            match b {
                b'"' => {
                    let tail = std::str::from_utf8(&self.bytes[plain_start..self.pos - 1])
                        .map_err(|_| path.error("invalid UTF-8 in JSON string"))?;
                    if out.is_empty() {
                        return Ok(tail.to_owned());
                    }
                    out.push_str(tail);
                    return Ok(out);
                }
                b'\\' => {
                    let chunk = std::str::from_utf8(&self.bytes[plain_start..self.pos - 1])
                        .map_err(|_| path.error("invalid UTF-8 in JSON string"))?;
                    out.push_str(chunk);
                    let esc = self.next_raw(path)?;
                    let ch = match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{0008}',
                        b'f' => '\u{000c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.read_unicode_escape(path)?,
                        _ => return Err(path.error("invalid escape sequence in JSON string")),
                    };
                    out.push(ch);
                    plain_start = self.pos;
                }
                0..=0x1f => {
                    return Err(path.error("unescaped control character in JSON string"));
                }
                _ => {}
            }
        }
    }

    fn read_hex4(&mut self, path: &Path) -> Result<u16, Error> {
        let mut val = 0u16;
        for _ in 0..4 {
            let d = char::from(self.next_raw(path)?)
                .to_digit(16)
                .ok_or_else(|| path.error("invalid \\u escape in JSON string"))?;
            val = (val << 4) | (d as u16);
        }
        Ok(val)
    }

    fn read_unicode_escape(&mut self, path: &Path) -> Result<char, Error> {
        let high = self.read_hex4(path)?;
        let cp = if (0xd800..0xdc00).contains(&high) {
            if self.next_raw(path)? != b'\\' || self.next_raw(path)? != b'u' {
                return Err(path.error("unpaired high surrogate in JSON string"));
            }
            let low = self.read_hex4(path)?;
            if !(0xdc00..0xe000).contains(&low) {
                return Err(path.error("invalid low surrogate in JSON string"));
            }
            0x10000 + (u32::from(high - 0xd800) << 10) + u32::from(low - 0xdc00)
        } else {
            u32::from(high)
        };
        char::from_u32(cp).ok_or_else(|| path.error("unpaired surrogate in JSON string"))
    }

    pub fn read_f64(&mut self, path: &Path) -> Result<f64, Error> {
        self.space();
        let Some(&first) = self.bytes.get(self.pos) else {
            return Err(path.error("unexpected end of JSON"));
        };
        if !matches!(first, b'-' | b'0'..=b'9') {
            return Err(self.mismatch("a number", first, path));
        }
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        match self.bytes.get(self.pos) {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                    self.pos += 1;
                }
            }
            _ => return Err(path.error("invalid JSON number")),
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            if !self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                return Err(path.error("invalid JSON number fraction"));
            }
            while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                self.pos += 1;
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                return Err(path.error("invalid JSON number exponent"));
            }
            while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                self.pos += 1;
            }
        }
        // SAFETY: only ASCII bytes `-`, `+`, `.`, `e`, `E`, `0..=9` were consumed.
        let lexeme = unsafe { std::str::from_utf8_unchecked(&self.bytes[start..self.pos]) };
        let value: f64 = lexeme
            .parse()
            .map_err(|_| path.error("invalid JSON number"))?;
        if !value.is_finite() {
            return Err(path.error("JSON number overflows finite f64"));
        }
        Ok(value)
    }

    /// Reads a JSON object, invoking `on_field` for each member key in order.
    pub fn object(
        &mut self,
        path: &mut Path,
        mut on_field: impl FnMut(&str, &mut Self, &mut Path) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.open(b'{', "an object", path)?;
        if self.take(b'}') {
            self.close();
            return Ok(());
        }
        loop {
            let key = self.read_string(path)?;
            self.expect(b':', path)?;
            on_field(&key, self, path)?;
            if self.take(b'}') {
                self.close();
                return Ok(());
            }
            self.expect(b',', path)?;
        }
    }

    /// Reads a JSON array, invoking `on_item` for each element index.
    pub fn array(
        &mut self,
        path: &mut Path,
        mut on_item: impl FnMut(usize, &mut Self, &mut Path) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.open(b'[', "an array", path)?;
        if self.take(b']') {
            self.close();
            return Ok(());
        }
        let mut idx = 0usize;
        loop {
            path.push_index(idx);
            let res = on_item(idx, self, path);
            path.pop();
            res?;
            idx += 1;
            if self.take(b']') {
                self.close();
                return Ok(());
            }
            self.expect(b',', path)?;
        }
    }

    /// Validates and skips any JSON value, enforcing syntax, depth, UTF-8, and finite numbers.
    pub fn skip(&mut self, path: &mut Path) -> Result<(), Error> {
        match self.peek() {
            Some(b'"') => self.read_string(path).map(|_| ()),
            Some(b'n') => self.expect_literal(b"null", path),
            Some(b't') => self.expect_literal(b"true", path),
            Some(b'f') => self.expect_literal(b"false", path),
            Some(b'-' | b'0'..=b'9') => self.read_f64(path).map(|_| ()),
            Some(b'[') => self.array(path, |_, r, p| r.skip(p)),
            Some(b'{') => self.object(path, |_, r, p| r.skip(p)),
            Some(other) => Err(path.error(format!("unexpected byte 0x{other:02x} in JSON"))),
            None => Err(path.error("unexpected end of JSON")),
        }
    }

    /// Reads one typed field value while tracking `key` on `path`.
    pub fn field<T: Decode>(&mut self, path: &mut Path, key: &'static str) -> Result<T, Error> {
        path.push_static(key);
        let res = T::decode(self, path);
        path.pop();
        res
    }

    /// Peeks the `"$"` variant tag of an upcoming tagged-enum object, rewinding the cursor.
    pub fn peek_variant_tag(&mut self, path: &mut Path) -> Result<String, Error> {
        let mark = self.mark();
        let mut tag = None;
        self.object(path, |key, r, p| {
            if key == "$" {
                p.push_static("$");
                let res = r.read_string(p);
                p.pop();
                tag = Some(res?);
                Ok(())
            } else {
                r.skip(p)
            }
        })?;
        self.restore(mark);
        tag.ok_or_else(|| path.error("missing variant tag field `$`"))
    }
}

fn kind_of(byte: u8) -> &'static str {
    match byte {
        b'n' => "null",
        b't' | b'f' => "a bool",
        b'"' => "a string",
        b'-' | b'0'..=b'9' => "a number",
        b'[' => "an array",
        b'{' => "an object",
        _ => "invalid JSON",
    }
}

/// Types that decode from JSON for `http::Reply::json` and `json::decode`.
pub trait Decode: Sized {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error>;
}

impl Decode for f64 {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        reader.read_f64(path)
    }
}

impl Decode for f32 {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        let n = reader.read_f64(path)? as f32;
        if !n.is_finite() {
            return Err(path.error("JSON number overflows finite f32"));
        }
        Ok(n)
    }
}

macro_rules! impl_decode_int {
    ($($t:ty),+) => {$(
        impl Decode for $t {
            fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
                let n = reader.read_f64(path)?;
                if n.fract() != 0.0 || n < (<$t>::MIN as f64) || n > (<$t>::MAX as f64) {
                    return Err(path.error(concat!("expected an integer fitting ", stringify!($t))));
                }
                Ok(n as $t)
            }
        }
    )+};
}
impl_decode_int!(u32, u64, i32, i64, usize);

impl Decode for bool {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        reader.read_bool(path)
    }
}

impl Decode for String {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        reader.read_string(path)
    }
}

impl Decode for () {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        reader.read_null(path)
    }
}

impl<T: Decode> Decode for Option<T> {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        if reader.peek() == Some(b'n') {
            reader.read_null(path)?;
            Ok(None)
        } else {
            T::decode(reader, path).map(Some)
        }
    }
}

impl<T: Decode> Decode for Vec<T> {
    fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
        let mut items = Vec::new();
        reader.array(path, |_, r, p| {
            items.push(T::decode(r, p)?);
            Ok(())
        })?;
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Note {
        id: String,
        title: String,
        note: Option<String>,
        done: bool,
    }

    impl Encode for Note {
        fn encode(&self, out: &mut Writer) -> Result<(), Error> {
            out.push_raw("{\"id\":");
            self.id.encode(out)?;
            out.push_raw(",\"title\":");
            self.title.encode(out)?;
            out.push_raw(",\"note\":");
            self.note.encode(out)?;
            out.push_raw(",\"done\":");
            self.done.encode(out)?;
            out.push_byte(b'}');
            Ok(())
        }
    }

    impl Decode for Note {
        fn decode(reader: &mut Reader<'_>, path: &mut Path) -> Result<Self, Error> {
            let mut id = None;
            let mut title = None;
            let mut note = None;
            let mut done = None;
            reader.object(path, |key, r, p| match key {
                "id" => {
                    p.push_static("id");
                    let v = String::decode(r, p);
                    p.pop();
                    id = Some(v?);
                    Ok(())
                }
                "title" => {
                    p.push_static("title");
                    let v = String::decode(r, p);
                    p.pop();
                    title = Some(v?);
                    Ok(())
                }
                "note" => {
                    p.push_static("note");
                    let v = Option::<String>::decode(r, p);
                    p.pop();
                    note = Some(v?);
                    Ok(())
                }
                "done" => {
                    p.push_static("done");
                    let v = bool::decode(r, p);
                    p.pop();
                    done = Some(v?);
                    Ok(())
                }
                _ => r.skip(p),
            })?;
            Ok(Self {
                id: id.ok_or_else(|| {
                    path.push_static("id");
                    let e = path.error("missing required field");
                    path.pop();
                    e
                })?,
                title: title.ok_or_else(|| {
                    path.push_static("title");
                    let e = path.error("missing required field");
                    path.pop();
                    e
                })?,
                note: note.unwrap_or(None),
                done: done.ok_or_else(|| {
                    path.push_static("done");
                    let e = path.error("missing required field");
                    path.pop();
                    e
                })?,
            })
        }
    }

    #[test]
    fn round_trips_primitives_strings_escapes_and_surrogates() {
        let s = "a\"b\\c\x00\x08\x0c\n\r\t😀héllo";
        let encoded = to_string(s).unwrap();
        assert_eq!(from_str::<String>(&encoded).unwrap(), s);
        assert_eq!(from_str::<String>(r#""\uD83D\uDE00""#).unwrap(), "😀");
        assert_eq!(from_str::<String>(r#""a\/b""#).unwrap(), "a/b");
        assert_eq!(to_string(&-0.0f64).unwrap(), "0");
        assert_eq!(to_string(&42.0f64).unwrap(), "42");
        assert!(encode(&f64::NAN).is_err());
        assert!(encode(&f64::INFINITY).is_err());
        assert_eq!(to_string(&()).unwrap(), "null");
        assert_eq!(from_str::<()>(" null ").unwrap(), ());
    }

    #[test]
    fn enforces_declared_source_rules_and_reports_paths() {
        // Extra fields skipped, absent option -> None, duplicate key -> last wins, escaped key matches.
        let notes: Vec<Note> = from_str(
            r#"[{"id":"1","ti\u0074le":"old","title":"new","done":true,"extra":{"nested":[1,2,3]}}]"#,
        )
        .unwrap();
        assert_eq!(
            notes,
            vec![Note {
                id: "1".into(),
                title: "new".into(),
                note: None,
                done: true,
            }]
        );

        // Wrong type names exact path.
        let err = from_str::<Vec<Note>>(
            r#"[{"id":"1","title":"ok","done":true},{"id":"2","title":42,"done":false}]"#,
        )
        .unwrap_err();
        assert_eq!(err.path, "/1/title");
        assert!(
            err.message.contains("string") && err.message.contains("number"),
            "{err}"
        );

        // Missing required field names exact path.
        let err = from_str::<Vec<Note>>(r#"[{"id":"1","done":true}]"#).unwrap_err();
        assert_eq!(err.path, "/0/title");
        assert!(err.message.contains("missing"), "{err}");

        // Overflowing number refused even inside a skipped field.
        assert!(from_str::<Note>(r#"{"id":"1","title":"a","done":true,"x":1e400}"#).is_err());
        assert!(
            from_str::<Note>(r#"{"id":"1","title":"a","done":true,"x":1.7976931348623159e308}"#)
                .is_err()
        );
        assert!(
            from_str::<Note>(r#"{"id":"1","title":"a","done":true,"x":1.7976931348623157e308}"#)
                .is_ok()
        );

        // Strict RFC 8259 refusals: lone surrogates, unescaped control chars, trailing commas,
        // leading zeros, trailing garbage, depth > 127, bad UTF-8.
        for bad in [
            r#""\uD83D""#.as_bytes(),
            r#""\uDC00""#.as_bytes(),
            b"\"a\nb\"",
            b"\"a\x00b\"",
            b"[1,]",
            b"01",
            b"-01",
            b"+1",
            b".5",
            b"1.",
            b"1e",
            b"true false",
            b"",
            b"\"\xff\"",
        ] {
            assert!(
                decode::<String>(bad).is_err()
                    && decode::<f64>(bad).is_err()
                    && decode::<Vec<f64>>(bad).is_err(),
                "expected refusal for {:?}",
                String::from_utf8_lossy(bad)
            );
        }

        // Depth 127 allowed, depth 128 refused (including inside skipped fields).
        let deep_ok = format!(
            "{{\"id\":\"1\",\"title\":\"a\",\"done\":true,\"x\":{}{}}}",
            "[".repeat(126),
            "]".repeat(126)
        );
        assert!(from_str::<Note>(&deep_ok).is_ok());
        let deep_bad = format!(
            "{{\"id\":\"1\",\"title\":\"a\",\"done\":true,\"x\":{}{}}}",
            "[".repeat(127),
            "]".repeat(127)
        );
        assert!(from_str::<Note>(&deep_bad).is_err());
    }
}
