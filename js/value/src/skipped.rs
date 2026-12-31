//! Lists that leave out the items an answer spells wrong (LLP 1016.005).
//!
//! The shape of such a list holds [`Shape::Skip`] around its item. A decoder that meets one
//! reports each item that it leaves out to the list's [`Skipped`]. The owner of the shape
//! takes the warnings after each answer.
use super::Shape;
use std::borrow::Cow;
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
/// spelling, so each number is read as before. None when the text is not JSON or an item of a
/// marked list passes a limit.
pub fn mend(answer: &str, pointer: &[Cow<'_, str>], shape: &Shape) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(answer).ok()?;
    let mut out = String::with_capacity(answer.len());
    mend_at(answer.trim(), pointer, shape, &mut out)?;
    Some(out)
}

fn mend_at(text: &str, pointer: &[Cow<'_, str>], shape: &Shape, out: &mut String) -> Option<()> {
    let Some((token, rest)) = pointer.split_first() else {
        return mend_value(text, shape, out);
    };
    if text.starts_with('{') {
        members(text, out, |name, value, out| match name == *token {
            true => mend_at(value, rest, shape, out),
            false => copy(value, out),
        })
    } else if text.starts_with('[') {
        let place = token.parse().ok();
        items(text, out, |at, item, out| match Some(at) == place {
            true => mend_at(item, rest, shape, out),
            false => copy(item, out),
        })
    } else {
        copy(text, out)
    }
}

fn mend_value(text: &str, shape: &Shape, out: &mut String) -> Option<()> {
    // A list over its maximum stays whole, so the reader sees its length.
    if let (Some(maximum), true) = (shape.maximum(), text.starts_with('[')) {
        if parts(text)?.len() > maximum {
            return copy(text, out);
        }
    }
    match shape.without_default() {
        Shape::Option(inner) => mend_value(text, inner, out),
        Shape::Record(fields) if text.starts_with('{') => members(text, out, |name, value, out| {
            match fields.iter().find(|(field, _)| *field == name) {
                Some((_, field)) => mend_value(value, field, out),
                None => copy(value, out),
            }
        }),
        Shape::List(item) if text.starts_with('[') => {
            let mut received = 0;
            items(text, out, |at, value, out| {
                received += 1;
                let start = out.len();
                mend_value(value, item, out)?;
                if let Some(list) = item.skipped() {
                    let json: serde_json::Value = serde_json::from_str(&out[start..]).ok()?;
                    if let Err(why) = super::decode_tree(&json, item, true) {
                        if is_limit(&why) {
                            return None;
                        }
                        list.leave_out(at, || why);
                        out.truncate(start);
                    }
                }
                Some(())
            })?;
            if let Some(list) = item.skipped() {
                list.received(received);
            }
            Some(())
        }
        _ => copy(text, out),
    }
}

fn copy(text: &str, out: &mut String) -> Option<()> {
    out.push_str(text);
    Some(())
}

/// Write an array again, with what `each` writes for each item. An item for which it writes
/// nothing is left out.
fn items(
    text: &str,
    out: &mut String,
    mut each: impl FnMut(usize, &str, &mut String) -> Option<()>,
) -> Option<()> {
    out.push('[');
    let mut first = true;
    for (at, item) in parts(text)?.into_iter().enumerate() {
        let start = out.len();
        if !first {
            out.push(',');
        }
        let written = out.len();
        each(at, item, out)?;
        if out.len() == written {
            out.truncate(start);
        } else {
            first = false;
        }
    }
    out.push(']');
    Some(())
}

fn members(
    text: &str,
    out: &mut String,
    mut each: impl FnMut(&str, &str, &mut String) -> Option<()>,
) -> Option<()> {
    out.push('{');
    for (i, pair) in parts(text)?.chunks_exact(2).enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(pair[0]);
        out.push(':');
        each(&serde_json::from_str::<String>(pair[0]).ok()?, pair[1], out)?;
    }
    out.push('}');
    Some(())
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
        for malformed in [r#"{"a":[{"feed":[1 2]}]}"#, r#"{"a":[{"feed":[1]}]"#, ""] {
            assert_eq!(mended(malformed), (None, vec![]), "{malformed}");
        }
    }
}
