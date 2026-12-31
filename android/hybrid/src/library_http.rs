//! Pooled asynchronous streaming HTTP wire codec, event routing, and background transfer codec
//! for compiled app libraries on Android (LLP 1279, step 2 & step 5b).
//!
//! Each opened library owns one `LibraryHttpPool` (`AndroidLibraryHttpPool` pairing `HttpEngine`
//! with a 100-connection HTTP/1.1 pool on API 34+ / API 31-33 S-ext >= 7, or
//! `UrlConnectionLibraryHttpPool` on API 29-30), closed with it.

use exact_service_http::{
    HopEvent, OnHopEvent, TransferDirection, TransferEventKind, TransferInfo, TransferSpec,
    TransferState, TransferUpdate,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

pub(crate) const EV_HEAD: i32 = 1;
pub(crate) const EV_CHUNK: i32 = 2;
pub(crate) const EV_BODY_WANT: i32 = 3;
pub(crate) const EV_FILE_DONE: i32 = 4;
pub(crate) const EV_FAILED: i32 = 5;

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) const BODY_NONE: i32 = 0;
#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) const BODY_BYTES: i32 = 1;
#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) const BODY_STREAM: i32 = 2;
#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) const BODY_FILE: i32 = 3;

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) const DEST_STREAM: i32 = 0;
#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) const DEST_FILE: i32 = 1;

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) struct PoolState {
    pending: Mutex<BTreeMap<u64, OnHopEvent>>,
}

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
impl PoolState {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            pending: Mutex::default(),
        })
    }

    pub(crate) fn insert(&self, id: u64, on_event: OnHopEvent) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, on_event);
    }

    pub(crate) fn remove(&self, id: u64) -> Option<OnHopEvent> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id)
    }

    pub(crate) fn clear(&self) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    pub(crate) fn deliver(&self, id: u64, kind: i32, status: u16, data: Vec<u8>, extra: i64) {
        let terminal =
            kind == EV_FAILED || kind == EV_FILE_DONE || (kind == EV_CHUNK && extra != 0);
        let sink = {
            let mut map = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            if terminal {
                map.remove(&id)
            } else {
                map.get(&id).cloned()
            }
        };
        let Some(sink) = sink else { return };
        match kind {
            EV_HEAD => match decode_headers(&data) {
                Ok(headers) => sink(HopEvent::Head { status, headers }),
                Err(why) => {
                    self.remove(id);
                    sink(HopEvent::Failed(why));
                }
            },
            EV_CHUNK => sink(HopEvent::Chunk {
                bytes: data,
                done: extra != 0,
            }),
            EV_BODY_WANT => sink(HopEvent::BodyWant {
                max_bytes: extra.max(0) as usize,
            }),
            EV_FILE_DONE => sink(HopEvent::FileDone {
                bytes_written: extra.max(0) as u64,
            }),
            EV_FAILED => sink(HopEvent::Failed(
                String::from_utf8_lossy(&data).into_owned(),
            )),
            _ => {}
        }
    }
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) fn encode_head(url: &str, method: &str, headers: &[(String, String)]) -> Vec<u8> {
    let mut cap = 12 + url.len() + method.len();
    for (k, v) in headers {
        cap += 8 + k.len() + v.len();
    }
    let mut out = Vec::with_capacity(cap);
    push_str(&mut out, url);
    push_str(&mut out, method);
    out.extend_from_slice(&(headers.len() as u32).to_le_bytes());
    for (k, v) in headers {
        push_str(&mut out, k);
        push_str(&mut out, v);
    }
    out
}

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) fn encode_transfer_spec(spec: &TransferSpec) -> Vec<u8> {
    let mut out = Vec::new();
    push_str(&mut out, &spec.id);
    push_str(&mut out, spec.direction.as_str());
    push_str(&mut out, spec.method.as_str());
    push_str(&mut out, &spec.url);
    push_str(&mut out, &spec.file_path);
    out.extend_from_slice(&(spec.headers.len() as u32).to_le_bytes());
    for (k, v) in &spec.headers {
        push_str(&mut out, k);
        push_str(&mut out, v);
    }
    out
}

pub(crate) fn decode_headers(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let mut at = 0usize;
    let read_u32 = |at: &mut usize| -> Result<usize, String> {
        let slice = bytes
            .get(*at..*at + 4)
            .ok_or_else(|| "truncated response headers".to_owned())?;
        *at += 4;
        Ok(u32::from_le_bytes(slice.try_into().unwrap()) as usize)
    };
    let read_str = |at: &mut usize| -> Result<&str, String> {
        let len = read_u32(at)?;
        let slice = bytes
            .get(*at..*at + len)
            .ok_or_else(|| "truncated response header field".to_owned())?;
        *at += len;
        std::str::from_utf8(slice).map_err(|_| "invalid UTF-8 in response header".to_owned())
    };
    let count = read_u32(&mut at)?;
    let mut pairs = Vec::with_capacity(count);
    for _ in 0..count {
        let name = read_str(&mut at)?;
        let value = read_str(&mut at)?;
        pairs.push((name.to_owned(), value.to_owned()));
    }
    if at != bytes.len() {
        return Err("trailing bytes in response headers".into());
    }
    Ok(pairs)
}

/// Zero-dependency parser for the flat JSON objects emitted by `LibraryTransferManager`.
#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) fn parse_transfer_info(bytes: &[u8]) -> Result<TransferInfo, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8 transfer json".to_owned())?;
    let mut cur = JsonCur::new(text);
    let obj = cur.parse_flat_object()?;
    transfer_info_from_map(&obj)
}

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) fn parse_transfer_list(bytes: &[u8]) -> Result<Vec<TransferInfo>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8 transfer list".to_owned())?;
    let mut cur = JsonCur::new(text);
    cur.skip_ws();
    cur.expect(b'[')?;
    let mut out = Vec::new();
    loop {
        cur.skip_ws();
        if cur.peek() == Some(b']') {
            break;
        }
        let obj = cur.parse_flat_object()?;
        out.push(transfer_info_from_map(&obj)?);
        cur.skip_ws();
        if cur.peek() == Some(b',') {
            cur.pos += 1;
        } else {
            cur.expect(b']')?;
            break;
        }
    }
    Ok(out)
}

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) fn parse_transfer_update(bytes: &[u8]) -> Option<TransferUpdate> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut cur = JsonCur::new(text);
    let obj = cur.parse_flat_object().ok()?;
    let id = obj.get("id")?.as_str()?.to_owned();
    let kind = match obj.get("kind")?.as_str()? {
        "progress" => TransferEventKind::Progress,
        "completed" => TransferEventKind::Completed,
        "failed" => TransferEventKind::Failed,
        "cancelled" => TransferEventKind::Cancelled,
        _ => return None,
    };
    Some(TransferUpdate {
        id,
        kind,
        bytes_done: obj.get("bytesDone").and_then(FlatVal::as_u64).unwrap_or(0),
        bytes_total: obj.get("bytesTotal").and_then(FlatVal::as_u64),
        status: obj
            .get("status")
            .and_then(FlatVal::as_u64)
            .and_then(|n| u16::try_from(n).ok()),
        error: obj
            .get("error")
            .and_then(FlatVal::as_str)
            .map(str::to_owned),
    })
}

fn transfer_info_from_map(obj: &BTreeMap<String, FlatVal>) -> Result<TransferInfo, String> {
    Ok(TransferInfo {
        id: obj
            .get("id")
            .and_then(FlatVal::as_str)
            .ok_or("missing transfer id")?
            .to_owned(),
        direction: TransferDirection::parse(
            obj.get("direction")
                .and_then(FlatVal::as_str)
                .unwrap_or("download"),
        )
        .unwrap_or(TransferDirection::Download),
        url: obj
            .get("url")
            .and_then(FlatVal::as_str)
            .unwrap_or("")
            .to_owned(),
        file_path: obj
            .get("filePath")
            .and_then(FlatVal::as_str)
            .unwrap_or("")
            .to_owned(),
        state: TransferState::parse(
            obj.get("state")
                .and_then(FlatVal::as_str)
                .unwrap_or("running"),
        )
        .unwrap_or(TransferState::Running),
        bytes_done: obj.get("bytesDone").and_then(FlatVal::as_u64).unwrap_or(0),
        bytes_total: obj.get("bytesTotal").and_then(FlatVal::as_u64),
        status: obj
            .get("status")
            .and_then(FlatVal::as_u64)
            .and_then(|n| u16::try_from(n).ok()),
        error: obj
            .get("error")
            .and_then(FlatVal::as_str)
            .map(str::to_owned),
    })
}

enum FlatVal {
    Str(String),
    Num(u64),
    Null,
}

impl FlatVal {
    fn as_str(&self) -> Option<&str> {
        match self {
            FlatVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            FlatVal::Num(n) => Some(*n),
            _ => None,
        }
    }
}

struct JsonCur<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCur<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, b: u8) -> Result<(), String> {
        if self.peek() == Some(b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' in transfer json", b as char))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.peek().ok_or("truncated string escape")?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self
                                .bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or("truncated \\u escape")?;
                            self.pos += 4;
                            let code = std::str::from_utf8(hex)
                                .ok()
                                .and_then(|s| u32::from_str_radix(s, 16).ok())
                                .and_then(char::from_u32)
                                .unwrap_or('\u{FFFD}');
                            out.push(code);
                        }
                        other => out.push(other as char),
                    }
                }
                _ => {
                    // Preserve UTF-8 multi-byte sequences cleanly.
                    let start = self.pos - 1;
                    while let Some(c) = self.peek() {
                        if c == b'"' || c == b'\\' {
                            break;
                        }
                        self.pos += 1;
                    }
                    let slice = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| "invalid utf8 in json string")?;
                    out.push_str(slice);
                }
            }
        }
        Err("unterminated json string".into())
    }

    fn parse_flat_object(&mut self) -> Result<BTreeMap<String, FlatVal>, String> {
        self.skip_ws();
        self.expect(b'{')?;
        let mut map = BTreeMap::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect(b':')?;
            self.skip_ws();
            let val = match self.peek() {
                Some(b'"') => FlatVal::Str(self.parse_string()?),
                Some(b'n') => {
                    if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") {
                        self.pos += 4;
                        FlatVal::Null
                    } else {
                        return Err("invalid null token".into());
                    }
                }
                Some(b'-' | b'0'..=b'9') => {
                    let start = self.pos;
                    if self.peek() == Some(b'-') {
                        self.pos += 1;
                    }
                    while matches!(self.peek(), Some(b'0'..=b'9')) {
                        self.pos += 1;
                    }
                    let num = std::str::from_utf8(&self.bytes[start..self.pos])
                        .ok()
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0);
                    FlatVal::Num(num)
                }
                _ => return Err("unexpected value in transfer json".into()),
            };
            map.insert(key, val);
            self.skip_ws();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else {
                self.expect(b'}')?;
                break;
            }
        }
        Ok(map)
    }
}
