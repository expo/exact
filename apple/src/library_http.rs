//! Pooled `URLSession` transport for compiled app code on Apple hosts (LLP 1279, step 2).
//!
//! Each opened library owns one `LibraryHttpPool` (`URLSession`) closed when that opening or the
//! session ends (P12). Redirects are refused in Swift and handled by `services/http`.

use crate::http_cookies::split_cookies;
use exact_service_http::{AsyncHttpClient, HopReply, HopRequest, HopTimeout, OnHopDone};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{Arc, Mutex},
};

pub(crate) type Complete =
    unsafe extern "C" fn(*mut c_void, u64, bool, u16, *const u8, usize, *const u8, usize);
pub(crate) type Release = unsafe extern "C" fn(*mut c_void);
pub(crate) type OpenPool = unsafe extern "C" fn(*mut c_void, Complete, Release) -> *mut c_void;
pub(crate) type StartHop =
    unsafe extern "C" fn(*mut c_void, u64, *const u8, usize, *const u8, usize, u8, u64);
pub(crate) type CancelHop = unsafe extern "C" fn(*mut c_void, u64);
pub(crate) type ClosePool = unsafe extern "C" fn(*mut c_void);

#[derive(Clone, Copy)]
pub(crate) struct Hooks {
    pub(crate) open: OpenPool,
    pub(crate) start: StartHop,
    pub(crate) cancel: CancelHop,
    pub(crate) close: ClosePool,
}

struct PoolState {
    pending: Mutex<BTreeMap<u64, OnHopDone>>,
}

struct ApplePooledClient {
    pool: *mut c_void,
    hooks: Hooks,
    state: Arc<PoolState>,
}

// SAFETY: `LibraryHttpPool` is thread-safe (`@unchecked Sendable` with internal `NSLock`).
unsafe impl Send for ApplePooledClient {}
unsafe impl Sync for ApplePooledClient {}

impl Hooks {
    pub(crate) fn open_client(&self) -> Result<Arc<dyn AsyncHttpClient>, String> {
        let state = Arc::new(PoolState {
            pending: Mutex::default(),
        });
        let ctx = Arc::into_raw(state.clone()).cast_mut().cast::<c_void>();
        // SAFETY: `ctx` is released once inside `release_pool` when `URLSession` finishes
        // invalidating (after its final delegate callback).
        let pool = unsafe { (self.open)(ctx, on_complete, release_pool) };
        if pool.is_null() {
            // SAFETY: Swift did not retain `ctx`.
            unsafe { drop(Arc::from_raw(ctx.cast::<PoolState>())) };
            return Err("the Apple HTTP pool could not open".into());
        }
        Ok(Arc::new(ApplePooledClient {
            pool,
            hooks: *self,
            state,
        }))
    }
}

impl AsyncHttpClient for ApplePooledClient {
    fn start(&self, id: u64, req: HopRequest, done: OnHopDone) {
        self.state
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, done);
        let head = encode_head(&req.url, req.method.as_str(), &req.headers);
        let (timeout_kind, timeout_ms) = match req.timeout {
            HopTimeout::Idle => (0u8, 0u64),
            HopTimeout::None => (1u8, 0u64),
            HopTimeout::LimitMs(ms) => (2u8, ms),
        };
        // SAFETY: `self.pool` stays valid until `Drop::drop` calls `close`; `head` and `req.body`
        // are borrowed only for the duration of `start`.
        unsafe {
            (self.hooks.start)(
                self.pool,
                id,
                head.as_ptr(),
                head.len(),
                req.body.as_ptr(),
                req.body.len(),
                timeout_kind,
                timeout_ms,
            );
        }
    }

    fn cancel(&self, id: u64) {
        self.state
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        // SAFETY: `self.pool` stays valid until `Drop::drop`.
        unsafe { (self.hooks.cancel)(self.pool, id) };
    }
}

impl Drop for ApplePooledClient {
    fn drop(&mut self) {
        self.state
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        // SAFETY: Transfers ownership of `self.pool` back to Swift, which invalidates the session
        // and calls `release_pool` once no delegate callbacks can still run.
        unsafe { (self.hooks.close)(self.pool) };
    }
}

unsafe extern "C" fn on_complete(
    ctx: *mut c_void,
    id: u64,
    ok: bool,
    status: u16,
    headers_ptr: *const u8,
    headers_len: usize,
    body_ptr: *const u8,
    body_len: usize,
) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: `ctx` remains alive until `release_pool` runs in `didBecomeInvalidWithError`.
    let state = unsafe { &*ctx.cast::<PoolState>() };
    let done = state
        .pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id);
    let Some(done) = done else { return };
    let body = if body_ptr.is_null() || body_len == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(body_ptr, body_len) }
    };
    if !ok {
        let msg = String::from_utf8_lossy(body).into_owned();
        done(Err(msg));
        return;
    }
    let raw_headers = if headers_ptr.is_null() || headers_len == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(headers_ptr, headers_len) }
    };
    match decode_headers(raw_headers) {
        Ok(headers) => done(Ok(HopReply {
            status,
            headers,
            body: body.to_vec(),
        })),
        Err(why) => done(Err(why)),
    }
}

unsafe extern "C" fn release_pool(ctx: *mut c_void) {
    if !ctx.is_null() {
        // SAFETY: Matches `Arc::into_raw` in `Hooks::open_client`; called once on invalidation.
        unsafe { drop(Arc::from_raw(ctx.cast::<PoolState>())) };
    }
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn encode_head(url: &str, method: &str, headers: &[(String, String)]) -> Vec<u8> {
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

fn decode_headers(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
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
        if name.eq_ignore_ascii_case("set-cookie") {
            for cookie in split_cookies(value) {
                pairs.push((name.to_owned(), cookie.to_owned()));
            }
        } else {
            pairs.push((name.to_owned(), value.to_owned()));
        }
    }
    if at != bytes.len() {
        return Err("trailing bytes in response headers".into());
    }
    Ok(pairs)
}

#[cfg(all(test, target_os = "macos"))]
#[path = "library_http_tests.rs"]
mod tests;
