use crate::*;
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
};

fn hex(s: &str) -> String {
    s.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(s: &str) -> Option<String> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Option<alloc::vec::Vec<u8>> = s
        .as_bytes()
        .chunks(2)
        .map(|p| u8::from_str_radix(core::str::from_utf8(p).ok()?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}
fn hash(s: &str) -> u32 {
    s.bytes()
        .fold(2166136261, |h, b| (h ^ u32::from(b)).wrapping_mul(16777619))
}
fn opt(s: &Option<String>) -> String {
    s.as_ref().map_or_else(|| "-".into(), |s| format!("+{s}"))
}
fn read_opt(s: &str) -> Option<Option<String>> {
    if s == "-" {
        Some(None)
    } else {
        Some(Some(s.strip_prefix('+')?.into()))
    }
}
/// Named fields in hexadecimal UTF-8, after a version and a checksum.
pub fn encode(r: &Record) -> String {
    let refusal = r.refusal.clone().unwrap_or_default();
    let bit = |b: bool| if b { "1" } else { "0" }.to_string();
    let fields = [
        ("id", r.id.clone()),
        ("mutation", r.mutation.clone()),
        ("owner", r.owner.clone()),
        ("place", r.place.to_string()),
        ("since", r.since.to_string()),
        ("send_until", r.send_until.to_string()),
        ("close_until", r.close_until.to_string()),
        ("request", r.request.clone()),
        ("closing", opt(&r.closing)),
        ("phase", format!("{:?}", r.phase)),
        ("may_have", bit(r.may_have)),
        ("attempts", r.attempts.to_string()),
        ("refusal", bit(r.refusal.is_some())),
        ("code", refusal.code),
        ("message", refusal.message),
        ("reason", refusal.reason),
        ("answer", opt(&r.answer)),
        ("seen", bit(r.seen)),
    ];
    let body: String = fields
        .iter()
        .map(|(k, v)| format!("{k}={}\n", hex(v)))
        .collect();
    format!("kept:1:{:08x}\n{body}", hash(&body))
}
/// `None`: damaged, or written by a later version. Unknown fields are left out.
pub fn decode(text: &str) -> Option<Record> {
    let (header, body) = text.split_once('\n')?;
    if header != format!("kept:1:{:08x}", hash(body)) {
        return None;
    }
    let mut fields = BTreeMap::new();
    for line in body.strip_suffix('\n')?.split('\n') {
        let (key, value) = line.split_once('=')?;
        if key.is_empty() || fields.insert(key, unhex(value)?).is_some() {
            return None;
        }
    }
    let get = |key| fields.get(key).map(String::as_str);
    let num = |key| {
        let s = get(key)?;
        let n: i64 = s.parse().ok()?;
        (n.unsigned_abs() <= 9_007_199_254_740_991 && n.to_string() == s).then_some(n)
    };
    let bit = |key| match get(key)? {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    };
    let refusal = Failure {
        code: get("code")?.into(),
        message: get("message")?.into(),
        reason: get("reason")?.into(),
    };
    let r = Record {
        id: get("id")?.into(),
        mutation: get("mutation")?.into(),
        owner: get("owner")?.into(),
        place: u32::try_from(num("place")?).ok()?,
        since: num("since")?,
        send_until: num("send_until")?,
        close_until: num("close_until")?,
        request: get("request")?.into(),
        closing: read_opt(get("closing")?)?,
        phase: match get("phase")? {
            "Send" => Phase::Send,
            "Closing" => Phase::Closing,
            "Lost" => Phase::Lost,
            "Done" => Phase::Done,
            "Failed" => Phase::Failed,
            _ => return None,
        },
        may_have: bit("may_have")?,
        attempts: u32::try_from(num("attempts")?).ok()?,
        refusal: bit("refusal")?.then_some(refusal),
        answer: read_opt(get("answer")?)?,
        seen: bit("seen")?,
    };
    let whole = !r.id.is_empty()
        && !r.mutation.is_empty()
        && (r.phase != Phase::Closing || r.closing.is_some())
        && (r.phase != Phase::Failed || r.refusal.is_some())
        && (r.phase == Phase::Done) == r.answer.is_some();
    whole.then_some(r)
}
