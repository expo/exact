//! Pooled asynchronous streaming WinHTTP client for compiled app code on Windows (LLP 1279,
//! step 2 & step 5b).
//!
//! Each opened library owns one `HINTERNET` session (`WINHTTP_FLAG_ASYNC`, automatic system proxy,
//! Windows system certificate store, HTTP/2 and HTTP/3) closed when that opening ends (P12: zero
//! process-wide mutable state). Redirects are disabled so `services/http` enforces grants and
//! cross-origin credential stripping on every hop. Supports pull-based streaming responses with
//! flow-control backpressure, streaming uploads (known length and chunked), direct whole-file &
//! byte-range uploads, and atomic staged file downloads.

use super::staging::{declared_length, open_upload_file, write_empty_file, StagingFile};
use super::winhttp_ca::ExclusiveRoot;
use super::winhttp_ffi::*;
use exact_service_http::{
    AsyncHttpClient, HopBody, HopDest, HopEvent, HopRequest, HopTimeout, OnHopEvent,
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, VecDeque},
    ffi::c_void,
    fs::File,
    io::Read,
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex, Weak,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const DEFAULT_IDLE_MS: i32 = 60_000;
const READ_CHUNK_BYTES: usize = 16 * 1024;
const STREAM_READ_BYTES: usize = 256 * 1024;
const UPLOAD_CHUNK_BYTES: usize = 64 * 1024;
const FILE_UPLOAD_CHUNK_BYTES: usize = 256 * 1024;

struct SendHandle(Hinternet);
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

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
            req.finish_with(HopEvent::Failed("The request timed out.".into()));
        }
    }
}

/// One opened library's pooled asynchronous streaming WinHTTP client.
pub struct WinHttpClient {
    pool: Arc<PoolShared>,
}

/// Opens a pooled asynchronous WinHTTP client using Windows' system proxy and certificate store.
pub fn open_client() -> Result<Arc<dyn AsyncHttpClient>, String> {
    open_with_options(None, DEFAULT_IDLE_MS).map(|c| c as Arc<dyn AsyncHttpClient>)
}

/// Opens a pooled asynchronous WinHTTP client with optional exclusive root CA DER and idle timeout.
pub fn open_with_options(
    ca_der: Option<&[u8]>,
    idle_ms: i32,
) -> Result<Arc<WinHttpClient>, String> {
    open_with_proxy_mode(read_system_proxy(), ca_der, idle_ms)
}

/// Opens a pooled asynchronous WinHTTP client with an explicit proxy string.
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

enum UploadIo {
    None,
    File {
        file: File,
        remaining: u64,
        write_buf: Vec<u8>,
        write_in_flight: bool,
    },
    Stream {
        chunked: bool,
        pending: VecDeque<Vec<u8>>,
        eof: bool,
        sent_zero: bool,
        wanted: bool,
        write_buf: Vec<u8>,
        write_in_flight: bool,
    },
}

enum DestIo {
    Stream {
        credits: u32,
        pending_eof_chunk: Option<Vec<u8>>,
    },
    File {
        path: String,
        staging: Option<StagingFile>,
    },
}

struct TransferIo {
    send_ready: bool,
    receive_started: bool,
    headers_ready: bool,
    read_in_flight: bool,
    expected: Option<u64>,
    received_bytes: u64,
    read_buf: Vec<u8>,
    upload: UploadIo,
    dest: DestIo,
}

struct RequestState {
    pool: Arc<PoolShared>,
    handles: Arc<SessionHandles>,
    id: u64,
    writes: bool,
    head: bool,
    secure: bool,
    host_wide: Vec<u16>,
    inline_body: Arc<[u8]>,
    handle: Mutex<Option<SendHandle>>,
    on_event: Mutex<Option<OnHopEvent>>,
    io: Mutex<TransferIo>,
    idle_ns: u64,
    deadline_ns: AtomicU64,
    cancelled: AtomicBool,
    timed_out: AtomicBool,
    finished: AtomicBool,
    sent_once: AtomicBool,
    body_done: AtomicBool,
    retried_write: AtomicBool,
    cert_checked: AtomicBool,
    cert_error: Mutex<Option<String>>,
}

impl RequestState {
    fn touch_idle(&self) {
        if self.idle_ns > 0 && self.deadline_ns.load(Ordering::Acquire) != 0 {
            let next = self.pool.now_ns().saturating_add(self.idle_ns);
            self.deadline_ns.store(next, Ordering::Release);
        }
    }

    fn resume_idle(self: &Arc<Self>) {
        if self.idle_ns > 0 {
            let next = self.pool.now_ns().saturating_add(self.idle_ns);
            let prev = self.deadline_ns.swap(next, Ordering::AcqRel);
            if prev == 0 {
                self.pool
                    .schedule_deadline(self.id, next, Arc::downgrade(self));
            }
        }
    }

    fn pause_idle(&self) {
        if self.idle_ns > 0 {
            self.deadline_ns.store(0, Ordering::Release);
        }
    }

    fn current_handle(&self) -> Option<Hinternet> {
        self.handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|h| h.0)
    }

    fn close_handle(&self) {
        let h = self.handle.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(h) = h {
            unsafe { WinHttpCloseHandle(h.0) };
        }
    }

    fn emit(&self, event: HopEvent) {
        if self.cancelled.load(Ordering::Acquire) || self.finished.load(Ordering::Acquire) {
            return;
        }
        let cb = self
            .on_event
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(cb) = cb {
            cb(event);
        }
    }

    fn finish_with(&self, event: HopEvent) {
        if self.finished.swap(true, Ordering::AcqRel) {
            return;
        }
        self.deadline_ns.store(0, Ordering::Release);
        let still_live = {
            let mut active = self.pool.active.lock().unwrap_or_else(|e| e.into_inner());
            let removed = active.by_id.remove(&self.id).is_some();
            !active.closed && removed
        };
        let cb = self
            .on_event
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        {
            let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
            if let DestIo::File { staging, .. } = &mut io.dest {
                *staging = None;
            }
        }
        self.close_handle();
        if still_live && !self.cancelled.load(Ordering::Acquire) {
            if let Some(cb) = cb {
                cb(event);
            }
        }
    }

    fn pump_write(&self) {
        enum NextOp {
            None,
            Write(*const u8, u32),
            Receive,
            WantBody,
            Fail(String),
        }

        let op = {
            let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
            if !io.send_ready
                || io.receive_started
                || self.finished.load(Ordering::Acquire)
                || self.cancelled.load(Ordering::Acquire)
                || self.timed_out.load(Ordering::Acquire)
            {
                NextOp::None
            } else {
                match &mut io.upload {
                    UploadIo::None => {
                        io.receive_started = true;
                        NextOp::Receive
                    }
                    UploadIo::File {
                        file,
                        remaining,
                        write_buf,
                        write_in_flight,
                    } => {
                        if *write_in_flight {
                            NextOp::None
                        } else if *remaining == 0 {
                            io.receive_started = true;
                            NextOp::Receive
                        } else {
                            let want = (*remaining).min(FILE_UPLOAD_CHUNK_BYTES as u64) as usize;
                            write_buf.resize(want, 0);
                            match file.read(&mut write_buf[..want]) {
                                Ok(0) => {
                                    *remaining = 0;
                                    io.receive_started = true;
                                    NextOp::Receive
                                }
                                Ok(n) => {
                                    *remaining = remaining.saturating_sub(n as u64);
                                    *write_in_flight = true;
                                    NextOp::Write(write_buf.as_ptr(), n as u32)
                                }
                                Err(e) => NextOp::Fail(format!("read upload file failed: {e}")),
                            }
                        }
                    }
                    UploadIo::Stream {
                        chunked,
                        pending,
                        eof,
                        sent_zero,
                        wanted,
                        write_buf,
                        write_in_flight,
                    } => {
                        if *write_in_flight {
                            NextOp::None
                        } else {
                            let mut next_chunk = None;
                            while let Some(c) = pending.pop_front() {
                                if !c.is_empty() {
                                    next_chunk = Some(c);
                                    break;
                                }
                            }
                            if let Some(chunk) = next_chunk {
                                if *chunked {
                                    let head = format!("{:X}\r\n", chunk.len());
                                    write_buf.clear();
                                    write_buf.reserve(head.len() + chunk.len() + 2);
                                    write_buf.extend_from_slice(head.as_bytes());
                                    write_buf.extend_from_slice(&chunk);
                                    write_buf.extend_from_slice(b"\r\n");
                                } else {
                                    *write_buf = chunk;
                                }
                                *write_in_flight = true;
                                NextOp::Write(write_buf.as_ptr(), write_buf.len() as u32)
                            } else if *eof {
                                if *chunked && !*sent_zero {
                                    *sent_zero = true;
                                    write_buf.clear();
                                    write_buf.extend_from_slice(b"0\r\n\r\n");
                                    *write_in_flight = true;
                                    NextOp::Write(write_buf.as_ptr(), write_buf.len() as u32)
                                } else {
                                    io.receive_started = true;
                                    NextOp::Receive
                                }
                            } else if !*wanted {
                                *wanted = true;
                                NextOp::WantBody
                            } else {
                                NextOp::None
                            }
                        }
                    }
                }
            }
        };

        match op {
            NextOp::None => {}
            NextOp::WantBody => {
                self.emit(HopEvent::BodyWant {
                    max_bytes: UPLOAD_CHUNK_BYTES,
                });
            }
            NextOp::Fail(why) => self.finish_with(HopEvent::Failed(why)),
            NextOp::Write(ptr, len) => {
                let Some(h_req) = self.current_handle() else {
                    return;
                };
                self.touch_idle();
                let ok = unsafe { WinHttpWriteData(h_req, ptr.cast(), len, ptr::null_mut()) };
                if ok == 0 {
                    let err = unsafe { GetLastError() };
                    self.finish_with(HopEvent::Failed(map_error(self, err)));
                }
            }
            NextOp::Receive => {
                self.body_done.store(true, Ordering::Release);
                let Some(h_req) = self.current_handle() else {
                    return;
                };
                self.touch_idle();
                let ok = unsafe { WinHttpReceiveResponse(h_req, ptr::null_mut()) };
                if ok == 0 {
                    let err = unsafe { GetLastError() };
                    self.finish_with(HopEvent::Failed(map_error(self, err)));
                }
            }
        }
    }

    fn pump_read(&self) {
        let req_args = {
            let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
            if !io.headers_ready
                || io.read_in_flight
                || self.finished.load(Ordering::Acquire)
                || self.cancelled.load(Ordering::Acquire)
                || self.timed_out.load(Ordering::Acquire)
            {
                None
            } else {
                let can_read = match &io.dest {
                    DestIo::File { .. } => true,
                    DestIo::Stream {
                        credits,
                        pending_eof_chunk,
                    } => *credits > 0 || pending_eof_chunk.is_some(),
                };
                if !can_read {
                    None
                } else {
                    io.read_in_flight = true;
                    Some(())
                }
            }
        };
        if req_args.is_none() {
            return;
        }
        let Some(h_req) = self.current_handle() else {
            return;
        };
        let ok = unsafe { WinHttpQueryDataAvailable(h_req, ptr::null_mut()) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            self.finish_with(HopEvent::Failed(map_error(self, err)));
        }
    }

    fn finish_eof(&self) {
        let final_event = {
            let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
            io.read_in_flight = false;
            if io.expected.is_some_and(|exp| exp != io.received_bytes) {
                HopEvent::Failed("Connection terminated unexpectedly".into())
            } else {
                match &mut io.dest {
                    DestIo::Stream {
                        pending_eof_chunk, ..
                    } => HopEvent::Chunk {
                        bytes: pending_eof_chunk.take().unwrap_or_default(),
                        done: true,
                    },
                    DestIo::File { staging, .. } => match staging.take() {
                        Some(sf) => match sf.commit() {
                            Ok(written) => HopEvent::FileDone {
                                bytes_written: written,
                            },
                            Err(why) => HopEvent::Failed(why),
                        },
                        None => HopEvent::FileDone { bytes_written: 0 },
                    },
                }
            }
        };
        self.finish_with(final_event);
    }
}

impl AsyncHttpClient for WinHttpClient {
    fn start(&self, id: u64, req: HopRequest, on_event: OnHopEvent) {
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
                on_event(HopEvent::Failed(why));
                return;
            }
        };

        let mut extra_headers: Vec<(String, String)> = Vec::new();
        let mut force_h1 = false;
        let inline_body: Arc<[u8]>;
        let (opt_len, total_len, upload_io) = match &req.body {
            HopBody::Empty => {
                inline_body = Arc::from([]);
                (0u32, 0u32, UploadIo::None)
            }
            HopBody::Bytes(bytes) => {
                let Ok(len) = u32::try_from(bytes.len()) else {
                    on_event(HopEvent::Failed(
                        "Windows sends at most 4 GiB inline in one request.".into(),
                    ));
                    return;
                };
                inline_body = bytes.clone();
                (len, len, UploadIo::None)
            }
            HopBody::File {
                path,
                start,
                length,
            } => {
                inline_body = Arc::from([]);
                match open_upload_file(path, *start, *length) {
                    Ok((file, upload_len, _)) => {
                        if upload_len == 0 {
                            (0u32, 0u32, UploadIo::None)
                        } else {
                            let total = match u32::try_from(upload_len) {
                                Ok(n) => n,
                                Err(_) => {
                                    if !has_header(&req.headers, "content-length") {
                                        extra_headers.push((
                                            "Content-Length".into(),
                                            upload_len.to_string(),
                                        ));
                                    }
                                    WINHTTP_IGNORE_REQUEST_TOTAL_LENGTH
                                }
                            };
                            (
                                0u32,
                                total,
                                UploadIo::File {
                                    file,
                                    remaining: upload_len,
                                    write_buf: Vec::new(),
                                    write_in_flight: false,
                                },
                            )
                        }
                    }
                    Err(why) => {
                        on_event(HopEvent::Failed(why));
                        return;
                    }
                }
            }
            HopBody::Stream { length } => {
                inline_body = Arc::from([]);
                match *length {
                    Some(0) => (0u32, 0u32, UploadIo::None),
                    Some(n) => {
                        let total = match u32::try_from(n) {
                            Ok(v) => v,
                            Err(_) => {
                                if !has_header(&req.headers, "content-length") {
                                    extra_headers.push(("Content-Length".into(), n.to_string()));
                                }
                                WINHTTP_IGNORE_REQUEST_TOTAL_LENGTH
                            }
                        };
                        (
                            0u32,
                            total,
                            UploadIo::Stream {
                                chunked: false,
                                pending: VecDeque::new(),
                                eof: false,
                                sent_zero: false,
                                wanted: false,
                                write_buf: Vec::new(),
                                write_in_flight: false,
                            },
                        )
                    }
                    None => {
                        force_h1 = true;
                        if !has_header(&req.headers, "transfer-encoding") {
                            extra_headers.push(("Transfer-Encoding".into(), "chunked".into()));
                        }
                        (
                            0u32,
                            WINHTTP_IGNORE_REQUEST_TOTAL_LENGTH,
                            UploadIo::Stream {
                                chunked: true,
                                pending: VecDeque::new(),
                                eof: false,
                                sent_zero: false,
                                wanted: false,
                                write_buf: Vec::new(),
                                write_in_flight: false,
                            },
                        )
                    }
                }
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
            on_event(HopEvent::Failed(winhttp_error(unsafe { GetLastError() })));
            return;
        }

        if force_h1 {
            let h1_only: u32 = 0;
            let _ = unsafe {
                WinHttpSetOption(
                    h_req,
                    WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
                    (&raw const h1_only).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            };
        }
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
        if !has_header(&req.headers, "accept-encoding") {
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
        let _ = unsafe { WinHttpSetTimeouts(h_req, 0, 0, 0, 0) };

        for (name, value) in req.headers.iter().chain(extra_headers.iter()) {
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
                on_event(HopEvent::Failed(err));
                return;
            }
        }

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
        let dest_io = match req.dest {
            HopDest::Stream => DestIo::Stream {
                credits: 1,
                pending_eof_chunk: None,
            },
            HopDest::File { path } => DestIo::File {
                path,
                staging: None,
            },
        };

        let state = Arc::new(RequestState {
            pool: self.pool.clone(),
            handles: self.pool.handles.clone(),
            id,
            writes: req.writes,
            head: req.method.as_str() == "HEAD",
            secure,
            host_wide: to_wide(host),
            inline_body,
            handle: Mutex::new(Some(SendHandle(h_req))),
            on_event: Mutex::new(Some(on_event)),
            io: Mutex::new(TransferIo {
                send_ready: false,
                receive_started: false,
                headers_ready: false,
                read_in_flight: false,
                expected: None,
                received_bytes: 0,
                read_buf: Vec::new(),
                upload: upload_io,
                dest: dest_io,
            }),
            idle_ns,
            deadline_ns: AtomicU64::new(initial_deadline_ns),
            cancelled: AtomicBool::new(false),
            timed_out: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            sent_once: AtomicBool::new(false),
            body_done: AtomicBool::new(false),
            retried_write: AtomicBool::new(false),
            cert_checked: AtomicBool::new(false),
            cert_error: Mutex::new(None),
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
            state.finish_with(HopEvent::Failed(err));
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
            unsafe { drop(Arc::from_raw(ctx_ptr as *const RequestState)) };
            state.finish_with(HopEvent::Failed(err));
            return;
        }

        if initial_deadline_ns > 0 {
            self.pool
                .schedule_deadline(id, initial_deadline_ns, Arc::downgrade(&state));
        }

        let opt_ptr = if opt_len == 0 {
            ptr::null()
        } else {
            state.inline_body.as_ptr().cast()
        };
        let sent = unsafe {
            WinHttpSendRequest(h_req, ptr::null(), 0, opt_ptr, opt_len, total_len, ctx_ptr)
        };
        if sent == 0 {
            let err = unsafe { GetLastError() };
            state.finish_with(HopEvent::Failed(winhttp_error(err)));
        }
    }

    fn read_next(&self, id: u64) {
        let req = self
            .pool
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_id
            .get(&id)
            .cloned();
        let Some(req) = req else {
            return;
        };
        {
            let mut io = req.io.lock().unwrap_or_else(|e| e.into_inner());
            if let DestIo::Stream { credits, .. } = &mut io.dest {
                *credits = credits.saturating_add(1);
            }
        }
        req.resume_idle();
        req.pump_read();
    }

    fn push_body(&self, id: u64, bytes: Vec<u8>, eof: bool) {
        let req = self
            .pool
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_id
            .get(&id)
            .cloned();
        let Some(req) = req else {
            return;
        };
        {
            let mut io = req.io.lock().unwrap_or_else(|e| e.into_inner());
            if let UploadIo::Stream {
                pending,
                eof: stream_eof,
                wanted,
                ..
            } = &mut io.upload
            {
                if !bytes.is_empty() {
                    pending.push_back(bytes);
                }
                if eof {
                    *stream_eof = true;
                }
                *wanted = false;
            }
        }
        req.pump_write();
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
            req.finished.store(true, Ordering::Release);
            let _ = req
                .on_event
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            {
                let mut io = req.io.lock().unwrap_or_else(|e| e.into_inner());
                if let DestIo::File { staging, .. } = &mut io.dest {
                    *staging = None;
                }
            }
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
            req.finished.store(true, Ordering::Release);
            let _ = req
                .on_event
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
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
        let state = unsafe { Arc::from_raw(dw_context as *const RequestState) };
        if !state.cancelled.load(Ordering::Acquire) && !state.finished.load(Ordering::Acquire) {
            state.finish_with(HopEvent::Failed(map_error(&state, 0)));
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
                state.finish_with(HopEvent::Failed(
                    "Connection terminated unexpectedly".into(),
                ));
            }
        }
        WINHTTP_CALLBACK_STATUS_SENDING_REQUEST => {
            state.touch_idle();
            if state.writes && state.body_done.load(Ordering::Acquire) {
                state.retried_write.store(true, Ordering::Release);
                state.finish_with(HopEvent::Failed(
                    "Connection terminated unexpectedly".into(),
                ));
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
                        state.finish_with(HopEvent::Failed(why));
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
            {
                let mut io = state.io.lock().unwrap_or_else(|e| e.into_inner());
                io.send_ready = true;
            }
            state.pump_write();
        }
        WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE => {
            state.touch_idle();
            {
                let mut io = state.io.lock().unwrap_or_else(|e| e.into_inner());
                match &mut io.upload {
                    UploadIo::File {
                        write_in_flight, ..
                    }
                    | UploadIo::Stream {
                        write_in_flight, ..
                    } => *write_in_flight = false,
                    UploadIo::None => {}
                }
            }
            state.pump_write();
        }
        WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => {
            state.touch_idle();
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let status_code = match query_status_code(h_internet) {
                Ok(code) => code,
                Err(why) => {
                    state.finish_with(HopEvent::Failed(why));
                    return;
                }
            };
            let headers = match query_raw_headers(h_internet) {
                Ok(h) => h,
                Err(why) => {
                    state.finish_with(HopEvent::Failed(why));
                    return;
                }
            };
            let expected = (!state.head)
                .then(|| declared_length(status_code, &headers))
                .flatten();
            let mut skip_file = false;
            let mut file_err: Option<String> = None;
            {
                let mut io = state.io.lock().unwrap_or_else(|e| e.into_inner());
                io.expected = expected;
                io.headers_ready = true;
                if let DestIo::File { path, staging } = &mut io.dest {
                    if !(200..300).contains(&status_code) {
                        skip_file = true;
                    } else if state.head || expected == Some(0) {
                        match write_empty_file(path, state.id) {
                            Ok(_) => skip_file = true,
                            Err(why) => file_err = Some(why),
                        }
                    } else {
                        match StagingFile::create(path, state.id) {
                            Ok(sf) => *staging = Some(sf),
                            Err(why) => file_err = Some(why),
                        }
                    }
                }
            }
            state.emit(HopEvent::Head {
                status: status_code,
                headers,
            });
            if state.cancelled.load(Ordering::Acquire) || state.finished.load(Ordering::Acquire) {
                return;
            }
            if let Some(why) = file_err {
                state.finish_with(HopEvent::Failed(why));
                return;
            }
            if skip_file {
                state.finish_with(HopEvent::FileDone { bytes_written: 0 });
                return;
            }
            state.pump_read();
        }
        WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE => {
            state.touch_idle();
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let avail = if !status_info.is_null() {
                unsafe { *(status_info.cast::<u32>()) }
            } else {
                0
            };
            if avail == 0 {
                state.finish_eof();
                return;
            }
            let want = (avail as usize).min(STREAM_READ_BYTES);
            let buf_ptr = {
                let mut io = state.io.lock().unwrap_or_else(|e| e.into_inner());
                if io.read_buf.len() < want {
                    io.read_buf.resize(want.max(READ_CHUNK_BYTES), 0);
                }
                io.read_buf.as_mut_ptr()
            };
            let Some(h_req) = state.current_handle() else {
                return;
            };
            let ok =
                unsafe { WinHttpReadData(h_req, buf_ptr.cast(), want as u32, ptr::null_mut()) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                state.finish_with(HopEvent::Failed(map_error(state, err)));
            }
        }
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => {
            state.touch_idle();
            if state.cancelled.load(Ordering::Acquire) || state.timed_out.load(Ordering::Acquire) {
                return;
            }
            let read = status_info_len as usize;
            if read == 0 {
                state.finish_eof();
                return;
            }

            let mut chunk_to_emit: Option<Vec<u8>> = None;
            let mut pause_idle = false;
            let mut write_err: Option<String> = None;
            let mut keep_reading = false;
            {
                let mut io_guard = state.io.lock().unwrap_or_else(|e| e.into_inner());
                let io = &mut *io_guard;
                io.read_in_flight = false;
                io.received_bytes = io.received_bytes.saturating_add(read as u64);
                let grow = read == io.read_buf.len() && io.read_buf.len() < STREAM_READ_BYTES;
                let expected = io.expected;
                let received = io.received_bytes;
                let read_slice = &io.read_buf[..read];
                let slice_copy = match &mut io.dest {
                    DestIo::File { staging, .. } => {
                        if let Some(sf) = staging.as_mut() {
                            if let Err(why) = sf.write_chunk(read_slice) {
                                write_err = Some(why);
                            } else {
                                keep_reading = true;
                            }
                        }
                        None
                    }
                    DestIo::Stream { .. } => Some(read_slice.to_vec()),
                };
                if let Some(mut bytes) = slice_copy {
                    if let DestIo::Stream {
                        credits,
                        pending_eof_chunk,
                    } = &mut io.dest
                    {
                        if let Some(mut prev) = pending_eof_chunk.take() {
                            prev.extend_from_slice(&bytes);
                            bytes = prev;
                        }
                        if expected == Some(received) {
                            *pending_eof_chunk = Some(bytes);
                            keep_reading = true;
                        } else {
                            *credits = credits.saturating_sub(1);
                            pause_idle = *credits == 0;
                            chunk_to_emit = Some(bytes);
                        }
                    }
                }
                if grow {
                    let next = (io.read_buf.len() * 4).min(STREAM_READ_BYTES);
                    io.read_buf.resize(next, 0);
                }
            }

            if let Some(why) = write_err {
                state.finish_with(HopEvent::Failed(why));
                return;
            }
            if let Some(bytes) = chunk_to_emit {
                if pause_idle {
                    state.pause_idle();
                }
                state.emit(HopEvent::Chunk { bytes, done: false });
                if state.cancelled.load(Ordering::Acquire) || state.finished.load(Ordering::Acquire)
                {
                    return;
                }
                let has_credits = {
                    let io = state.io.lock().unwrap_or_else(|e| e.into_inner());
                    matches!(io.dest, DestIo::Stream { credits, .. } if credits > 0)
                };
                if has_credits {
                    keep_reading = true;
                }
            }
            if keep_reading {
                state.pump_read();
            }
        }
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => {
            let err = if !status_info.is_null() {
                unsafe { (*status_info.cast::<WinHttpAsyncResult>()).error }
            } else {
                0
            };
            state.finish_with(HopEvent::Failed(map_error(state, err)));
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
