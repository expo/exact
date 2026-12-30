//! Pooled asynchronous WinHTTP client for compiled app code on Windows (LLP 1279, step 2).
//!
//! Each opened library owns one `HINTERNET` session (`WINHTTP_FLAG_ASYNC`, automatic system proxy,
//! Windows system certificate store, HTTP/2 and HTTP/3) closed when that opening ends (P12: zero
//! process-wide mutable state). Redirects are disabled so `services/http` enforces grants and
//! cross-origin credential stripping on every hop. Writes are aborted before any second send if
//! WinHTTP attempts to retry after a dropped connection.

use super::winhttp_ca::ExclusiveRoot;
use exact_service_http::{
    AsyncHttpClient, HopReply, HopRequest, HopTimeout, HttpMethod, OnHopDone,
};
use std::{
    cell::UnsafeCell,
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap},
    ffi::c_void,
    io, ptr,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex, Weak,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Hinternet = *mut c_void;
type Bool = i32;

const WINHTTP_ACCESS_TYPE_NO_PROXY: u32 = 1;
const WINHTTP_ACCESS_TYPE_NAMED_PROXY: u32 = 3;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_ASYNC: u32 = 0x1000_0000;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;

const WINHTTP_OPTION_SECURITY_FLAGS: u32 = 31;
const WINHTTP_OPTION_CONTEXT_VALUE: u32 = 45;
const WINHTTP_OPTION_DISABLE_FEATURE: u32 = 63;
const WINHTTP_OPTION_MAX_CONNS_PER_SERVER: u32 = 73;
const WINHTTP_OPTION_MAX_CONNS_PER_1_0_SERVER: u32 = 74;
const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
const WINHTTP_OPTION_DECOMPRESSION: u32 = 118;
const WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL: u32 = 133;

const SECURITY_FLAG_IGNORE_UNKNOWN_CA: u32 = 0x0000_0100;
const WINHTTP_DISABLE_COOKIES: u32 = 0x0000_0001;
const WINHTTP_DISABLE_REDIRECTS: u32 = 0x0000_0002;
const WINHTTP_DISABLE_AUTHENTICATION: u32 = 0x0000_0004;
const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;
const WINHTTP_DECOMPRESSION_FLAG_ALL: u32 = 0x0000_0003;
const WINHTTP_PROTOCOL_FLAG_HTTP2: u32 = 0x1;
const WINHTTP_PROTOCOL_FLAG_HTTP3: u32 = 0x2;

const WINHTTP_ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_RAW_HEADERS_CRLF: u32 = 22;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

const WINHTTP_CALLBACK_STATUS_CONNECTING_TO_SERVER: u32 = 0x0000_0004;
const WINHTTP_CALLBACK_STATUS_CONNECTED_TO_SERVER: u32 = 0x0000_0008;
const WINHTTP_CALLBACK_STATUS_SENDING_REQUEST: u32 = 0x0000_0010;
const WINHTTP_CALLBACK_STATUS_REQUEST_SENT: u32 = 0x0000_0020;
const WINHTTP_CALLBACK_STATUS_RESPONSE_RECEIVED: u32 = 0x0000_0080;
const WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING: u32 = 0x0000_0800;
const WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE: u32 = 0x0002_0000;
const WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE: u32 = 0x0004_0000;
const WINHTTP_CALLBACK_STATUS_READ_COMPLETE: u32 = 0x0008_0000;
const WINHTTP_CALLBACK_STATUS_REQUEST_ERROR: u32 = 0x0020_0000;
const WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE: u32 = 0x0040_0000;
const WINHTTP_CALLBACK_FLAG_ALL_NOTIFICATIONS: u32 = 0xFFFF_FFFF;

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_WINHTTP_TIMEOUT: u32 = 12002;
const ERROR_WINHTTP_OPERATION_CANCELLED: u32 = 12017;

const DEFAULT_IDLE_MS: i32 = 60_000;
const READ_CHUNK_BYTES: usize = 16 * 1024;
const LARGE_READ_CHUNK_BYTES: usize = 64 * 1024;

type StatusCallback = unsafe extern "system" fn(Hinternet, usize, u32, *mut c_void, u32);

#[repr(C)]
struct WinHttpAsyncResult {
    result: usize,
    error: u32,
}

#[repr(C)]
struct WinHttpCurrentUserIeProxyConfig {
    f_auto_detect: Bool,
    lpsz_auto_config_url: *mut u16,
    lpsz_proxy: *mut u16,
    lpsz_proxy_bypass: *mut u16,
}

#[repr(C)]
struct WinHttpProxyInfo {
    dw_access_type: u32,
    lpsz_proxy: *mut u16,
    lpsz_proxy_bypass: *mut u16,
}

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpGetIEProxyConfigForCurrentUser(
        proxy_config: *mut WinHttpCurrentUserIeProxyConfig,
    ) -> Bool;
    fn WinHttpGetDefaultProxyConfiguration(proxy_info: *mut WinHttpProxyInfo) -> Bool;
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Hinternet;
    fn WinHttpConnect(
        session: Hinternet,
        server_name: *const u16,
        server_port: u16,
        reserved: u32,
    ) -> Hinternet;
    fn WinHttpOpenRequest(
        connect: Hinternet,
        verb: *const u16,
        object_name: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> Hinternet;
    fn WinHttpSetOption(
        handle: Hinternet,
        option: u32,
        buffer: *const c_void,
        buffer_len: u32,
    ) -> Bool;
    fn WinHttpSetTimeouts(
        handle: Hinternet,
        resolve_timeout: i32,
        connect_timeout: i32,
        send_timeout: i32,
        receive_timeout: i32,
    ) -> Bool;
    fn WinHttpSetStatusCallback(
        handle: Hinternet,
        callback: StatusCallback,
        notification_flags: u32,
        reserved: usize,
    ) -> usize;
    fn WinHttpAddRequestHeaders(
        request: Hinternet,
        headers: *const u16,
        headers_len: u32,
        modifiers: u32,
    ) -> Bool;
    fn WinHttpSendRequest(
        request: Hinternet,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> Bool;
    fn WinHttpReceiveResponse(request: Hinternet, reserved: *mut c_void) -> Bool;
    fn WinHttpQueryHeaders(
        request: Hinternet,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        buffer_len: *mut u32,
        index: *mut u32,
    ) -> Bool;
    fn WinHttpQueryDataAvailable(request: Hinternet, bytes_available: *mut u32) -> Bool;
    fn WinHttpReadData(
        request: Hinternet,
        buffer: *mut c_void,
        bytes_to_read: u32,
        bytes_read: *mut u32,
    ) -> Bool;
    fn WinHttpCloseHandle(handle: Hinternet) -> Bool;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn GlobalFree(hmem: *mut c_void) -> *mut c_void;
}

struct SendHandle(Hinternet);
// SAFETY: WinHTTP handles are documented safe across threads when closed once after child handles.
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

/// Owns the per-opening `HINTERNET` session and cached `WinHttpConnect` handles. Held by both
/// `WinHttpClient` and every active `RequestState` so handles close only after the final
/// `HANDLE_CLOSING` callback (zero callback-thread deadlock).
struct SessionHandles {
    session: SendHandle,
    connects: Mutex<HashMap<(String, u16), SendHandle>>,
    test_root: Option<ExclusiveRoot>,
}

impl SessionHandles {
    fn connect(&self, host: &str, port: u16) -> Result<Hinternet, String> {
        let key = (host.to_owned(), port);
        if let Some(h) = self
            .connects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
        {
            return Ok(h.0);
        }
        let wide = to_wide(host);
        let raw = unsafe { WinHttpConnect(self.session.0, wide.as_ptr(), port, 0) };
        if raw.is_null() {
            return Err(winhttp_error(unsafe { GetLastError() }));
        }
        let mut map = self.connects.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get(&key) {
            let h = existing.0;
            drop(map);
            unsafe { WinHttpCloseHandle(raw) };
            return Ok(h);
        }
        map.insert(key, SendHandle(raw));
        Ok(raw)
    }
}

impl Drop for SessionHandles {
    fn drop(&mut self) {
        let connects =
            std::mem::take(&mut *self.connects.lock().unwrap_or_else(|e| e.into_inner()));
        for (_, h) in connects {
            unsafe { WinHttpCloseHandle(h.0) };
        }
        unsafe { WinHttpCloseHandle(self.session.0) };
    }
}

struct DeadlineEntry {
    when_ns: u64,
    id: u64,
    req: Weak<RequestState>,
}

impl Eq for DeadlineEntry {}
impl PartialEq for DeadlineEntry {
    fn eq(&self, other: &Self) -> bool {
        self.when_ns == other.when_ns && self.id == other.id
    }
}
impl Ord for DeadlineEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.when_ns
            .cmp(&other.when_ns)
            .then_with(|| self.id.cmp(&other.id))
    }
}
impl PartialOrd for DeadlineEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

struct TimerState {
    closed: bool,
    deadlines: BinaryHeap<Reverse<DeadlineEntry>>,
}

struct PoolShared {
    handles: Arc<SessionHandles>,
    started: Instant,
    idle_ms: i32,
    active: Mutex<ActiveRequests>,
    timer_lock: Mutex<TimerState>,
    timer_cv: Condvar,
    timer_thread: Mutex<Option<JoinHandle<()>>>,
}

struct ActiveRequests {
    closed: bool,
    by_id: BTreeMap<u64, Arc<RequestState>>,
}

impl PoolShared {
    fn now_ns(&self) -> u64 {
        (self.started.elapsed().as_nanos() as u64).max(1)
    }

    fn schedule_deadline(self: &Arc<Self>, id: u64, when_ns: u64, req: Weak<RequestState>) {
        let should_spawn = {
            let mut ts = self.timer_lock.lock().unwrap_or_else(|e| e.into_inner());
            if ts.closed {
                return;
            }
            if ts.deadlines.len() >= 1024 {
                ts.deadlines.retain(|Reverse(entry)| {
                    entry
                        .req
                        .upgrade()
                        .is_some_and(|r| r.deadline_ns.load(Ordering::Acquire) != 0)
                });
            }
            let prev_earliest = ts.deadlines.peek().map(|Reverse(e)| e.when_ns);
            ts.deadlines
                .push(Reverse(DeadlineEntry { when_ns, id, req }));
            if prev_earliest.is_none_or(|prev| when_ns < prev) {
                self.timer_cv.notify_one();
            }
            true
        };
        if should_spawn {
            let mut slot = self.timer_thread.lock().unwrap_or_else(|e| e.into_inner());
            if slot.is_none() {
                let pool = self.clone();
                if let Ok(handle) = thread::Builder::new()
                    .name("exact-winhttp-timer".into())
                    .spawn(move || timer_loop(pool))
                {
                    *slot = Some(handle);
                }
            }
        }
    }
}

fn timer_loop(pool: Arc<PoolShared>) {
    loop {
        let expired: Vec<Arc<RequestState>> = {
            let mut ts = pool.timer_lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if ts.closed {
                    return;
                }
                let now = pool.now_ns();
                let mut due = Vec::new();
                while let Some(Reverse(top)) = ts.deadlines.peek() {
                    if top.when_ns > now {
                        break;
                    }
                    let Reverse(entry) = ts.deadlines.pop().unwrap();
                    if let Some(req) = entry.req.upgrade() {
                        let cur = req.deadline_ns.load(Ordering::Acquire);
                        if cur == 0 {
                            continue;
                        }
                        if cur > now {
                            // Activity extended an idle deadline; reschedule without waking WinHTTP.
                            ts.deadlines.push(Reverse(DeadlineEntry {
                                when_ns: cur,
                                id: entry.id,
                                req: Arc::downgrade(&req),
                            }));
                        } else {
                            due.push(req);
                        }
                    }
                }
                if !due.is_empty() {
                    break due;
                }
                if let Some(Reverse(next)) = ts.deadlines.peek() {
                    let wait = Duration::from_nanos(next.when_ns.saturating_sub(now));
                    let (guard, _) = pool
                        .timer_cv
                        .wait_timeout(ts, wait)
                        .unwrap_or_else(|e| e.into_inner());
                    ts = guard;
                } else {
                    ts = pool.timer_cv.wait(ts).unwrap_or_else(|e| e.into_inner());
                }
            }
        };
        for req in expired {
            req.timed_out.store(true, Ordering::Release);
            req.finish(Err("The request timed out.".into()));
        }
    }
}

/// One opened library's pooled asynchronous WinHTTP client.
pub struct WinHttpClient {
    pool: Arc<PoolShared>,
}

/// Opens a pooled asynchronous WinHTTP client using Windows' system proxy and certificate store.
pub fn open_client() -> Result<Arc<dyn AsyncHttpClient>, String> {
    open_with_options(None, DEFAULT_IDLE_MS).map(|c| c as Arc<dyn AsyncHttpClient>)
}

/// Resolves the current Windows system proxy configuration once per library opening without
/// routing direct connections through `WinHttpAutoProxySvc` RPC on every concurrent request.
enum SystemProxy {
    NoProxy,
    Automatic,
    Named {
        proxy: Vec<u16>,
        bypass: Option<Vec<u16>>,
    },
}

unsafe fn copy_and_free_wide(ptr: *mut u16) -> Option<Vec<u16>> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    let out = if len > 0 {
        let slice = unsafe { std::slice::from_raw_parts(ptr, len + 1) };
        Some(slice.to_vec())
    } else {
        None
    };
    unsafe { GlobalFree(ptr.cast()) };
    out
}

fn read_system_proxy() -> SystemProxy {
    let mut ie = WinHttpCurrentUserIeProxyConfig {
        f_auto_detect: 0,
        lpsz_auto_config_url: ptr::null_mut(),
        lpsz_proxy: ptr::null_mut(),
        lpsz_proxy_bypass: ptr::null_mut(),
    };
    if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut ie) } != 0 {
        let auto_url = unsafe { copy_and_free_wide(ie.lpsz_auto_config_url) };
        let proxy = unsafe { copy_and_free_wide(ie.lpsz_proxy) };
        let bypass = unsafe { copy_and_free_wide(ie.lpsz_proxy_bypass) };
        if ie.f_auto_detect != 0 || auto_url.is_some() {
            return SystemProxy::Automatic;
        }
        if let Some(proxy) = proxy {
            return SystemProxy::Named { proxy, bypass };
        }
    }
    let mut def = WinHttpProxyInfo {
        dw_access_type: 0,
        lpsz_proxy: ptr::null_mut(),
        lpsz_proxy_bypass: ptr::null_mut(),
    };
    if unsafe { WinHttpGetDefaultProxyConfiguration(&mut def) } != 0 {
        let proxy = unsafe { copy_and_free_wide(def.lpsz_proxy) };
        let bypass = unsafe { copy_and_free_wide(def.lpsz_proxy_bypass) };
        if def.dw_access_type == WINHTTP_ACCESS_TYPE_NAMED_PROXY {
            if let Some(proxy) = proxy {
                return SystemProxy::Named { proxy, bypass };
            }
        }
    }
    SystemProxy::NoProxy
}

/// Opens a pooled asynchronous WinHTTP client with optional exclusive root CA DER (for local HTTPS
/// tests and benchmarks without touching the system store) and configurable idle silence timeout.
pub fn open_with_options(
    ca_der: Option<&[u8]>,
    idle_ms: i32,
) -> Result<Arc<WinHttpClient>, String> {
    open_with_proxy_mode(read_system_proxy(), ca_der, idle_ms)
}

/// Opens a pooled asynchronous WinHTTP client with an explicit proxy string (for live proxy tests
/// without mutating Windows system proxy settings).
pub fn open_with_proxy(
    proxy: &str,
    ca_der: Option<&[u8]>,
    idle_ms: i32,
) -> Result<Arc<WinHttpClient>, String> {
    open_with_proxy_mode(
        SystemProxy::Named {
            proxy: to_wide(proxy),
            bypass: None,
        },
        ca_der,
        idle_ms,
    )
}

fn open_with_proxy_mode(
    proxy_mode: SystemProxy,
    ca_der: Option<&[u8]>,
    idle_ms: i32,
) -> Result<Arc<WinHttpClient>, String> {
    let test_root = ca_der.map(ExclusiveRoot::from_der).transpose()?;
    let agent = to_wide("Exact");
    let session = match &proxy_mode {
        SystemProxy::NoProxy => unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_ASYNC,
            )
        },
        SystemProxy::Automatic => unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_ASYNC,
            )
        },
        SystemProxy::Named { proxy, bypass } => unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NAMED_PROXY,
                proxy.as_ptr(),
                bypass.as_ref().map_or(ptr::null(), |b| b.as_ptr()),
                WINHTTP_FLAG_ASYNC,
            )
        },
    };
    if session.is_null() {
        return Err(format!(
            "WinHttpOpen failed: {}",
            winhttp_error(unsafe { GetLastError() })
        ));
    }
    // Enable HTTP/2 and HTTP/3 where Windows supports both; fall back to HTTP/2 only if needed.
    let h2_h3: u32 = WINHTTP_PROTOCOL_FLAG_HTTP2 | WINHTTP_PROTOCOL_FLAG_HTTP3;
    let ok = unsafe {
        WinHttpSetOption(
            session,
            WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
            (&raw const h2_h3).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if ok == 0 {
        let h2: u32 = WINHTTP_PROTOCOL_FLAG_HTTP2;
        let _ = unsafe {
            WinHttpSetOption(
                session,
                WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
                (&raw const h2).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
    }
    // Allow up to 100 concurrent HTTP/1.1 connections per host (matching Apple hosts).
    let max_conns: u32 = 100;
    for opt in [
        WINHTTP_OPTION_MAX_CONNS_PER_SERVER,
        WINHTTP_OPTION_MAX_CONNS_PER_1_0_SERVER,
    ] {
        let _ = unsafe {
            WinHttpSetOption(
                session,
                opt,
                (&raw const max_conns).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
    }
    let handles = Arc::new(SessionHandles {
        session: SendHandle(session),
        connects: Mutex::new(HashMap::new()),
        test_root,
    });
    let pool = Arc::new(PoolShared {
        handles,
        started: Instant::now(),
        idle_ms,
        active: Mutex::new(ActiveRequests {
            closed: false,
            by_id: BTreeMap::new(),
        }),
        timer_lock: Mutex::new(TimerState {
            closed: false,
            deadlines: BinaryHeap::new(),
        }),
        timer_cv: Condvar::new(),
        timer_thread: Mutex::new(None),
    });
    Ok(Arc::new(WinHttpClient { pool }))
}

struct RequestState {
    pool: Arc<PoolShared>,
    handles: Arc<SessionHandles>,
    id: u64,
    writes: bool,
    head: bool,
    secure: bool,
    host_wide: Vec<u16>,
    body: Vec<u8>,
    handle: Mutex<Option<SendHandle>>,
    done: Mutex<Option<OnHopDone>>,
    idle_ns: u64,
    deadline_ns: AtomicU64,
    cancelled: AtomicBool,
    timed_out: AtomicBool,
    sent_once: AtomicBool,
    send_complete: AtomicBool,
    retried_write: AtomicBool,
    cert_checked: AtomicBool,
    cert_error: Mutex<Option<String>>,
    /// Only mutated sequentially between WinHTTP callbacks for this single request handle.
    reply: UnsafeCell<ReplyBuffer>,
}

struct ReplyBuffer {
    status: u16,
    /// The declared length, which WinHTTP does not hold a reply to.
    expected: Option<u64>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    chunk: Vec<u8>,
}

// SAFETY: `reply` is only accessed on WinHTTP's serialized async completion sequence for one
// `hRequest` (`HEADERS_AVAILABLE` -> `WinHttpReadData` -> `READ_COMPLETE` -> ... -> finish).
unsafe impl Send for RequestState {}
unsafe impl Sync for RequestState {}

impl RequestState {
    fn touch_idle(&self) {
        if self.idle_ns > 0 && self.deadline_ns.load(Ordering::Acquire) != 0 {
            let next = self.pool.now_ns().saturating_add(self.idle_ns);
            self.deadline_ns.store(next, Ordering::Release);
        }
    }

    /// The reply once WinHTTP has no more bytes, or an error if the connection ended early.
    fn received(&self) -> Result<HopReply, String> {
        // SAFETY: Exclusive sequential access for this request handle.
        let buf = unsafe { &mut *self.reply.get() };
        if buf.expected.is_some_and(|n| n != buf.body.len() as u64) {
            return Err("Connection terminated unexpectedly".into());
        }
        Ok(HopReply {
            status: buf.status,
            headers: std::mem::take(&mut buf.headers),
            body: std::mem::take(&mut buf.body),
        })
    }

    fn close_handle(&self) {
        let h = self.handle.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(h) = h {
            unsafe { WinHttpCloseHandle(h.0) };
        }
    }

    fn finish(&self, outcome: Result<HopReply, String>) {
        self.deadline_ns.store(0, Ordering::Release);
        let still_live = {
            let mut active = self.pool.active.lock().unwrap_or_else(|e| e.into_inner());
            let removed = active.by_id.remove(&self.id).is_some();
            !active.closed && removed
        };
        let done = self.done.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.close_handle();
        if still_live && !self.cancelled.load(Ordering::Acquire) {
            if let Some(done) = done {
                done(outcome);
            }
        }
    }
}

impl AsyncHttpClient for WinHttpClient {
    fn start(&self, id: u64, req: HopRequest, done: OnHopDone) {
        // WinHttpSendRequest takes a 32-bit length.
        let Ok(body_len) = u32::try_from(req.body.len()) else {
            done(Err("Windows sends at most 4 GiB in one request.".into()));
            return;
        };
        let secure = req.origin.scheme.eq_ignore_ascii_case("https");
        let host = req
            .origin
            .host
            .trim_start_matches('[')
            .trim_end_matches(']');
        let target = request_target(&req.url);
        let connect = match self.pool.handles.connect(host, req.origin.port) {
            Ok(h) => h,
            Err(why) => {
                done(Err(why));
                return;
            }
        };
        let verb = to_wide(req.method.as_str());
        let object = to_wide(&target);
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = unsafe {
            WinHttpOpenRequest(
                connect,
                verb.as_ptr(),
                object.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
            )
        };
        if h_req.is_null() {
            done(Err(winhttp_error(unsafe { GetLastError() })));
            return;
        }

        // Disable automatic redirects, cookie jar, and ambient authentication.
        let disable: u32 =
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        let _ = unsafe {
            WinHttpSetOption(
                h_req,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disable).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        let never: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let _ = unsafe {
            WinHttpSetOption(
                h_req,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&raw const never).cast(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if !req
            .headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("accept-encoding"))
        {
            let decomp: u32 = WINHTTP_DECOMPRESSION_FLAG_ALL;
            let _ = unsafe {
                WinHttpSetOption(
                    h_req,
                    WINHTTP_OPTION_DECOMPRESSION,
                    (&raw const decomp).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            };
        }
        if secure && self.pool.handles.test_root.is_some() {
            let sec_flags: u32 = SECURITY_FLAG_IGNORE_UNKNOWN_CA;
            let _ = unsafe {
                WinHttpSetOption(
                    h_req,
                    WINHTTP_OPTION_SECURITY_FLAGS,
                    (&raw const sec_flags).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            };
        }

        // Disable WinHTTP's coarse per-op timeouts and enforce exact `Idle` (activity-resetting)
        // and `LimitMs` (total wall-clock) deadlines through the pool's single timer thread.
        let _ = unsafe { WinHttpSetTimeouts(h_req, 0, 0, 0, 0) };
        let (idle_ns, initial_deadline_ns) = match req.timeout {
            HopTimeout::Idle => {
                let ns = (self.pool.idle_ms.max(1) as u64).saturating_mul(1_000_000);
                (ns, self.pool.now_ns().saturating_add(ns))
            }
            HopTimeout::None => (0, 0),
            HopTimeout::LimitMs(ms) => {
                let ns = ms.max(1).saturating_mul(1_000_000);
                (0, self.pool.now_ns().saturating_add(ns))
            }
        };

        for (name, value) in &req.headers {
            let line = to_wide(&format!("{name}: {value}\r\n"));
            let ok = unsafe {
                WinHttpAddRequestHeaders(
                    h_req,
                    line.as_ptr(),
                    (line.len() - 1) as u32,
                    WINHTTP_ADDREQ_FLAG_ADD,
                )
            };
            if ok == 0 {
                let err = winhttp_error(unsafe { GetLastError() });
                unsafe { WinHttpCloseHandle(h_req) };
                done(Err(err));
                return;
            }
        }

        let state = Arc::new(RequestState {
            pool: self.pool.clone(),
            handles: self.pool.handles.clone(),
            id,
            writes: req.writes,
            head: req.method == HttpMethod::Head,
            secure,
            host_wide: to_wide(host),
            body: req.body,
            handle: Mutex::new(Some(SendHandle(h_req))),
            done: Mutex::new(Some(done)),
            idle_ns,
            deadline_ns: AtomicU64::new(initial_deadline_ns),
            cancelled: AtomicBool::new(false),
            timed_out: AtomicBool::new(false),
            sent_once: AtomicBool::new(false),
            send_complete: AtomicBool::new(false),
            retried_write: AtomicBool::new(false),
            cert_checked: AtomicBool::new(false),
            cert_error: Mutex::new(None),
            reply: UnsafeCell::new(ReplyBuffer {
                status: 0,
                expected: None,
                headers: Vec::new(),
                body: Vec::new(),
                chunk: vec![0u8; READ_CHUNK_BYTES],
            }),
        });

        {
            let mut active = self.pool.active.lock().unwrap_or_else(|e| e.into_inner());
            if active.closed {
                drop(active);
                state.close_handle();
                return;
            }
            active.by_id.insert(id, state.clone());
        }

        let prev = unsafe {
            WinHttpSetStatusCallback(
                h_req,
                status_callback,
                WINHTTP_CALLBACK_FLAG_ALL_NOTIFICATIONS,
                0,
            )
        };
        if prev == usize::MAX {
            let err = winhttp_error(unsafe { GetLastError() });
            state.finish(Err(err));
            return;
        }

        let ctx_ptr = Arc::into_raw(state.clone()) as usize;
        let opt_ok = unsafe {
            WinHttpSetOption(
                h_req,
                WINHTTP_OPTION_CONTEXT_VALUE,
                (&raw const ctx_ptr).cast(),
                std::mem::size_of::<usize>() as u32,
            )
        };
        if opt_ok == 0 {
            let err = winhttp_error(unsafe { GetLastError() });
            // WinHTTP never took ownership of `ctx_ptr`.
            unsafe { drop(Arc::from_raw(ctx_ptr as *const RequestState)) };
            state.finish(Err(err));
            return;
        }

        if initial_deadline_ns > 0 {
            self.pool
                .schedule_deadline(id, initial_deadline_ns, Arc::downgrade(&state));
        }

        let (opt_ptr, opt_len) = if state.body.is_empty() {
            (ptr::null(), 0u32)
        } else {
            (state.body.as_ptr().cast(), body_len)
        };
        let sent = unsafe {
            WinHttpSendRequest(h_req, ptr::null(), 0, opt_ptr, opt_len, opt_len, ctx_ptr)
        };
        if sent == 0 {
            let err = unsafe { GetLastError() };
            state.finish(Err(winhttp_error(err)));
        }
    }

    fn cancel(&self, id: u64) {
        let req = self
            .pool
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_id
            .remove(&id);
        if let Some(req) = req {
            req.deadline_ns.store(0, Ordering::Release);
            req.cancelled.store(true, Ordering::Release);
            let _ = req.done.lock().unwrap_or_else(|e| e.into_inner()).take();
            req.close_handle();
        }
    }
}

impl Drop for WinHttpClient {
    fn drop(&mut self) {
        let pending = {
            let mut active = self.pool.active.lock().unwrap_or_else(|e| e.into_inner());
            active.closed = true;
            std::mem::take(&mut active.by_id)
        };
        for (_, req) in pending {
            req.deadline_ns.store(0, Ordering::Release);
            req.cancelled.store(true, Ordering::Release);
            let _ = req.done.lock().unwrap_or_else(|e| e.into_inner()).take();
            req.close_handle();
        }
        {
            let mut ts = self
                .pool
                .timer_lock
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            ts.closed = true;
            self.pool.timer_cv.notify_all();
        }
        if let Some(handle) = self
            .pool
            .timer_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

unsafe extern "system" fn status_callback(
    h_internet: Hinternet,
    dw_context: usize,
    status: u32,
    status_info: *mut c_void,
    status_info_len: u32,
) {
    if dw_context == 0 {
        return;
    }
    if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        // Guaranteed final callback for `h_internet`; ensure any non-cancelled caller receives an
        // error before releasing WinHTTP's `Arc<RequestState>`.
        let state = unsafe { Arc::from_raw(dw_context as *const RequestState) };
        if !state.cancelled.load(Ordering::Acquire) {
            state.finish(Err(map_error(&state, 0)));
        }
        drop(state);
        return;
    }
    let state = unsafe { &*(dw_context as *const RequestState) };

    match status {
        WINHTTP_CALLBACK_STATUS_CONNECTING_TO_SERVER
        | WINHTTP_CALLBACK_STATUS_CONNECTED_TO_SERVER => {
            if state.writes && state.sent_once.load(Ordering::Acquire) {
                state.retried_write.store(true, Ordering::Release);
                state.finish(Err("Connection terminated unexpectedly".into()));
            }
        }
        WINHTTP_CALLBACK_STATUS_SENDING_REQUEST => {
            state.touch_idle();
            if state.writes && state.send_complete.load(Ordering::Acquire) {
                state.retried_write.store(true, Ordering::Release);
                state.finish(Err("Connection terminated unexpectedly".into()));
                return;
            }
            if state.writes {
                state.sent_once.store(true, Ordering::Release);
            }
            if state.secure && !state.cert_checked.swap(true, Ordering::AcqRel) {
                if let Some(root) = &state.handles.test_root {
                    if let Err(why) = root.verify_request_cert(h_internet, &state.host_wide) {
                        *state.cert_error.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(why.clone());
                        state.finish(Err(why));
                    }
                }
            }
        }
        WINHTTP_CALLBACK_STATUS_REQUEST_SENT => {
            state.touch_idle();
            if state.writes {
                state.sent_once.store(true, Ordering::Release);
            }
        }
        WINHTTP_CALLBACK_STATUS_RESPONSE_RECEIVED => {
            state.touch_idle();
        }
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => {
            state.touch_idle();
            state.send_complete.store(true, Ordering::Release);
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let ok = unsafe { WinHttpReceiveResponse(h_internet, ptr::null_mut()) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                state.finish(Err(map_error(state, err)));
            }
        }
        WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => {
            state.touch_idle();
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let status_code = match query_status_code(h_internet) {
                Ok(code) => code,
                Err(why) => {
                    state.finish(Err(why));
                    return;
                }
            };
            let headers = match query_raw_headers(h_internet) {
                Ok(h) => h,
                Err(why) => {
                    state.finish(Err(why));
                    return;
                }
            };
            {
                // SAFETY: Exclusive sequential access for this request handle.
                let reply = unsafe { &mut *state.reply.get() };
                reply.status = status_code;
                reply.expected = (!state.head)
                    .then(|| declared_length(status_code, &headers))
                    .flatten();
                reply.headers = headers;
            }
            let ok = unsafe { WinHttpQueryDataAvailable(h_internet, ptr::null_mut()) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                state.finish(Err(map_error(state, err)));
            }
        }
        WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE => {
            state.touch_idle();
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let avail = if !status_info.is_null() {
                unsafe { *status_info.cast::<u32>() as usize }
            } else {
                0
            };
            if avail == 0 {
                state.finish(state.received());
                return;
            }
            let (buf_ptr, to_read) = {
                let buf = unsafe { &mut *state.reply.get() };
                let want = avail.min(LARGE_READ_CHUNK_BYTES);
                if buf.chunk.len() < want {
                    buf.chunk.resize(want, 0);
                }
                (buf.chunk.as_mut_ptr().cast(), want as u32)
            };
            let ok = unsafe { WinHttpReadData(h_internet, buf_ptr, to_read, ptr::null_mut()) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                state.finish(Err(map_error(state, err)));
            }
        }
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => {
            state.touch_idle();
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let read = status_info_len as usize;
            if read == 0 {
                state.finish(state.received());
                return;
            }
            {
                let buf = unsafe { &mut *state.reply.get() };
                buf.body.extend_from_slice(&buf.chunk[..read]);
            }
            let ok = unsafe { WinHttpQueryDataAvailable(h_internet, ptr::null_mut()) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                state.finish(Err(map_error(state, err)));
            }
        }
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
            let err = if !status_info.is_null() {
                unsafe { (*status_info.cast::<WinHttpAsyncResult>()).error }
            } else {
                0
            };
            state.finish(Err(map_error(state, err)));
        }
        _ => {}
    }
}

fn map_error(state: &RequestState, code: u32) -> String {
    if state.timed_out.load(Ordering::Acquire) || code == ERROR_WINHTTP_TIMEOUT {
        return "The request timed out.".into();
    }
    if let Some(why) = state
        .cert_error
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return why;
    }
    if state.retried_write.load(Ordering::Acquire) {
        return "Connection terminated unexpectedly".into();
    }
    winhttp_error(code)
}

fn winhttp_error(code: u32) -> String {
    match code {
        ERROR_WINHTTP_TIMEOUT => "The request timed out.".into(),
        ERROR_WINHTTP_OPERATION_CANCELLED => "The request was cancelled.".into(),
        0 => "HTTP request failed".into(),
        other => format!(
            "WinHTTP error {other}: {}",
            io::Error::from_raw_os_error(other as i32)
        ),
    }
}

fn query_status_code(h_req: Hinternet) -> Result<u16, String> {
    let mut code: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut code).cast(),
            &mut size,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(winhttp_error(unsafe { GetLastError() }));
    }
    Ok(code as u16)
}

fn query_raw_headers(h_req: Hinternet) -> Result<Vec<(String, String)>, String> {
    let mut byte_len: u32 = 0;
    let _ = unsafe {
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_RAW_HEADERS_CRLF,
            ptr::null(),
            ptr::null_mut(),
            &mut byte_len,
            ptr::null_mut(),
        )
    };
    let err = unsafe { GetLastError() };
    if err != ERROR_INSUFFICIENT_BUFFER || byte_len == 0 {
        return if err == 0 {
            Ok(Vec::new())
        } else {
            Err(winhttp_error(err))
        };
    }
    let mut wide = vec![0u16; (byte_len as usize).div_ceil(2)];
    let ok = unsafe {
        WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_RAW_HEADERS_CRLF,
            ptr::null(),
            wide.as_mut_ptr().cast(),
            &mut byte_len,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(winhttp_error(unsafe { GetLastError() }));
    }
    let len_u16 = (byte_len as usize) / 2;
    let text = String::from_utf16_lossy(&wide[..len_u16.min(wide.len())]);
    let mut headers = Vec::new();
    for (idx, line) in text.split("\r\n").enumerate() {
        // First line is the HTTP status line (`HTTP/1.1 200 OK`).
        if idx == 0 || line.is_empty() {
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    Ok(headers)
}

/// The length that the body must have. A decompressed body has another length than declared.
fn declared_length(status: u16, headers: &[(String, String)]) -> Option<u64> {
    let value = |name: &str| {
        let mut found = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name));
        found.next().map(|(_, v)| v.as_str())
    };
    if status == 204 || status == 304 || value("transfer-encoding").is_some() {
        return None;
    }
    match value("content-encoding") {
        Some(coding) if !coding.eq_ignore_ascii_case("identity") => None,
        _ => value("content-length")?.parse().ok(),
    }
}

fn request_target(url: &str) -> String {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let no_frag = after_scheme.split('#').next().unwrap_or(after_scheme);
    match no_frag.find(['/', '?']) {
        Some(pos) => {
            let tail = &no_frag[pos..];
            if tail.starts_with('?') {
                format!("/{tail}")
            } else {
                tail.to_owned()
            }
        }
        None => "/".to_owned(),
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
