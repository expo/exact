//! Lists that leave out the items an answer spells wrong (LLP 1016.005).
//!
//! The shape of such a list holds [`Shape::Skip`] around its item. A decoder that meets one
//! reports each item that it leaves out to the list's [`Skipped`]. The owner of the shape
//! takes the warnings after each answer.
use super::Shape;
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// One marked list of an app, and what the answer being read left out of it.
#[derive(Debug)]
pub struct Skipped {
    /// `Page.feed`, or the name of a source.
    list: Box<str>,
    tally: Mutex<Tally>,
}

#[derive(Debug, Default)]
struct Tally {
    received: usize,
    left_out: usize,
    first: Option<(usize, String)>,
}

impl Skipped {
    pub(crate) fn new(list: String) -> Arc<Self> {
        Arc::new(Self {
            list: list.into(),
            tally: Mutex::default(),
        })
    }

    /// The item at `at` was left out because of `why`.
    pub fn leave_out(&self, at: usize, why: impl FnOnce() -> String) {
        let mut tally = self.tally.lock().unwrap();
        tally.left_out += 1;
        tally.first.get_or_insert_with(|| (at, why()));
    }

    /// One copy of the list held this many items.
    pub fn received(&self, items: usize) {
        self.tally.lock().unwrap().received += items;
    }

    fn take(&self) -> Option<String> {
        let tally = std::mem::take(&mut *self.tally.lock().unwrap());
        let (at, why) = tally.first?;
        let Tally {
            received, left_out, ..
        } = tally;
        let all = if left_out == received {
            " The declared type is probably wrong."
        } else {
            ""
        };
        Some(format!(
            "{} left out {left_out} of {received} items. The first was item {at}: {why}.{all}",
            self.list
        ))
    }
}

impl Shape {
    /// The list to report to, when this is the item of a marked list.
    #[inline]
    pub fn skipped(&self) -> Option<&Skipped> {
        match self {
            Shape::Skip(_, list) => Some(list),
            _ => None,
        }
    }

    /// Refuse a string outside the enum that this shape declares.
    pub fn admits_text(&self, text: &str) -> Result<(), &'static str> {
        match self {
            Shape::OneOf(members) if members.iter().all(|m| **m != *text) => {
                Err("a string outside the declared enum")
            }
            #[cfg(exact_field_defaults)]
            Shape::Default(inner, _) => inner.admits_text(text),
            Shape::Skip(inner, _) | Shape::Option(inner) => inner.admits_text(text),
            _ => Ok(()),
        }
    }

    /// The declared maximum of the list that this shape wraps.
    fn maximum(&self) -> Option<usize> {
        match self {
            Shape::AtMost(_, maximum) => Some(*maximum as usize),
            #[cfg(exact_field_defaults)]
            Shape::Default(inner, _) => inner.maximum(),
            Shape::Skip(inner, _) => inner.maximum(),
            _ => None,
        }
    }

    /// Refuse a list of more items than this shape declares. [`is_limit`] knows the reason.
    pub fn admits_items(&self, received: usize) -> Result<(), String> {
        match self.maximum() {
            Some(maximum) if received > maximum => {
                Err(format!("list length {received}{LIMIT}{maximum}"))
            }
            _ => Ok(()),
        }
    }

    /// Mark a list, or an optional one, as `list`.
    pub(crate) fn skipping(&self, list: String) -> Self {
        match self {
            Shape::Option(inner) => Shape::Option(Arc::new(inner.skipping(list))),
            Shape::AtMost(inner, maximum) => {
                Shape::AtMost(Arc::new(inner.skipping(list)), *maximum)
            }
            Shape::List(item) => {
                Shape::List(Arc::new(Shape::Skip(item.clone(), Skipped::new(list))))
            }
            other => other.clone(),
        }
    }

    /// One warning for each marked list that left something out since the last call.
    pub fn take_skipped(&self) -> Vec<String> {
        let mut lines = Vec::new();
        self.collect_skipped(&mut Vec::new(), &mut lines);
        lines
    }

    fn collect_skipped(&self, seen: &mut Vec<*const Shape>, lines: &mut Vec<String>) {
        let mut inner = |shape: &Arc<Shape>, lines: &mut Vec<String>| {
            if !seen.contains(&Arc::as_ptr(shape)) {
                seen.push(Arc::as_ptr(shape));
                shape.collect_skipped(seen, lines);
            }
        };
        match self {
            Shape::Skip(item, list) => {
                lines.extend(list.take());
                inner(item, lines);
            }
            Shape::Option(item) | Shape::List(item) | Shape::AtMost(item, _) => inner(item, lines),
            #[cfg(exact_field_defaults)]
            Shape::Default(item, _) => inner(item, lines),
            Shape::Record(fields) => {
                let at = fields.as_ptr().cast();
                if !seen.contains(&at) {
                    seen.push(at);
                    for (_, field) in fields {
                        field.collect_skipped(seen, lines);
                    }
                }
            }
            Shape::Number | Shape::Bool | Shape::String | Shape::Unit | Shape::OneOf(_) => {}
        }
    }
}

const LIMIT: &str = " exceeds the declared maximum ";

/// Whether [`Shape::admits_items`] gave this reason, which no list can leave out.
fn is_limit(why: &str) -> bool {
    (why.rsplit_once(LIMIT)).is_some_and(|(_, maximum)| maximum.parse::<u32>().is_ok())
}

/// `answer`, a JSON text, without what the marked lists of `shape` leave out, for a reader
/// that does not know them. `pointer` leads to the value of that shape. The rest keeps its
/// spelling, so each number is read as before. None when the answer fails all the same.
pub fn mend(answer: &str, pointer: &[Cow<'_, str>], shape: &Shape) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(answer).ok()?;
    let mut out = String::with_capacity(answer.len());
    mend_at(answer.trim(), pointer, shape, &mut out)?.then_some(out)
}

/// Write the value at `pointer` in `text` as [`mend_value`] does, and the rest as it is.
fn mend_at(text: &str, pointer: &[Cow<'_, str>], shape: &Shape, out: &mut String) -> Option<bool> {
    let Some((token, rest)) = pointer.split_first() else {
        return mend_value(text, shape, out);
    };
    let mut fits = true;
    if text.starts_with('{') {
        let mut members = members(text)?;
        if let Some(member) = members.iter_mut().find(|member| member.name == *token) {
            fits = member.mend(|value, out| mend_at(value, rest, shape, out))?;
        }
        write_members(&members, out);
    } else if text.starts_with('[') {
        let place = crate::declared::array_index(token);
        out.push('[');
        for (at, item) in parts(text)?.into_iter().enumerate() {
            if at > 0 {
                out.push(',');
            }
            if Some(at) == place {
                fits = mend_at(item, rest, shape, out)?;
            } else {
                out.push_str(item);
            }
        }
        out.push(']');
    } else {
        out.push_str(text);
    }
    Some(fits)
}

/// Write `text` without what the marked lists in it leave out, and say whether it then has this
/// shape. It is read in the declared order up to the first value that does not match, as every
/// other reader does, so a marked list after that value reports nothing. None for an item that
/// passes a limit.
fn mend_value(text: &str, shape: &Shape, out: &mut String) -> Option<bool> {
    match shape.without_default() {
        Shape::Option(inner) if text != "null" => mend_value(text, inner, out),
        Shape::Record(fields) if text.starts_with('{') => {
            let mut members = members(text)?;
            let mut fits = true;
            for (name, field) in fields {
                fits = match members.iter_mut().find(|member| member.name == *name) {
                    Some(member) => member.mend(|value, out| mend_value(value, field, out))?,
                    None => field.has_default() || matches!(field, Shape::Option(_)),
                };
                if !fits {
                    break;
                }
            }
            write_members(&members, out);
            Some(fits)
        }
        Shape::List(item) if text.starts_with('[') => {
            let values = parts(text)?;
            // A list over its maximum stays whole, so the reader sees its length.
            if shape.admits_items(values.len()).is_err() {
                out.push_str(text);
                return Some(false);
            }
            mend_items(&values, item, out)
        }
        _ => {
            out.push_str(text);
            Some(mismatch(text, shape)?.is_none())
        }
    }
}

fn mend_items(values: &[&str], item: &Shape, out: &mut String) -> Option<bool> {
    if let Some(list) = item.skipped() {
        list.received(values.len());
    }
    let mut fits = true;
    out.push('[');
    let first = out.len();
    for (at, value) in values.iter().enumerate() {
        let start = out.len();
        if start > first {
            out.push(',');
        }
        let written = out.len();
        if !fits {
            out.push_str(value);
        } else if !mend_value(value, item, out)? {
            let Some(list) = item.skipped() else {
                fits = false;
                continue;
            };
            let why = mismatch(&out[written..], item)??;
            if is_limit(&why) {
                return None;
            }
            list.leave_out(at, || why);
            out.truncate(start);
        }
    }
    out.push(']');
    Some(fits)
}

/// Why the JSON `text` does not have this shape.
fn mismatch(text: &str, shape: &Shape) -> Option<Option<String>> {
    let json: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(super::decode_tree(&json, shape, true).err())
}

struct Member<'a> {
    name: String,
    spelled: &'a str,
    value: Cow<'a, str>,
}

impl Member<'_> {
    fn mend(&mut self, mend: impl FnOnce(&str, &mut String) -> Option<bool>) -> Option<bool> {
        let mut out = String::with_capacity(self.value.len());
        let fits = mend(&self.value, &mut out)?;
        self.value = out.into();
        Some(fits)
    }
}

/// The members of a valid JSON object. Of a repeated name, the last one holds.
fn members(text: &str) -> Option<Vec<Member<'_>>> {
    let mut members = Vec::new();
    let mut later = HashSet::new();
    for pair in parts(text)?.chunks_exact(2).rev() {
        let name: String = serde_json::from_str(pair[0]).ok()?;
        if later.insert(name.clone()) {
            members.push(Member {
                name,
                spelled: pair[0],
                value: pair[1].into(),
            });
        }
    }
    members.reverse();
    Some(members)
}

fn write_members(members: &[Member<'_>], out: &mut String) {
    out.push('{');
    for (i, member) in members.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(member.spelled);
        out.push(':');
        out.push_str(&member.value);
    }
    out.push('}');
}

/// The items of a valid JSON array, or the names and values of an object in turn.
fn parts(text: &str) -> Option<Vec<&str>> {
    let mut rest = &text[1..];
    let mut parts = Vec::new();
    loop {
        rest = rest.trim_start_matches([' ', '\n', '\r', '\t', ',', ':']);
        if rest.starts_with([']', '}']) {
            return Some(parts);
        }
        let mut value = serde_json::Deserializer::from_str(rest).into_iter::<serde_json::Value>();
        value.next()?.ok()?;
        let end = value.byte_offset();
        parts.push(&rest[..end]);
        rest = &rest[end..];
    }
}

/// Write the warnings that `shape` collected to the system's log, where `console` has no reader.
pub fn log(shape: &Shape) {
    write(shape.take_skipped());
}

/// Write warnings that [`Shape::take_skipped`] gave to the same log.
pub fn write(lines: Vec<String>) {
    lines.into_iter().for_each(write_log);
}

#[cfg(target_os = "android")]
fn write_log(line: String) {
    use std::ffi::{c_char, c_int, CString};
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const WARN: c_int = 5;
    if let Ok(text) = CString::new(line) {
        // SAFETY: both strings end in NUL and outlive the synchronous write.
        unsafe { __android_log_write(WARN, c"Exact".as_ptr(), text.as_ptr()) };
    }
}

/// `syslog` writes to the unified log.
#[cfg(target_vendor = "apple")]
fn write_log(line: String) {
    use std::ffi::{c_char, c_int, CString};
    unsafe extern "C" {
        fn syslog(priority: c_int, format: *const c_char, ...);
    }
    const WARNING: c_int = 4;
    #[cfg(target_os = "macos")]
    eprintln!("{line}");
    if let Ok(text) = CString::new(line) {
        // SAFETY: the format takes one string, and both outlive the synchronous call.
        unsafe { syslog(WARNING, c"%s".as_ptr(), text.as_ptr()) };
    }
}

#[cfg(not(any(target_os = "android", target_vendor = "apple")))]
fn write_log(line: String) {
    eprintln!("{line}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_plan::{builder::PlanBuilder, TypeKind};

    /// LLP 1016.005 D3 and D6.
    #[test]
    fn mending_an_answer_keeps_its_spelling_and_names_what_it_left_out() {
        let mut b = PlanBuilder::new(0, 0);
        let string = b.primitive(TypeKind::String);
        let list = b.list(string);
        let page = b.record("Page", &[("feed", list)]);
        let feed = b.plan().type_(page).fields.iter().next().unwrap();
        b.skip_invalid(Some(feed), None);
        let source = b.source("page", &[], page);
        let plan = b.finish().unwrap();
        let shape = Shape::answer(&plan, plan.source(source)).unwrap();
        let pointer = ["a".into(), "0".into()];
        let mended = |answer: &str| {
            let text = mend(answer, &pointer, &shape);
            (text, shape.take_skipped())
        };
        let (text, lines) = mended(
            r#" {"n":1.10e2 , "a":[{"feed":[ "x\u0041]" , 2,null,"y" ],"z":[9]},{"feed":[3]}]} "#,
        );
        assert_eq!(
            text.unwrap(),
            r#"{"n":1.10e2,"a":[{"feed":["x\u0041]","y"],"z":[9]},{"feed":[3]}]}"#
        );
        assert_eq!(
            lines,
            ["Page.feed left out 2 of 4 items. The first was item 1: expected a string, got a number."]
        );
        let (text, lines) = mended(r#"{"a":[{"feed":[1]}]}"#);
        assert_eq!(text.unwrap(), r#"{"a":[{"feed":[]}]}"#);
        assert_eq!(
            lines,
            ["Page.feed left out 1 of 1 items. The first was item 0: expected a string, got a number. The declared type is probably wrong."]
        );
        // `0` is an index and `00` is not, as for the reader of the mended text.
        let zeros = ["a".into(), "00".into()];
        let answer = r#"{"a":[{"feed":[1]}]}"#;
        mend(answer, &zeros, &shape);
        assert_eq!(shape.take_skipped(), [""; 0]);
        for malformed in [r#"{"a":[{"feed":[1 2]}]}"#, r#"{"a":[{"feed":[1]}]"#, ""] {
            assert_eq!(mended(malformed), (None, vec![]), "{malformed}");
        }
    }
}
