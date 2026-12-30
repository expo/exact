//! Pooled asynchronous HTTP wire codec and completion state for compiled app libraries on Android
//! (LLP 1279, step 2). Each opened library owns one `LibraryHttpPool` (`HttpEngine` on API 34+ /
//! API 31-33 S-ext >= 7, or scaling `HttpURLConnection` fallback on API 29-30), closed with it.

use exact_service_http::{HopReply, OnHopDone};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[cfg_attr(
    not(any(target_os = "android", exact_android_open_url)),
    allow(dead_code)
)]
pub(crate) struct PoolState {
    pending: Mutex<BTreeMap<u64, OnHopDone>>,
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

    pub(crate) fn insert(&self, id: u64, done: OnHopDone) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, done);
    }

    pub(crate) fn remove(&self, id: u64) -> Option<OnHopDone> {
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

    pub(crate) fn finish(&self, id: u64, ok: bool, status: u16, headers: &[u8], body: Vec<u8>) {
        let Some(done) = self.remove(id) else {
            return;
        };
        if !ok {
            let msg = String::from_utf8_lossy(&body).into_owned();
            done(Err(msg));
            return;
        }
        match decode_headers(headers) {
            Ok(headers) => done(Ok(HopReply {
                status,
                headers,
                body,
            })),
            Err(why) => done(Err(why)),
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
