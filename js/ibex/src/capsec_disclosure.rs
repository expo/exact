//! The disclosure check for `exact:secrets` (LLP 1172.009.000 §3): a net for mistakes, not a
//! proof. Part of a key, or a key in another encoding, still gets through.
//!
//! - A call records each value it reads or writes. A value that parses as JSON records each
//!   string leaf of [`MIN_FOUND_CHARS`] or more characters, and any other value records itself
//!   when it is that long. Shorter strings, numbers and booleans are not found.
//! - Before delivery, an answer's string leaves, its console lines and its failure detail are
//!   searched for a recorded string. Console lines and failure details are also searched for
//!   the JSON-escaped form, which a quoted copy holds.
//! - A refusal names the secret and the boundary and never quotes the value. A debug build
//!   also names where the string lies in the value, as `[0].issuer`, because a release must
//!   not show property names, which can be personal too.

use exact_js_api::{CallOutcome, RuntimeFault};
use exact_js_value::json::{self, Json};
use exact_plan::Value;
use std::sync::Mutex;

/// The shortest string the check finds, in characters.
pub const MIN_FOUND_CHARS: usize = 8;

struct Found {
    name: String,
    text: String,
    escaped: String,
    path: String,
}

/// The strings the running call read or wrote.
#[derive(Default)]
pub(crate) struct Disclosure(Mutex<Vec<Found>>);

impl Disclosure {
    pub(crate) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Record `value`, which the call read from or wrote to `name`.
    pub(crate) fn record(&self, name: &str, value: &str) {
        let mut found = Vec::new();
        match json::parse(value.as_bytes()) {
            Ok(parsed) => leaves(&parsed, &mut String::new(), &mut found),
            Err(_) => found.push((value.to_owned(), String::new())),
        }
        let mut records = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for (text, path) in found {
            if text.chars().count() < MIN_FOUND_CHARS {
                continue;
            }
            let escaped = escape(&text);
            records.push(Found {
                name: name.to_owned(),
                text,
                escaped,
                path,
            });
        }
    }

    /// Refuse an outcome that holds a recorded string.
    pub(crate) fn screen(
        &self,
        outcome: Result<CallOutcome, RuntimeFault>,
    ) -> Result<CallOutcome, RuntimeFault> {
        let records = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if records.is_empty() {
            return outcome;
        }
        let refused = match &outcome {
            Ok(outcome) => answer(&records, &outcome.value_bytes)
                .or_else(|| text(&records, &outcome.console_lines, "a console line")),
            Err(fault) => text(&records, &[detail(fault)], "a failure detail"),
        };
        match refused {
            Some(fault) => Err(fault),
            None => outcome,
        }
    }

    /// Refuse a resumed call's answer, given as plan bytes, or its fault when either holds a
    /// recorded string.
    pub(crate) fn screen_reply(
        &self,
        reply: Result<Vec<u8>, RuntimeFault>,
    ) -> Result<Vec<u8>, RuntimeFault> {
        let records = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let refused = match &reply {
            Ok(bytes) => answer(&records, bytes),
            Err(fault) => text(&records, &[detail(fault)], "a failure detail"),
        };
        match refused {
            Some(fault) => Err(fault),
            None => reply,
        }
    }
}

fn leaves(value: &Json, path: &mut String, out: &mut Vec<(String, String)>) {
    match value {
        Json::String(text) => out.push((text.clone(), path.clone())),
        Json::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                let len = path.len();
                path.push_str(&format!("[{index}]"));
                leaves(item, path, out);
                path.truncate(len);
            }
        }
        Json::Object(members) => {
            for (key, item) in members.iter() {
                let len = path.len();
                path.push('.');
                path.push_str(key);
                leaves(item, path, out);
                path.truncate(len);
            }
        }
        Json::Null | Json::Bool(_) | Json::Number(_) => {}
    }
}

/// The text between the quotes of `text` as a JSON string.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn answer(records: &[Found], bytes: &[u8]) -> Option<RuntimeFault> {
    let value = Value::from_bytes(bytes).ok()?;
    let mut strings = Vec::new();
    strings_in(&value, &mut strings);
    for string in strings {
        if let Some(found) = records.iter().find(|f| string.contains(&f.text)) {
            return Some(refusal(found, "the answer"));
        }
    }
    None
}

fn strings_in<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    if let Some(text) = value.as_str() {
        out.push(text);
        return;
    }
    match value {
        Value::Option(Some(inner)) => strings_in(inner, out),
        Value::List(items) | Value::Record(items) => {
            for item in items.iter() {
                strings_in(item, out);
            }
        }
        _ => {}
    }
}

fn text(records: &[Found], lines: &[String], boundary: &str) -> Option<RuntimeFault> {
    for line in lines {
        let found = records
            .iter()
            .find(|f| line.contains(&f.text) || line.contains(&f.escaped));
        if let Some(found) = found {
            return Some(refusal(found, boundary));
        }
    }
    None
}

fn detail(fault: &RuntimeFault) -> String {
    match fault {
        RuntimeFault::ForbiddenGlobal { name } | RuntimeFault::UnknownExport { name } => {
            name.clone()
        }
        RuntimeFault::UnsettledMicrotask { detail }
        | RuntimeFault::InvalidBytecode { detail }
        | RuntimeFault::BadArguments { detail } => detail.clone(),
        RuntimeFault::RuntimeError {
            detail,
            source_code,
        } => format!("{detail} {}", source_code.as_deref().unwrap_or_default()),
        RuntimeFault::EngineRetired { prior_fault } => prior_fault.clone(),
        RuntimeFault::MemoryLimitExceeded { .. } | RuntimeFault::TurnTimeout { .. } => {
            String::new()
        }
    }
}

fn refusal(found: &Found, boundary: &str) -> RuntimeFault {
    let mut detail = format!(
        "{boundary} holds part of the kept secret `{}`, so it was not delivered",
        found.name
    );
    if cfg!(debug_assertions) && !found.path.is_empty() {
        detail.push_str(&format!(" (at `{}` in the value)", found.path));
    }
    RuntimeFault::runtime_error(detail)
}

#[cfg(test)]
#[path = "capsec_disclosure_tests.rs"]
mod tests;
