//! Pooled streaming `libsoup-3.0` HTTP client for compiled app code on Linux (LLP 1279, step 2
//! & step 5b).
//!
//! Each opened library owns one dedicated `GMainContext` + `GMainLoop` + `SoupSession` on a single
//! thread, aborted and joined when that opening closes (P12: no process-wide mutable state).
//! Loaded via `dlopen` so builds need no `libsoup-3.0-dev` headers and apps that send nothing link
//! none of it (P9). Supports pull-based streaming responses with TCP/HTTP2 backpressure,
//! full-duplex streaming uploads, direct whole-file & byte-range uploads, and atomic staged file
//! downloads.

use super::soup_ffi::*;
use super::staging::{declared_length, open_upload_file, write_empty_file, StagingFile};
use exact_service_http::{
    AsyncHttpClient, HopBody, HopDest, HopEvent, HopRequest, HopTimeout, OnHopEvent,
};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::{c_char, c_int, c_ulong, c_void, CString},
    fs::File,
    io::Read,
    os::fd::{AsRawFd, IntoRawFd},
    os::unix::net::UnixStream,
    path::Path,
    ptr,
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

const DEFAULT_IDLE_MS: u64 = 60_000;
const INITIAL_READ_BUF: usize = 8 * 1024;
const STREAM_READ_BUF: usize = 256 * 1024;
const UPLOAD_CHUNK_BYTES: usize = 64 * 1024;

/// Owned `GCancellable*` safe to cancel and unref from any thread.
struct Cancellable {
    raw: *mut c_void,
    api: SoupApi,
}

unsafe impl Send for Cancellable {}
unsafe impl Sync for Cancellable {}

impl Cancellable {
    fn cancel(&self) {
        unsafe { (self.api.g_cancellable_cancel)(self.raw) };
    }
}

impl Drop for Cancellable {
    fn drop(&mut self) {
        unsafe { (self.api.g_object_unref)(self.raw) };
    }
}

struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

struct ActiveMap {
    closed: bool,
    handles: BTreeMap<u64, Cancellable>,
}

struct Shared {
    api: SoupApi,
    ctx: SendPtr,
    session: SendPtr,
    main_loop: SendPtr,
    worker: SendPtr,
    idle_ms: u64,
    active: Mutex<ActiveMap>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        unsafe { (self.api.g_main_context_unref)(self.ctx.0) };
    }
}

/// Worker-thread-exclusive table of live hops (never touched from any other thread).
struct WorkerState {
    inflight: BTreeMap<u64, InFlight>,
}

impl WorkerState {
    fn clear_all(&mut self, api: SoupApi) {
        let entries = std::mem::take(&mut self.inflight);
        for (_, mut item) in entries {
            item.cleanup(api);
        }
    }
}

/// One opened library's pooled streaming `libsoup-3.0` client.
pub struct SoupClient {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// Opens a pooled `libsoup-3.0` client with system proxy and system certificate settings.
pub fn open_client() -> Result<Arc<dyn AsyncHttpClient>, String> {
    open_with_options(None, DEFAULT_IDLE_MS).map(|c| c as Arc<dyn AsyncHttpClient>)
}

/// Opens a pooled `libsoup-3.0` client with optional custom anchor PEM (tests/benchmarks only)
/// and configurable idle silence timeout.
pub fn open_with_options(ca_pem: Option<&Path>, idle_ms: u64) -> Result<Arc<SoupClient>, String> {
    let api = SoupApi::load()?;
    let ca_cstr = ca_pem
        .map(|p| CString::new(p.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string()))
        .transpose()?;

    let (ready_tx, ready_rx) = mpsc::channel::<Result<Arc<Shared>, String>>();
    let worker = thread::Builder::new()
        .name("exact-soup-http".into())
        .spawn(move || {
            let ctx = unsafe { (api.g_main_context_new)() };
            unsafe { (api.g_main_context_push_thread_default)(ctx) };
            let main_loop = unsafe { (api.g_main_loop_new)(ctx, 0) };
            let session = unsafe {
                (api.soup_session_new_with_options)(
                    c"max-conns".as_ptr(),
                    256u32,
                    c"max-conns-per-host".as_ptr(),
                    100u32,
                    c"timeout".as_ptr(),
                    0u32,
                    c"idle-timeout".as_ptr(),
                    60u32,
                    ptr::null::<c_char>(),
                )
            };
            if session.is_null() {
                unsafe {
                    (api.g_main_loop_unref)(main_loop);
                    (api.g_main_context_pop_thread_default)(ctx);
                    (api.g_main_context_unref)(ctx);
                }
                let _ = ready_tx.send(Err("soup_session_new_with_options returned null".into()));
                return;
            }
            unsafe {
                let auth_type = (api.soup_auth_manager_get_type)();
                (api.soup_session_remove_feature_by_type)(session, auth_type);
            }
            if let Some(ca) = &ca_cstr {
                let mut err: *mut GError = ptr::null_mut();
                let db = unsafe { (api.g_tls_file_database_new)(ca.as_ptr(), &mut err) };
                if db.is_null() {
                    let msg = take_gerror(api, err);
                    unsafe {
                        (api.g_object_unref)(session);
                        (api.g_main_loop_unref)(main_loop);
                        (api.g_main_context_pop_thread_default)(ctx);
                        (api.g_main_context_unref)(ctx);
                    }
                    let _ = ready_tx.send(Err(format!("TLS CA database failed: {msg}")));
                    return;
                }
                unsafe {
                    (api.soup_session_set_tls_database)(session, db);
                    (api.g_object_unref)(db);
                }
            }

            let mut worker_state = Box::new(WorkerState {
                inflight: BTreeMap::new(),
            });
            let worker_ptr: *mut WorkerState = &mut *worker_state;

            let shared_ctx = unsafe { (api.g_main_context_ref)(ctx) };
            let shared = Arc::new(Shared {
                api,
                ctx: SendPtr(shared_ctx),
                session: SendPtr(session),
                main_loop: SendPtr(main_loop),
                worker: SendPtr(worker_ptr.cast()),
                idle_ms,
                active: Mutex::new(ActiveMap {
                    closed: false,
                    handles: BTreeMap::new(),
                }),
            });
            if ready_tx.send(Ok(shared)).is_err() {
                unsafe {
                    (api.soup_session_abort)(session);
                    (api.g_object_unref)(session);
                    (api.g_main_loop_unref)(main_loop);
                    (api.g_main_context_pop_thread_default)(ctx);
                    (api.g_main_context_unref)(ctx);
                }
                return;
            }
            unsafe {
                (api.g_main_loop_run)(main_loop);
                (api.soup_session_abort)(session);
                while (api.g_main_context_iteration)(ctx, 0) != 0 {}
                worker_state.clear_all(api);
                (api.g_object_unref)(session);
                while (api.g_main_context_iteration)(ctx, 0) != 0 {}
                worker_state.clear_all(api);
                (api.g_main_loop_unref)(main_loop);
                (api.g_main_context_pop_thread_default)(ctx);
                (api.g_main_context_unref)(ctx);
            }
            drop(worker_state);
        })
        .map_err(|e| format!("cannot start libsoup HTTP thread: {e}"))?;

    let shared = ready_rx
        .recv()
        .map_err(|_| "libsoup HTTP thread exited before ready".to_owned())??;
    Ok(Arc::new(SoupClient {
        shared,
        worker: Mutex::new(Some(worker)),
    }))
}

impl AsyncHttpClient for SoupClient {
    fn start(&self, id: u64, req: HopRequest, on_event: OnHopEvent) {
        let api = self.shared.api;
        let cancellable = unsafe { (api.g_cancellable_new)() };
        if cancellable.is_null() {
            on_event(HopEvent::Failed("g_cancellable_new failed".into()));
            return;
        }
        {
            let mut active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            if active.closed {
                drop(active);
                unsafe { (api.g_object_unref)(cancellable) };
                return;
            }
            let map_ref = unsafe { (api.g_object_ref)(cancellable) };
            active.handles.insert(id, Cancellable { raw: map_ref, api });
        }
        let cmd = Box::new(StartCmd {
            shared: self.shared.clone(),
            id,
            req,
            on_event,
            cancellable,
        });
        unsafe {
            (api.g_main_context_invoke_full)(
                self.shared.ctx.0,
                G_PRIORITY_DEFAULT,
                Some(run_start_cmd),
                Box::into_raw(cmd).cast(),
                Some(destroy_box::<StartCmd>),
            );
        }
    }

    fn read_next(&self, id: u64) {
        let is_live = {
            let active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            !active.closed && active.handles.contains_key(&id)
        };
        if !is_live {
            return;
        }
        let cmd = Box::new(IdCmd {
            shared: self.shared.clone(),
            id,
        });
        unsafe {
            (self.shared.api.g_main_context_invoke_full)(
                self.shared.ctx.0,
                G_PRIORITY_DEFAULT,
                Some(run_read_next_cmd),
                Box::into_raw(cmd).cast(),
                Some(destroy_box::<IdCmd>),
            );
        }
    }

    fn push_body(&self, id: u64, bytes: Vec<u8>, eof: bool) {
        let is_live = {
            let active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            !active.closed && active.handles.contains_key(&id)
        };
        if !is_live {
            return;
        }
        let cmd = Box::new(PushBodyCmd {
            shared: self.shared.clone(),
            id,
            bytes,
            eof,
        });
        unsafe {
            (self.shared.api.g_main_context_invoke_full)(
                self.shared.ctx.0,
                G_PRIORITY_DEFAULT,
                Some(run_push_body_cmd),
                Box::into_raw(cmd).cast(),
                Some(destroy_box::<PushBodyCmd>),
            );
        }
    }

    fn cancel(&self, id: u64) {
        let removed = self
            .shared
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .handles
            .remove(&id);
        if let Some(cancel) = removed {
            cancel.cancel();
            let cmd = Box::new(IdCmd {
                shared: self.shared.clone(),
                id,
            });
            unsafe {
                (self.shared.api.g_main_context_invoke_full)(
                    self.shared.ctx.0,
                    G_PRIORITY_DEFAULT,
                    Some(run_cancel_cmd),
                    Box::into_raw(cmd).cast(),
                    Some(destroy_box::<IdCmd>),
                );
            }
        }
    }
}

impl Drop for SoupClient {
    fn drop(&mut self) {
        let pending = {
            let mut active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            active.closed = true;
            std::mem::take(&mut active.handles)
        };
        for (_, cancel) in pending {
            cancel.cancel();
        }
        let quit = Box::new(self.shared.clone());
        unsafe {
            (self.shared.api.g_main_context_invoke_full)(
                self.shared.ctx.0,
                G_PRIORITY_DEFAULT,
                Some(run_quit_cmd),
                Box::into_raw(quit).cast(),
                Some(destroy_box::<Arc<Shared>>),
            );
        }
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

unsafe extern "C" fn destroy_box<T>(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<T>()) });
    }
}

struct StartCmd {
    shared: Arc<Shared>,
    id: u64,
    req: HopRequest,
    on_event: OnHopEvent,
    cancellable: *mut c_void,
}

impl Drop for StartCmd {
    fn drop(&mut self) {
        if !self.cancellable.is_null() {
            unsafe { (self.shared.api.g_object_unref)(self.cancellable) };
            self.cancellable = ptr::null_mut();
        }
    }
}

struct IdCmd {
    shared: Arc<Shared>,
    id: u64,
}

struct PushBodyCmd {
    shared: Arc<Shared>,
    id: u64,
    bytes: Vec<u8>,
    eof: bool,
}

struct CbCtx {
    shared: Arc<Shared>,
    id: u64,
}

impl CbCtx {
    fn into_raw(shared: &Arc<Shared>, id: u64) -> *mut c_void {
        Box::into_raw(Box::new(Self {
            shared: shared.clone(),
            id,
        }))
        .cast()
    }
}

unsafe extern "C" fn run_quit_cmd(data: *mut c_void) -> c_int {
    let shared = unsafe { &*data.cast::<Arc<Shared>>() };
    unsafe {
        (shared.api.soup_session_abort)(shared.session.0);
        (shared.api.g_main_loop_quit)(shared.main_loop.0);
    }
    0
}

enum UploadFeeder {
    Stream {
        writer: UnixStream,
        source: *mut c_void,
        pending: VecDeque<Vec<u8>>,
        front_off: usize,
        eof: bool,
        wanted: bool,
    },
    FileRange {
        writer: UnixStream,
        source: *mut c_void,
        file: File,
        remaining: u64,
        buf: Vec<u8>,
        off: usize,
    },
}

impl UploadFeeder {
    fn destroy_source(&mut self, api: SoupApi) {
        let src = match self {
            Self::Stream { source, .. } | Self::FileRange { source, .. } => source,
        };
        if !src.is_null() {
            unsafe {
                (api.g_source_destroy)(*src);
                (api.g_source_unref)(*src);
            }
            *src = ptr::null_mut();
        }
    }
}

enum DestMode {
    Stream {
        credits: u32,
        pending_eof_chunk: Option<Vec<u8>>,
    },
    File {
        path: String,
        staging: Option<StagingFile>,
    },
}

struct InFlight {
    shared: Arc<Shared>,
    id: u64,
    on_event: OnHopEvent,
    head: bool,
    msg: *mut c_void,
    cancellable: *mut c_void,
    stream: *mut c_void,
    timer: *mut c_void,
    signals: Vec<c_ulong>,
    idle_ms: Option<u64>,
    timed_out: bool,
    restarted_write: bool,
    expected_len: Option<u64>,
    received_bytes: u64,
    read_in_flight: bool,
    read_buf: Vec<u8>,
    dest: DestMode,
    upload: Option<UploadFeeder>,
}

impl InFlight {
    fn disarm_timer(&mut self, api: SoupApi) {
        if !self.timer.is_null() {
            unsafe {
                (api.g_source_destroy)(self.timer);
                (api.g_source_unref)(self.timer);
            }
            self.timer = ptr::null_mut();
        }
    }

    fn disconnect_signals(&mut self, api: SoupApi) {
        if !self.msg.is_null() {
            for sig in self.signals.drain(..) {
                unsafe { (api.g_signal_handler_disconnect)(self.msg, sig) };
            }
        }
    }

    fn close_upload(&mut self, api: SoupApi) {
        if let Some(mut up) = self.upload.take() {
            up.destroy_source(api);
        }
    }

    fn cleanup(&mut self, api: SoupApi) {
        self.disarm_timer(api);
        self.disconnect_signals(api);
        self.close_upload(api);
        if let DestMode::File { staging, .. } = &mut self.dest {
            *staging = None;
        }
        if !self.stream.is_null() {
            unsafe { (api.g_object_unref)(self.stream) };
            self.stream = ptr::null_mut();
        }
        if !self.msg.is_null() {
            unsafe { (api.g_object_unref)(self.msg) };
            self.msg = ptr::null_mut();
        }
        if !self.cancellable.is_null() {
            unsafe { (api.g_object_unref)(self.cancellable) };
            self.cancellable = ptr::null_mut();
        }
    }

    fn arm_timer(&mut self, ms: u64) {
        let api = self.shared.api;
        self.disarm_timer(api);
        let clamped = ms.clamp(1, u64::from(u32::MAX)) as u32;
        let source = unsafe { (api.g_timeout_source_new)(clamped) };
        let ctx_ptr = CbCtx::into_raw(&self.shared, self.id);
        unsafe {
            (api.g_source_set_callback)(
                source,
                Some(on_timeout),
                ctx_ptr,
                Some(destroy_box::<CbCtx>),
            );
            (api.g_source_attach)(source, self.shared.ctx.0);
        }
        self.timer = source;
    }

    fn reset_idle(&mut self) {
        if let Some(ms) = self.idle_ms {
            if !self.timer.is_null() {
                let api = self.shared.api;
                let ready = unsafe { (api.g_get_monotonic_time)() }
                    .saturating_add((ms as i64).saturating_mul(1_000));
                unsafe { (api.g_source_set_ready_time)(self.timer, ready) };
            } else {
                self.arm_timer(ms);
            }
        }
    }

    fn pause_idle(&mut self) {
        if self.idle_ms.is_some() {
            self.disarm_timer(self.shared.api);
        }
    }

    fn is_live(&self) -> bool {
        let active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
        !active.closed && active.handles.contains_key(&self.id)
    }

    fn emit(&self, event: HopEvent) {
        if self.is_live() {
            (self.on_event)(event);
        }
    }

    fn finish_with(&mut self, event: Option<HopEvent>) {
        let api = self.shared.api;
        self.cleanup(api);
        let still_live = {
            let mut active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            !active.closed && active.handles.remove(&self.id).is_some()
        };
        if still_live {
            if let Some(ev) = event {
                (self.on_event)(ev);
            }
        }
    }

    fn start_read(&mut self) {
        if self.read_in_flight || self.stream.is_null() {
            return;
        }
        if self.read_buf.is_empty() {
            self.read_buf = vec![0u8; INITIAL_READ_BUF];
        }
        self.read_in_flight = true;
        self.reset_idle();
        let api = self.shared.api;
        let buf_ptr = self.read_buf.as_mut_ptr().cast();
        let buf_len = self.read_buf.len();
        let ctx_ptr = CbCtx::into_raw(&self.shared, self.id);
        unsafe {
            (api.g_input_stream_read_async)(
                self.stream,
                buf_ptr,
                buf_len,
                G_PRIORITY_DEFAULT,
                self.cancellable,
                Some(on_read_done),
                ctx_ptr,
            );
        }
    }

    fn ensure_upload_watch(&mut self) {
        let api = self.shared.api;
        let (fd, source_slot) = match self.upload.as_mut() {
            Some(UploadFeeder::Stream { writer, source, .. }) => (writer.as_raw_fd(), source),
            Some(UploadFeeder::FileRange { writer, source, .. }) => (writer.as_raw_fd(), source),
            None => return,
        };
        if !source_slot.is_null() {
            return;
        }
        let src = unsafe { (api.g_unix_fd_source_new)(fd, G_IO_OUT | G_IO_ERR | G_IO_HUP) };
        let cb: GSourceFunc = unsafe {
            std::mem::transmute::<GUnixFdSourceFunc, GSourceFunc>(on_upload_writable)
        };
        let ctx_ptr = CbCtx::into_raw(&self.shared, self.id);
        unsafe {
            (api.g_source_set_callback)(src, Some(cb), ctx_ptr, Some(destroy_box::<CbCtx>));
            (api.g_source_attach)(src, self.shared.ctx.0);
        }
        *source_slot = src;
    }

    fn pump_upload(&mut self) {
        let api = self.shared.api;
        let mut ask_more = false;
        let mut close_now = false;
        let mut need_watch = false;
        let mut fail_msg: Option<String> = None;

        match self.upload.as_mut() {
            Some(UploadFeeder::Stream {
                writer,
                pending,
                front_off,
                eof,
                wanted,
                ..
            }) => {
                while let Some(front) = pending.front() {
                    if *front_off >= front.len() {
                        pending.pop_front();
                        *front_off = 0;
                        continue;
                    }
                    let slice = &front[*front_off..];
                    match nonblocking_send(writer.as_raw_fd(), slice) {
                        SendRes::Wrote(n) => {
                            *front_off += n;
                            if *front_off >= front.len() {
                                pending.pop_front();
                                *front_off = 0;
                            }
                        }
                        SendRes::WouldBlock => {
                            need_watch = true;
                            break;
                        }
                        SendRes::Closed => {
                            // Peer / libsoup closed the upload stream early (e.g. 413/401 reply).
                            close_now = true;
                            break;
                        }
                        SendRes::Err(e) => {
                            fail_msg = Some(format!("upload stream write failed: {e}"));
                            break;
                        }
                    }
                }
                if !need_watch && !close_now && fail_msg.is_none() {
                    if *eof {
                        close_now = true;
                    } else if !*wanted {
                        *wanted = true;
                        ask_more = true;
                    }
                }
            }
            Some(UploadFeeder::FileRange {
                writer,
                file,
                remaining,
                buf,
                off,
                ..
            }) => loop {
                if *off < buf.len() {
                    match nonblocking_send(writer.as_raw_fd(), &buf[*off..]) {
                        SendRes::Wrote(n) => {
                            *off += n;
                            if *off >= buf.len() {
                                buf.clear();
                                *off = 0;
                            }
                        }
                        SendRes::WouldBlock => {
                            need_watch = true;
                            break;
                        }
                        SendRes::Closed => {
                            close_now = true;
                            break;
                        }
                        SendRes::Err(e) => {
                            fail_msg = Some(format!("file range upload write failed: {e}"));
                            break;
                        }
                    }
                } else if *remaining == 0 {
                    close_now = true;
                    break;
                } else {
                    let want = (*remaining).min(UPLOAD_CHUNK_BYTES as u64) as usize;
                    buf.resize(want, 0);
                    match file.read(&mut buf[..want]) {
                        Ok(0) => {
                            buf.clear();
                            close_now = true;
                            break;
                        }
                        Ok(n) => {
                            buf.truncate(n);
                            *off = 0;
                            *remaining = remaining.saturating_sub(n as u64);
                        }
                        Err(e) => {
                            fail_msg = Some(format!("read upload file failed: {e}"));
                            break;
                        }
                    }
                }
            },
            None => return,
        }

        if let Some(err) = fail_msg {
            self.close_upload(api);
            unsafe { (api.g_cancellable_cancel)(self.cancellable) };
            self.finish_with(Some(HopEvent::Failed(err)));
            return;
        }
        if close_now {
            self.close_upload(api);
        } else if need_watch {
            self.ensure_upload_watch();
        } else if let Some(up) = self.upload.as_mut() {
            up.destroy_source(api);
        }
        if ask_more {
            self.emit(HopEvent::BodyWant {
                max_bytes: UPLOAD_CHUNK_BYTES,
            });
        }
    }
}

fn deliver_early(shared: &Shared, id: u64, on_event: &OnHopEvent, err: String) {
    let still_live = {
        let mut active = shared.active.lock().unwrap_or_else(|e| e.into_inner());
        !active.closed && active.handles.remove(&id).is_some()
    };
    if still_live {
        on_event(HopEvent::Failed(err));
    }
}

unsafe fn worker_of(shared: &Shared) -> &'static mut WorkerState {
    unsafe { &mut *shared.worker.0.cast::<WorkerState>() }
}

unsafe extern "C" fn run_start_cmd(data: *mut c_void) -> c_int {
    let cmd = unsafe { &mut *data.cast::<StartCmd>() };
    let shared = cmd.shared.clone();
    let api = shared.api;
    if unsafe { (api.g_cancellable_is_cancelled)(cmd.cancellable) } != 0 {
        return 0;
    }
    let method_c = match CString::new(cmd.req.method.as_str()) {
        Ok(c) => c,
        Err(_) => {
            deliver_early(&shared, cmd.id, &cmd.on_event, "invalid HTTP method".into());
            return 0;
        }
    };
    let url_c = match CString::new(cmd.req.url.as_str()) {
        Ok(c) => c,
        Err(_) => {
            deliver_early(&shared, cmd.id, &cmd.on_event, "invalid HTTP URL".into());
            return 0;
        }
    };
    let msg = unsafe { (api.soup_message_new)(method_c.as_ptr(), url_c.as_ptr()) };
    if msg.is_null() {
        deliver_early(&shared, cmd.id, &cmd.on_event, "malformed HTTP URL".into());
        return 0;
    }
    let mut flags = SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE;
    // `libsoup-3.0` treats `GET`/`HEAD`/`PUT`/`DELETE`/`OPTIONS` as idempotent and may
    // auto-requeue them if a pooled connection closes; send any idempotent-shaped write (including
    // method-override writes) on a fresh connection so writes are sent strictly at most once.
    if cmd.req.writes
        && matches!(
            cmd.req.method.as_str(),
            "GET" | "HEAD" | "PUT" | "DELETE" | "OPTIONS"
        )
    {
        flags |= SOUP_MESSAGE_NEW_CONNECTION;
    }
    unsafe { (api.soup_message_add_flags)(msg, flags) };

    let req_headers = unsafe { (api.soup_message_get_request_headers)(msg) };
    for (name, value) in &cmd.req.headers {
        let (Ok(k), Ok(v)) = (CString::new(name.as_str()), CString::new(value.as_str())) else {
            unsafe { (api.g_object_unref)(msg) };
            deliver_early(
                &shared,
                cmd.id,
                &cmd.on_event,
                "invalid NUL byte in HTTP header".into(),
            );
            return 0;
        };
        unsafe { (api.soup_message_headers_append)(req_headers, k.as_ptr(), v.as_ptr()) };
    }

    let mut upload_feeder: Option<UploadFeeder> = None;
    let mut initial_body_want = false;
    match &cmd.req.body {
        HopBody::Empty => {}
        HopBody::Bytes(bytes) if bytes.is_empty() => {}
        HopBody::Bytes(bytes) => {
            let gbytes = unsafe { (api.g_bytes_new)(bytes.as_ptr().cast(), bytes.len()) };
            unsafe {
                (api.soup_message_set_request_body_from_bytes)(msg, ptr::null(), gbytes);
                (api.g_bytes_unref)(gbytes);
            }
        }
        HopBody::File {
            path,
            start,
            length,
        } => match open_upload_file(path, *start, *length) {
            Ok((file, upload_len, total_len)) => {
                if upload_len > 0 {
                    if *start == 0 && upload_len == total_len {
                        let fd = file.into_raw_fd();
                        let gstream = unsafe { (api.g_unix_input_stream_new)(fd, 1) };
                        unsafe {
                            (api.soup_message_set_request_body)(
                                msg,
                                ptr::null(),
                                gstream,
                                upload_len as isize,
                            );
                            (api.g_object_unref)(gstream);
                        }
                    } else {
                        match UnixStream::pair() {
                            Ok((reader, writer)) => {
                                if let Err(e) = writer.set_nonblocking(true) {
                                    unsafe { (api.g_object_unref)(msg) };
                                    deliver_early(
                                        &shared,
                                        cmd.id,
                                        &cmd.on_event,
                                        format!("nonblocking upload pipe failed: {e}"),
                                    );
                                    return 0;
                                }
                                let rfd = reader.into_raw_fd();
                                let gstream = unsafe { (api.g_unix_input_stream_new)(rfd, 1) };
                                unsafe {
                                    (api.soup_message_set_request_body)(
                                        msg,
                                        ptr::null(),
                                        gstream,
                                        upload_len as isize,
                                    );
                                    (api.g_object_unref)(gstream);
                                }
                                upload_feeder = Some(UploadFeeder::FileRange {
                                    writer,
                                    source: ptr::null_mut(),
                                    file,
                                    remaining: upload_len,
                                    buf: Vec::new(),
                                    off: 0,
                                });
                            }
                            Err(e) => {
                                unsafe { (api.g_object_unref)(msg) };
                                deliver_early(
                                    &shared,
                                    cmd.id,
                                    &cmd.on_event,
                                    format!("create upload pipe failed: {e}"),
                                );
                                return 0;
                            }
                        }
                    }
                }
            }
            Err(why) => {
                unsafe { (api.g_object_unref)(msg) };
                deliver_early(&shared, cmd.id, &cmd.on_event, why);
                return 0;
            }
        },
        HopBody::Stream { length } => match UnixStream::pair() {
            Ok((reader, writer)) => {
                if let Err(e) = writer.set_nonblocking(true) {
                    unsafe { (api.g_object_unref)(msg) };
                    deliver_early(
                        &shared,
                        cmd.id,
                        &cmd.on_event,
                        format!("nonblocking upload stream failed: {e}"),
                    );
                    return 0;
                }
                let rfd = reader.into_raw_fd();
                let gstream = unsafe { (api.g_unix_input_stream_new)(rfd, 1) };
                let content_len = length.map_or(-1isize, |n| n as isize);
                unsafe {
                    (api.soup_message_set_request_body)(msg, ptr::null(), gstream, content_len);
                    (api.g_object_unref)(gstream);
                }
                upload_feeder = Some(UploadFeeder::Stream {
                    writer,
                    source: ptr::null_mut(),
                    pending: VecDeque::new(),
                    front_off: 0,
                    eof: false,
                    wanted: true,
                });
                initial_body_want = true;
            }
            Err(e) => {
                unsafe { (api.g_object_unref)(msg) };
                deliver_early(
                    &shared,
                    cmd.id,
                    &cmd.on_event,
                    format!("create upload stream failed: {e}"),
                );
                return 0;
            }
        },
    }

    let cancellable = cmd.cancellable;
    cmd.cancellable = ptr::null_mut();

    let (idle_ms, initial_timer_ms) = match cmd.req.timeout {
        HopTimeout::Idle => (Some(shared.idle_ms), Some(shared.idle_ms)),
        HopTimeout::None => (None, None),
        HopTimeout::LimitMs(ms) => (None, Some(ms)),
    };
    let dest = match &cmd.req.dest {
        HopDest::Stream => DestMode::Stream {
            credits: 1,
            pending_eof_chunk: None,
        },
        HopDest::File { path } => DestMode::File {
            path: path.clone(),
            staging: None,
        },
    };

    let mut inflight = InFlight {
        shared: shared.clone(),
        id: cmd.id,
        on_event: cmd.on_event.clone(),
        head: cmd.req.method.as_str() == "HEAD",
        msg,
        cancellable,
        stream: ptr::null_mut(),
        timer: ptr::null_mut(),
        signals: Vec::with_capacity(4),
        idle_ms,
        timed_out: false,
        restarted_write: false,
        expected_len: None,
        received_bytes: 0,
        read_in_flight: false,
        read_buf: Vec::new(),
        dest,
        upload: upload_feeder,
    };

    unsafe {
        if cmd.req.writes {
            let sig = (api.g_signal_connect_data)(
                msg,
                c"restarted".as_ptr(),
                on_restarted as *const c_void,
                CbCtx::into_raw(&shared, cmd.id),
                Some(destroy_box::<CbCtx>),
                0,
            );
            inflight.signals.push(sig);
        }
        if idle_ms.is_some() {
            for (name, handler) in [
                (c"wrote-headers", on_progress as *const c_void),
                (c"got-headers", on_progress as *const c_void),
                (c"wrote-body-data", on_wrote_body_data as *const c_void),
            ] {
                let sig = (api.g_signal_connect_data)(
                    msg,
                    name.as_ptr(),
                    handler,
                    CbCtx::into_raw(&shared, cmd.id),
                    Some(destroy_box::<CbCtx>),
                    0,
                );
                inflight.signals.push(sig);
            }
        }
        if let Some(ms) = initial_timer_ms {
            inflight.arm_timer(ms);
        }
    }

    let worker = unsafe { worker_of(&shared) };
    worker.inflight.insert(cmd.id, inflight);

    let send_ctx = CbCtx::into_raw(&shared, cmd.id);
    unsafe {
        (api.soup_session_send_async)(
            shared.session.0,
            msg,
            G_PRIORITY_DEFAULT,
            cancellable,
            Some(on_send_done),
            send_ctx,
        );
    }

    if let Some(entry) = worker.inflight.get_mut(&cmd.id) {
        if matches!(entry.upload, Some(UploadFeeder::FileRange { .. })) {
            entry.pump_upload();
        } else if initial_body_want {
            entry.emit(HopEvent::BodyWant {
                max_bytes: UPLOAD_CHUNK_BYTES,
            });
        }
    }
    0
}

unsafe extern "C" fn run_read_next_cmd(data: *mut c_void) -> c_int {
    let cmd = unsafe { &*data.cast::<IdCmd>() };
    let worker = unsafe { worker_of(&cmd.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cmd.id) {
        if let DestMode::Stream { credits, .. } = &mut entry.dest {
            *credits = credits.saturating_add(1);
            if !entry.read_in_flight && !entry.stream.is_null() {
                entry.start_read();
            }
        }
    }
    0
}

unsafe extern "C" fn run_push_body_cmd(data: *mut c_void) -> c_int {
    let cmd = unsafe { &mut *data.cast::<PushBodyCmd>() };
    let worker = unsafe { worker_of(&cmd.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cmd.id) {
        if let Some(UploadFeeder::Stream {
            pending,
            eof,
            wanted,
            ..
        }) = entry.upload.as_mut()
        {
            if !cmd.bytes.is_empty() {
                pending.push_back(std::mem::take(&mut cmd.bytes));
            }
            if cmd.eof {
                *eof = true;
            }
            *wanted = false;
        }
        entry.pump_upload();
        if !entry.is_live() {
            worker.inflight.remove(&cmd.id);
        }
    }
    0
}

unsafe extern "C" fn run_cancel_cmd(data: *mut c_void) -> c_int {
    let cmd = unsafe { &*data.cast::<IdCmd>() };
    let worker = unsafe { worker_of(&cmd.shared) };
    if let Some(mut entry) = worker.inflight.remove(&cmd.id) {
        entry.cleanup(cmd.shared.api);
    }
    0
}

unsafe extern "C" fn on_upload_writable(_fd: c_int, _cond: u32, user_data: *mut c_void) -> c_int {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let worker = unsafe { worker_of(&cb.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cb.id) {
        entry.pump_upload();
        if !entry.is_live() {
            worker.inflight.remove(&cb.id);
            return 0;
        }
        // Keep watching if source is still installed.
        let keep = match &entry.upload {
            Some(UploadFeeder::Stream { source, .. } | UploadFeeder::FileRange { source, .. }) => {
                !source.is_null()
            }
            None => false,
        };
        return c_int::from(keep);
    }
    0
}

unsafe extern "C" fn on_restarted(_msg: *mut c_void, user_data: *mut c_void) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let worker = unsafe { worker_of(&cb.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cb.id) {
        entry.restarted_write = true;
        unsafe { (entry.shared.api.g_cancellable_cancel)(entry.cancellable) };
    }
}

unsafe extern "C" fn on_progress(_msg: *mut c_void, user_data: *mut c_void) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let worker = unsafe { worker_of(&cb.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cb.id) {
        entry.reset_idle();
    }
}

unsafe extern "C" fn on_wrote_body_data(
    _msg: *mut c_void,
    _chunk_size: u32,
    user_data: *mut c_void,
) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let worker = unsafe { worker_of(&cb.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cb.id) {
        entry.reset_idle();
    }
}

unsafe extern "C" fn on_timeout(user_data: *mut c_void) -> c_int {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let worker = unsafe { worker_of(&cb.shared) };
    if let Some(entry) = worker.inflight.get_mut(&cb.id) {
        entry.timed_out = true;
        if !entry.timer.is_null() {
            unsafe { (entry.shared.api.g_source_unref)(entry.timer) };
            entry.timer = ptr::null_mut();
        }
        unsafe { (entry.shared.api.g_cancellable_cancel)(entry.cancellable) };
    }
    0
}

unsafe extern "C" fn on_send_done(
    session: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { Box::from_raw(user_data.cast::<CbCtx>()) };
    let api = cb.shared.api;
    let mut err: *mut GError = ptr::null_mut();
    let stream = unsafe { (api.soup_session_send_finish)(session, result, &mut err) };

    let worker = unsafe { worker_of(&cb.shared) };
    let Some(entry) = worker.inflight.get_mut(&cb.id) else {
        if !err.is_null() {
            let _ = take_gerror(api, err);
        }
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        return;
    };
    entry.disconnect_signals(api);

    if !err.is_null() {
        let detail = take_gerror(api, err);
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        let msg = if entry.timed_out {
            "The request timed out.".into()
        } else if entry.restarted_write {
            "Connection terminated unexpectedly".into()
        } else {
            detail
        };
        if let Some(mut finished) = worker.inflight.remove(&cb.id) {
            finished.finish_with(Some(HopEvent::Failed(msg)));
        }
        return;
    }

    let status = unsafe { (api.soup_message_get_status)(entry.msg) } as u16;
    let mut headers = Vec::new();
    let resp_headers = unsafe { (api.soup_message_get_response_headers)(entry.msg) };
    if !resp_headers.is_null() {
        unsafe {
            (api.soup_message_headers_foreach)(
                resp_headers,
                collect_header,
                (&raw mut headers).cast(),
            );
        }
    }
    entry.expected_len = (!entry.head)
        .then(|| declared_length(status, &headers))
        .flatten();
    entry.emit(HopEvent::Head { status, headers });

    // `on_event(Head)` may have cancelled this hop (e.g. redirect or budget denial).
    if !entry.is_live() {
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        if let Some(mut finished) = worker.inflight.remove(&cb.id) {
            finished.cleanup(api);
        }
        return;
    }

    if let DestMode::File { path, staging } = &mut entry.dest {
        if !(200..300).contains(&status) {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            if let Some(mut finished) = worker.inflight.remove(&cb.id) {
                finished.finish_with(Some(HopEvent::FileDone { bytes_written: 0 }));
            }
            return;
        }
        if stream.is_null() {
            let outcome = match write_empty_file(path, cb.id) {
                Ok(n) => HopEvent::FileDone { bytes_written: n },
                Err(why) => HopEvent::Failed(why),
            };
            if let Some(mut finished) = worker.inflight.remove(&cb.id) {
                finished.finish_with(Some(outcome));
            }
            return;
        }
        match StagingFile::create(path, cb.id) {
            Ok(sf) => *staging = Some(sf),
            Err(why) => {
                unsafe { (api.g_object_unref)(stream) };
                if let Some(mut finished) = worker.inflight.remove(&cb.id) {
                    finished.finish_with(Some(HopEvent::Failed(why)));
                }
                return;
            }
        }
    } else if stream.is_null() {
        if let Some(mut finished) = worker.inflight.remove(&cb.id) {
            finished.finish_with(Some(HopEvent::Chunk {
                bytes: Vec::new(),
                done: true,
            }));
        }
        return;
    }

    entry.stream = stream;
    entry.start_read();
}

unsafe extern "C" fn on_read_done(
    stream: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { Box::from_raw(user_data.cast::<CbCtx>()) };
    let api = cb.shared.api;
    let mut err: *mut GError = ptr::null_mut();
    let n = unsafe { (api.g_input_stream_read_finish)(stream, result, &mut err) };

    let worker = unsafe { worker_of(&cb.shared) };
    let Some(entry) = worker.inflight.get_mut(&cb.id) else {
        if !err.is_null() {
            let _ = take_gerror(api, err);
        }
        return;
    };
    entry.read_in_flight = false;

    if n < 0 || !err.is_null() {
        let detail = take_gerror(api, err);
        let msg = if entry.timed_out {
            "The request timed out.".into()
        } else if entry.restarted_write {
            "Connection terminated unexpectedly".into()
        } else {
            detail
        };
        if let Some(mut finished) = worker.inflight.remove(&cb.id) {
            finished.finish_with(Some(HopEvent::Failed(msg)));
        }
        return;
    }

    if n == 0 {
        if entry
            .expected_len
            .is_some_and(|exp| exp != entry.received_bytes)
        {
            if let Some(mut finished) = worker.inflight.remove(&cb.id) {
                finished.finish_with(Some(HopEvent::Failed(
                    "Connection terminated unexpectedly".into(),
                )));
            }
            return;
        }
        if let Some(mut finished) = worker.inflight.remove(&cb.id) {
            let final_event = match &mut finished.dest {
                DestMode::Stream {
                    pending_eof_chunk, ..
                } => HopEvent::Chunk {
                    bytes: pending_eof_chunk.take().unwrap_or_default(),
                    done: true,
                },
                DestMode::File { staging, .. } => match staging.take() {
                    Some(sf) => match sf.commit() {
                        Ok(written) => HopEvent::FileDone {
                            bytes_written: written,
                        },
                        Err(why) => HopEvent::Failed(why),
                    },
                    None => HopEvent::FileDone { bytes_written: 0 },
                },
            };
            finished.finish_with(Some(final_event));
        }
        return;
    }

    let count = n as usize;
    entry.received_bytes = entry.received_bytes.saturating_add(count as u64);
    entry.reset_idle();
    let grow = count == entry.read_buf.len() && entry.read_buf.len() < STREAM_READ_BUF;

    let mut chunk_to_emit: Option<Vec<u8>> = None;
    let mut should_read_now = false;
    let mut write_err: Option<String> = None;

    match &mut entry.dest {
        DestMode::File { staging, .. } => {
            if let Some(sf) = staging.as_mut() {
                if let Err(why) = sf.write_chunk(&entry.read_buf[..count]) {
                    write_err = Some(why);
                } else {
                    should_read_now = true;
                }
            }
        }
        DestMode::Stream {
            credits,
            pending_eof_chunk,
        } => {
            let mut bytes = entry.read_buf[..count].to_vec();
            if let Some(mut prev) = pending_eof_chunk.take() {
                prev.extend_from_slice(&bytes);
                bytes = prev;
            }
            if entry.expected_len == Some(entry.received_bytes) {
                // All declared bytes arrived; issue the zero-byte EOF read immediately so
                // `libsoup-3.0` returns the connection to its pool and small replies complete in
                // one `Chunk { done: true }` event without an extra `read_next` round trip.
                *pending_eof_chunk = Some(bytes);
                should_read_now = true;
            } else {
                *credits = credits.saturating_sub(1);
                chunk_to_emit = Some(bytes);
            }
        }
    }

    if grow {
        let next = (entry.read_buf.len() * 4).min(STREAM_READ_BUF);
        entry.read_buf.resize(next, 0);
    }

    if let Some(why) = write_err {
        if let Some(mut finished) = worker.inflight.remove(&cb.id) {
            finished.finish_with(Some(HopEvent::Failed(why)));
        }
        return;
    }

    if let Some(bytes) = chunk_to_emit {
        let pause = matches!(entry.dest, DestMode::Stream { credits: 0, .. });
        if pause {
            entry.pause_idle();
        }
        entry.emit(HopEvent::Chunk { bytes, done: false });
        if !entry.is_live() {
            if let Some(mut finished) = worker.inflight.remove(&cb.id) {
                finished.cleanup(api);
            }
            return;
        }
        // Keep pulling only if caller already supplied additional credit.
        if matches!(entry.dest, DestMode::Stream { credits, .. } if credits > 0) {
            should_read_now = true;
        }
    }

    if should_read_now {
        entry.start_read();
    }
}
