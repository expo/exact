//! Interned strings by id.
//!
//! Static and mapped plans borrow pre-validated UTF-8 spans directly from the
//! input bytes with four-byte string entries and zero per-lookup UTF-8 revalidation.
//! Owned plans keep the validated text together so looking up an id never scans
//! an owned string again. Later additions keep their ids.

use crate::{
    bytes::{from_utf8, Reader},
    Opcode, Operand, Plan, PlanError,
};
use alloc::{borrow::ToOwned, boxed::Box, collections::BTreeMap, string::String, vec, vec::Vec};

/// A group of at most 65,536 strings needs at most that many spans.
/// Even a pool of long strings can keep a four-byte entry per id.
const IDS_PER_GROUP: usize = u16::MAX as usize + 1;

#[derive(Clone, Copy)]
struct Word {
    span: u16,
    /// An end at or beyond u16::MAX is always the end of the span.
    end: u16,
}

#[derive(Clone)]
struct StaticPool {
    raw: &'static [u8],
    words: Box<[Word]>,
    spans: Box<[&'static str]>,
    groups: Box<[u32]>,
}

impl StaticPool {
    fn decode(
        n: usize,
        r: &mut Reader<'_>,
        whole: &[u8],
        lent: &'static [u8],
    ) -> Result<Self, PlanError> {
        let raw = &lent[whole.len() - r.remaining()..];
        let mut words = Vec::with_capacity(r.reserve(n, 4));
        let mut spans = Vec::new();
        let mut groups = Vec::new();
        let mut first = 0;
        let mut base = 0;
        let mut end = 0;
        let span = |range| from_utf8(&raw[range]).map_err(|_| PlanError::BadUtf8);
        for id in 0..n {
            let len = match r.count() {
                Ok(n) => n,
                Err(error) => {
                    // Bad text before a damaged length wins.
                    span(base..end)?;
                    return Err(error);
                }
            };
            r.bytes(len)?;
            let next = raw.len() - r.remaining();
            u32::try_from(next).map_err(|_| PlanError::BadCount(u32::MAX))?;
            // ASCII lengths can stay between the strings. A string too
            // long for an offset occupies its own span.
            if id % IDS_PER_GROUP == 0 || len & 0x8080_8080 != 0 || next - base > u16::MAX as usize
            {
                if id != 0 {
                    spans.push(span(base..end)?);
                }
                base = end + 4;
                if id % IDS_PER_GROUP == 0 {
                    first = spans.len();
                    groups.push(first as u32);
                }
            }
            end = next;
            words.push(Word {
                span: (spans.len() - first) as u16,
                end: (end - base).min(u16::MAX as usize) as u16,
            });
        }
        spans.push(span(base..end)?);
        Ok(Self {
            raw: &raw[..end],
            words: words.into_boxed_slice(),
            spans: spans.into_boxed_slice(),
            groups: groups.into_boxed_slice(),
        })
    }

    #[inline]
    fn get(&self, id: usize) -> Option<&'static str> {
        let word = self.words.get(id)?;
        let text = self.spans[self.groups[id / IDS_PER_GROUP] as usize + word.span as usize];
        let start = if id % IDS_PER_GROUP != 0 && self.words[id - 1].span == word.span {
            self.words[id - 1].end as usize + 4
        } else {
            0
        };
        let end = if word.end == u16::MAX {
            text.len()
        } else {
            word.end as usize
        };
        text.get(start..end)
    }
}

#[derive(Clone, Default)]
enum Pool {
    #[default]
    Empty,
    /// Validated flat UTF-8 text without wire lengths.
    Text { text: Box<str>, ends: Box<[u32]> },
    /// Pre-validated zero-copy spans sliced directly from static or mapped wire bytes.
    Static(Box<StaticPool>),
}

/// A plan's strings by id: the pool its bytes decoded to, then those interned since.
#[derive(Clone, Default)]
pub struct Strings {
    pool: Pool,
    /// Strings interned after the decode; their ids follow the pool's.
    extra: Vec<String>,
    pub(crate) catalogs: Option<Box<crate::strings::CatalogChecks>>,
}

impl Strings {
    /// Decode the pool at `r`, which reads `whole`; `lent` is `whole` when it
    /// lives as long as the program, so the pool stays in it.
    #[cfg(test)]
    pub(crate) fn decode(
        r: &mut Reader<'_>,
        whole: &[u8],
        lent: Option<&'static [u8]>,
    ) -> Result<Self, PlanError> {
        let n = r.count()?;
        Self::decode_count(n, r, whole, lent)
    }

    /// Decode a non-empty string pool signaled by `pool_mask` bit 0 in Format-7.
    pub(crate) fn decode_nonempty(
        r: &mut Reader<'_>,
        whole: &[u8],
        lent: Option<&'static [u8]>,
    ) -> Result<Self, PlanError> {
        let n = r.count()?;
        if n == 0 {
            return Err(PlanError::BadCount(0));
        }
        Self::decode_count(n, r, whole, lent)
    }

    fn decode_count(
        n: usize,
        r: &mut Reader<'_>,
        whole: &[u8],
        lent: Option<&'static [u8]>,
    ) -> Result<Self, PlanError> {
        if n == 0 {
            return Ok(Strings::default());
        }
        if let Some(bytes) = lent {
            let static_pool = StaticPool::decode(n, r, whole, bytes)?;
            return Ok(Strings {
                pool: Pool::Static(Box::new(static_pool)),
                extra: Vec::new(),
                catalogs: None,
            });
        }
        // Count only complete records. The consuming pass must report an
        // earlier UTF-8 error before any later malformed length.
        let mut total = 0usize;
        {
            let mut scan = r.clone();
            for _ in 0..n {
                let Ok(len) = scan.count() else { break };
                if scan.bytes(len).is_err() {
                    break;
                }
                total += len;
            }
        }
        let mut ends = Vec::with_capacity(r.reserve(n, 4));
        let mut text = String::with_capacity(total);
        for _ in 0..n {
            let word = r.str()?;
            text.push_str(word);
            ends.push(u32::try_from(text.len()).map_err(|_| PlanError::BadCount(u32::MAX))?);
        }
        Ok(Strings {
            pool: Pool::Text {
                text: text.into_boxed_str(),
                ends: ends.into_boxed_slice(),
            },
            extra: Vec::new(),
            catalogs: None,
        })
    }

    #[inline]
    fn pooled_len(&self) -> usize {
        match &self.pool {
            Pool::Empty => 0,
            Pool::Text { ends, .. } => ends.len(),
            Pool::Static(pool) => pool.words.len(),
        }
    }

    /// How many strings have ids.
    #[inline]
    pub fn len(&self) -> usize {
        self.pooled_len() + self.extra.len()
    }

    /// Whether none has.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The string with id `id`, if there is one.
    #[inline]
    pub fn get(&self, id: usize) -> Option<&str> {
        match &self.pool {
            Pool::Empty => self.extra.get(id).map(String::as_str),
            Pool::Text { text, ends } => match ends.get(id) {
                Some(&end) => {
                    let start = if id == 0 { 0 } else { ends[id - 1] as usize };
                    text.get(start..end as usize)
                }
                None => self.extra.get(id - ends.len()).map(String::as_str),
            },
            Pool::Static(pool) => match pool.get(id) {
                Some(s) => Some(s),
                None => self.extra.get(id - pool.words.len()).map(String::as_str),
            },
        }
    }

    /// Every string, by id.
    pub fn iter(&self) -> StringsIter<'_> {
        StringsIter {
            strings: self,
            front: 0,
            back: self.len(),
        }
    }

    /// Intern `s` with the next id, `len()` before the call.
    pub fn push(&mut self, s: impl Into<String>) {
        self.extra.push(s.into());
    }

    /// Intern each, with the ids from `len()` on.
    pub fn extend<I: IntoIterator<Item = String>>(&mut self, strings: I) {
        self.extra.extend(strings);
    }

    /// Replace the string with id `id`.
    pub fn set(&mut self, id: usize, s: impl Into<String>) {
        let pooled = self.pooled_len();
        if id < pooled {
            // A pooled string moves out of the pool: the ids after it stay.
            let mut all = Vec::with_capacity(self.len());
            for i in 0..pooled {
                all.push(self[i].to_owned());
            }
            all.append(&mut self.extra);
            self.pool = Pool::Empty;
            self.extra = all;
        }
        let offset = self.pooled_len();
        self.extra[id - offset] = s.into();
    }

    /// Which plan's strings these are, for a cache keyed by the plan: the
    /// address of their backing storage or offset table.
    pub fn identity(&self) -> usize {
        match &self.pool {
            Pool::Empty => self.extra.as_ptr() as usize,
            Pool::Static(pool) => pool.raw.as_ptr() as usize,
            // Even a nonempty pool may consist entirely of empty strings.
            Pool::Text { ends, .. } => ends.as_ptr() as usize,
        }
    }

    /// Whether the decoded pool borrows permanent static/mapped bytes.
    #[doc(hidden)]
    pub fn is_lent(&self) -> bool {
        matches!(self.pool, Pool::Static(_))
    }
}

impl Plan {
    /// Remove the strings that no table row or instruction names, and keep one copy of equal
    /// strings. The rest keep their order, so design values stay after the strings of the
    /// bytecode. A plan with an invalid string id or code range is left as it is.
    pub fn compact_strings(&mut self) {
        let mut live = vec![false; self.strings.len()];
        let mut valid = true;
        self.each_table_string(&mut |id| match live.get_mut(id.0 as usize) {
            Some(used) => *used = true,
            None => valid = false,
        });
        let mut code = self.code.to_vec();
        let Some(operands) = self.code_strings(&code).filter(|_| valid) else {
            return;
        };
        for &(_, id) in &operands {
            live[id] = true;
        }
        let mut ids = vec![0u32; live.len()];
        let mut first = BTreeMap::new();
        let mut kept = Strings::default();
        for (id, text) in self.strings.iter().enumerate().filter(|(id, _)| live[*id]) {
            ids[id] = *first.entry(text).or_insert_with(|| {
                kept.push(text);
                kept.len() as u32 - 1
            });
        }
        if kept.len() == live.len() {
            return;
        }
        self.each_table_string_mut(&mut |id| *id = ids[*id as usize]);
        for &(at, id) in &operands {
            code[at..at + 4].copy_from_slice(&ids[id].to_le_bytes());
        }
        if !operands.is_empty() {
            self.replace_code(code);
        }
        self.strings = kept;
    }

    /// The offset and string id of every string operand in `code`, this plan's whole pool.
    /// `None` if it does not decode, names a string that is not there, or a body starts inside
    /// an instruction and so could read a string that this scan does not see.
    pub(crate) fn code_strings(&self, code: &[u8]) -> Option<Vec<(usize, usize)>> {
        let mut r = Reader::new(code);
        let mut starts = vec![false; code.len()];
        let mut found = Vec::new();
        while !r.is_empty() {
            starts[r.position()] = true;
            for operand in Opcode::from_wire(r.u8().ok()?)?.operands() {
                let at = r.position();
                match operand {
                    Operand::U8 | Operand::Enum(_) => {
                        r.u8().ok()?;
                    }
                    Operand::U16 => {
                        r.u16().ok()?;
                    }
                    Operand::U32 | Operand::Idx(_) => {
                        r.u32().ok()?;
                    }
                    Operand::F64 => {
                        r.f64().ok()?;
                    }
                    Operand::Str => {
                        let id = r.u32().ok()? as usize;
                        self.strings.get(id)?;
                        found.push((at, id));
                    }
                }
            }
        }
        // Table-only comparisons omit the code pool but retain body offsets.
        let mut whole = true;
        if !code.is_empty() {
            self.each_code(&mut |c| {
                whole &= c.len == 0 || starts.get(c.offset as usize) == Some(&true);
            });
        }
        whole.then_some(found)
    }
}

/// Iterator over [`Strings`] by id.
pub struct StringsIter<'a> {
    strings: &'a Strings,
    front: usize,
    back: usize,
}

impl<'a> Iterator for StringsIter<'a> {
    type Item = &'a str;

    #[inline]
    fn next(&mut self) -> Option<&'a str> {
        if self.front >= self.back {
            return None;
        }
        let id = self.front;
        self.front += 1;
        Some(&self.strings[id])
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.back - self.front;
        (len, Some(len))
    }
}

impl<'a> DoubleEndedIterator for StringsIter<'a> {
    #[inline]
    fn next_back(&mut self) -> Option<&'a str> {
        if self.front >= self.back {
            return None;
        }
        self.back -= 1;
        Some(&self.strings[self.back])
    }
}

impl ExactSizeIterator for StringsIter<'_> {}

impl core::ops::Index<usize> for Strings {
    type Output = str;
    fn index(&self, id: usize) -> &str {
        self.get(id)
            .unwrap_or_else(|| panic!("string id {id} of {}", self.len()))
    }
}

impl<'a> IntoIterator for &'a Strings {
    type Item = &'a str;
    type IntoIter = StringsIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl core::fmt::Debug for Strings {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl PartialEq for Strings {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytes::Writer;
    use alloc::{format, string::ToString};

    fn encoded(strings: &[&str]) -> Vec<u8> {
        let mut w = Writer::default();
        w.u32(strings.len() as u32);
        for s in strings {
            w.string(s);
        }
        w.u32(7);
        w.into_vec()
    }

    #[test]
    fn decoded_strings_read_in_place_and_extend() {
        let bytes = encoded(&["", "a", "héllo", "b"]);
        let mut r = Reader::new(&bytes);
        let mut strings = Strings::decode(&mut r, &bytes, None).unwrap();
        assert_eq!(r.remaining(), 4, "the pool ends where its last string does");
        assert_eq!(strings.len(), 4);
        assert_eq!(strings.get(2), Some("héllo"));
        assert_eq!(&strings[0], "");
        assert_eq!(strings.get(4), None);
        strings.push("after");
        assert_eq!(strings.get(4), Some("after"));
        assert_eq!(
            strings.iter().collect::<Vec<_>>(),
            ["", "a", "héllo", "b", "after"]
        );
        assert_eq!(strings.iter().position(|s| s == "b"), Some(3));
        assert_eq!(
            format!("{strings:?}"),
            r#"["", "a", "héllo", "b", "after"]"#
        );
        strings.set(1, "A");
        assert_eq!(
            strings.iter().collect::<Vec<_>>(),
            ["", "A", "héllo", "b", "after"]
        );
    }

    #[test]
    fn owned_pool_keeps_only_validated_text_between_strings() {
        let words = ["", "é", "", "東京", "\0", "🦀", ""];
        let bytes = encoded(&words);
        let pool = Strings::decode(&mut Reader::new(&bytes), &bytes, None).unwrap();
        assert!(pool.iter().eq(words));
        for index in 1..words.len() {
            assert_eq!(
                pool[index - 1].as_bytes().as_ptr_range().end,
                pool[index].as_ptr()
            );
        }
        assert_eq!(encoded(&pool.iter().collect::<Vec<_>>()), bytes);
    }

    #[test]
    fn a_static_plan_lends_its_bytes() {
        let words = ["", "yz", "é", "", "🦀"];
        let bytes: &'static [u8] = Box::leak(encoded(&words).into_boxed_slice());
        let mut r = Reader::new(bytes);
        let strings = Strings::decode(&mut r, bytes, Some(bytes)).unwrap();
        assert!(strings.iter().eq(words));
        let range = bytes.as_ptr_range();
        assert!(strings.iter().all(|text| range.contains(&text.as_ptr())));
    }

    #[test]
    fn static_spans_handle_high_bit_lengths_empty_boundaries_and_multi_page_lookup() {
        let s128 = "a".repeat(128);
        let s200 = "é".repeat(100);
        let s256 = "b".repeat(256);
        let s384 = "c".repeat(384);
        let s9000 = "d".repeat(9000);
        let mut words: Vec<String> = vec![
            s200.clone(),
            String::new(),
            s128.clone(),
            String::new(),
            "short".into(),
            s256.clone(),
            s384.clone(),
            s9000.clone(),
            String::new(),
        ];
        for i in 0..600 {
            words.push(format!("label/section/{i}/item"));
        }
        let refs: Vec<&str> = words.iter().map(String::as_str).collect();
        let bytes: &'static [u8] = Box::leak(encoded(&refs).into_boxed_slice());
        let mut r = Reader::new(bytes);
        let strings = Strings::decode(&mut r, bytes, Some(bytes)).unwrap();
        assert!(strings.is_lent());
        assert_eq!(strings.len(), refs.len());
        let range = bytes.as_ptr_range();
        for (i, expected) in refs.iter().enumerate() {
            let got = strings.get(i).unwrap();
            assert_eq!(got, *expected, "mismatch at id {i}");
            assert!(range.contains(&got.as_ptr()), "id {i} not borrowed");
        }
        assert!(strings.iter().eq(refs.iter().copied()));
        assert!(strings.iter().rev().eq(refs.iter().rev().copied()));
        assert_eq!(encoded(&strings.iter().collect::<Vec<_>>()), bytes);
    }

    #[test]
    fn mapped_strings_cross_group_and_offset_limits() {
        let long = "é".repeat(32_769);
        let mut words = vec![""; IDS_PER_GROUP + 2];
        words[IDS_PER_GROUP - 1] = "last";
        words[IDS_PER_GROUP] = &long;
        words[IDS_PER_GROUP + 1] = "next";
        let bytes = encoded(&words).leak();
        let strings = Strings::decode(&mut Reader::new(bytes), bytes, Some(bytes)).unwrap();
        assert!(strings.iter().eq(words));
    }

    #[test]
    fn static_pool_reports_bad_utf8_before_later_truncation() {
        let mut w = Writer::default();
        w.u32(3);
        w.u32(2);
        w.bytes(&[0xff, 0xfe]);
        w.u32(10);
        w.bytes(b"short");
        let bytes: &'static [u8] = Box::leak(w.into_vec().into_boxed_slice());
        assert_eq!(
            Strings::decode(&mut Reader::new(bytes), bytes, Some(bytes)).err(),
            Some(PlanError::BadUtf8)
        );
    }

    #[test]
    fn even_pools_of_empty_strings_have_distinct_cache_keys() {
        let bytes = encoded(&["", ""]);
        let pool = Strings::decode(&mut Reader::new(&bytes), &bytes, None).unwrap();
        let copy = pool.clone();
        assert_eq!(copy, pool);
        assert_ne!(copy.identity(), pool.identity());
    }

    #[test]
    fn bad_utf8_is_refused_at_decode() {
        let mut w = Writer::default();
        w.u32(1);
        w.u32(2);
        w.bytes(&[0xff, 0xfe]);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        assert!(matches!(
            Strings::decode(&mut r, &bytes, None),
            Err(PlanError::BadUtf8)
        ));
    }

    #[test]
    fn equal_by_content_whatever_holds_them() {
        let bytes = encoded(&["p", "q"]);
        let decoded = Strings::decode(&mut Reader::new(&bytes), &bytes, None).unwrap();
        let mut built = Strings::default();
        built.extend(["p".to_string(), "q".to_string()]);
        assert_eq!(decoded, built);
        built.push("r");
        assert_ne!(decoded, built);
    }
}
