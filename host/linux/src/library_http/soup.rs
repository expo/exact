//! Pooled streaming `libsoup-3.0` HTTP client for compiled app code on Linux (LLP 1279, step 2,
//! step 5b & step 5d).
//!
//! Each opened library owns one dedicated `GMainContext` + `GMainLoop` + `SoupSession` on a single
//! thread, aborted and joined when that opening closes (P12: no process-wide mutable state).
//! Loaded once via `dlopen` (`OnceLock`) so builds need no `libsoup-3.0-dev` headers and apps that
//! send nothing link none of it (P9). External commands wake one persistent high-priority GLib
//! ready-source via `g_source_set_ready_time` (zero extra `eventfd` syscalls), worker-thread
//! `read_next` and `push_body` run inline without mutex or queue allocation, response bodies read
//! via `GPollableInputStream` in sub-128 KiB chunks, streaming/range uploads feed `libsoup-3.0`
//! through a zero-pipe userspace `GPollableInputStream`, and idle/limit deadlines share one sweep
//! timer.

use super::soup_ffi::*;
use super::soup_read::{drive_read, on_send_done};
use super::soup_stream::MemUploadStream;
use super::soup_upload::{
    attach_request_body, DestMode, PROGRESS_MIN_BYTES, PROGRESS_MIN_INTERVAL, UPLOAD_CHUNK_BYTES,
};
use exact_service_http::{
    AsyncHttpClient, HopDest, HopError, HopEvent, HopRequest, HopTimeout, NetErrorKind, OnHopEvent,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    ffi::{c_char, c_int, c_ulong, c_void, CStr, CString},
    path::Path,
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle, ThreadId},
    time::Instant,
};

const DEFAULT_IDLE_MS: u64 = 60_000;
pub(super) const INITIAL_READ_BUF: usize = 8 * 1024;
const MAX_CONNS: u32 = 4096;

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

#[derive(Clone, Copy)]
pub(super) struct SendPtr(pub(super) *mut c_void);
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

struct ActiveHandle {
    cancel: Cancellable,
    live: Arc<AtomicBool>,
}

struct ActiveMap {
    closed: bool,
    handles: BTreeMap<u64, ActiveHandle>,
    free_cancellables: Vec<SendPtr>,
    cmds: VecDeque<SoupCmd>,
}

enum SoupCmd {
    Start {
        id: u64,
        req: HopRequest,
        on_event: OnHopEvent,
        cancellable: SendPtr,
        live: Arc<AtomicBool>,
    },
    ReadNext(u64),
    PushBody {
        id: u64,
        bytes: Vec<u8>,
        eof: bool,
    },
    Cancel(u64),
    Quit,
}

pub(super) struct Shared {
    pub(super) api: SoupApi,
    pub(super) ctx: SendPtr,
    session: SendPtr,
    main_loop: SendPtr,
    worker: SendPtr,
    worker_tid: ThreadId,
    cmd_src: SendPtr,
    idle_ms: u64,
    closed: AtomicBool,
    state: Mutex<ActiveMap>,
    upload_ready: Mutex<Vec<u64>>,
    read_ready: Mutex<Vec<u64>>,
    pub(super) cmds_pending: AtomicBool,
    wake_pending: AtomicBool,
    worker_will_drain: AtomicBool,
    loop_alive: AtomicBool,
    pub(super) inline_read_id: AtomicU64,
    pub(super) inline_read_credits: AtomicU32,
}

impl Shared {
    fn enqueue_cmd_locked(&self, state: &mut ActiveMap, cmd: SoupCmd) -> bool {
        if !self.loop_alive.load(Ordering::Acquire) {
            state.cmds.push_back(cmd);
            return false;
        }
        state.cmds.push_back(cmd);
        self.cmds_pending.store(true, Ordering::Release);
        let inline_drain = thread::current().id() == self.worker_tid
            && self.worker_will_drain.load(Ordering::Acquire);
        !inline_drain && !self.wake_pending.swap(true, Ordering::AcqRel)
    }

    fn wake_cmd_source(&self) {
        if self.loop_alive.load(Ordering::Acquire) {
            unsafe { (self.api.g_source_set_ready_time)(self.cmd_src.0, 0) };
        }
    }

    fn enqueue_cmd(&self, cmd: SoupCmd) {
        let should_wake = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.enqueue_cmd_locked(&mut state, cmd)
        };
        if should_wake {
            self.wake_cmd_source();
        }
    }

    fn signal_upload_ready(self: &Arc<Self>, id: u64) {
        if !self.loop_alive.load(Ordering::Acquire) {
            return;
        }
        // When `read_nonblocking` invokes this from the GLib worker thread outside a `WorkerState`
        // borrow, deliver `BodyWant` / `Progress` immediately inline so streaming uploads refill
        // their 1 MiB buffer with zero `GSource` wakeups or `GMainLoop` stalls.
        if thread::current().id() == self.worker_tid
            && !self.worker_will_drain.load(Ordering::Acquire)
        {
            if let Ok(mut w) = worker_cell(self).try_borrow_mut() {
                let target = w.inflight.get_mut(&id).and_then(|e| {
                    let up = e.upload.clone()?;
                    let (batch, err, active) = up.take_updates();
                    if active && e.idle_ms.is_some() {
                        let now_us = unsafe { (self.api.g_get_monotonic_time)() };
                        e.reset_idle_at(now_us);
                    }
                    Some((e.on_event.clone(), e.live.clone(), batch, err))
                });
                drop(w);
                if let Some((cb, live, batch, None)) = target {
                    if !batch.is_empty() {
                        {
                            let _g = WillDrainGuard::enter(self);
                            batch.deliver(&live, &cb);
                        }
                        flush_inline_upload_events(self);
                        return;
                    }
                }
            }
        }
        {
            let mut list = self.upload_ready.lock().unwrap_or_else(|e| e.into_inner());
            if !list.contains(&id) {
                list.push(id);
            }
        }
        self.cmds_pending.store(true, Ordering::Release);
        if !self.wake_pending.swap(true, Ordering::AcqRel) {
            self.wake_cmd_source();
        }
    }

    pub(super) fn signal_read_continue(&self, id: u64) {
        if !self.loop_alive.load(Ordering::Acquire) {
            return;
        }
        {
            let mut list = self.read_ready.lock().unwrap_or_else(|e| e.into_inner());
            if !list.contains(&id) {
                list.push(id);
            }
        }
        self.cmds_pending.store(true, Ordering::Release);
        if !self.wake_pending.swap(true, Ordering::AcqRel) {
            self.wake_cmd_source();
        }
    }

    fn finish_remove_and_recycle(&self, id: u64, recycle: *mut c_void) {
        let mut drop_handle = None;
        let mut drop_raw = ptr::null_mut();
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !state.closed {
                drop_handle = state.handles.remove(&id);
                if !recycle.is_null() {
                    if state.free_cancellables.len() < 16
                        && unsafe { (self.api.g_cancellable_is_cancelled)(recycle) } == 0
                    {
                        state.free_cancellables.push(SendPtr(recycle));
                    } else {
                        drop_raw = recycle;
                    }
                }
            } else {
                drop_raw = recycle;
            }
        }
        if let Some(h) = drop_handle {
            h.live.store(false, Ordering::Release);
            drop(h);
        }
        if !drop_raw.is_null() {
            unsafe { (self.api.g_object_unref)(drop_raw) };
        }
    }

    fn finish_remove(&self, id: u64) -> bool {
        let removed = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return false;
            }
            state.handles.remove(&id)
        };
        if let Some(h) = removed {
            h.live.store(false, Ordering::Release);
            true
        } else {
            false
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let (leftover, free) = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            (
                std::mem::take(&mut state.cmds),
                std::mem::take(&mut state.free_cancellables),
            )
        };
        for cmd in leftover {
            if let SoupCmd::Start { cancellable, .. } = cmd {
                if !cancellable.0.is_null() {
                    unsafe { (self.api.g_object_unref)(cancellable.0) };
                }
            }
        }
        for c in free {
            if !c.0.is_null() {
                unsafe { (self.api.g_object_unref)(c.0) };
            }
        }
        unsafe { (self.api.g_main_context_unref)(self.ctx.0) };
    }
}

/// Marks the worker thread as about to drain commands after `on_event` returns so worker-thread
/// callbacks skip cross-thread GLib wakeups.
pub(super) struct WillDrainGuard<'a> {
    shared: &'a Shared,
    prev: bool,
}

impl<'a> WillDrainGuard<'a> {
    pub(super) fn enter(shared: &'a Shared) -> Self {
        let prev = shared.worker_will_drain.swap(true, Ordering::AcqRel);
        Self { shared, prev }
    }
}

impl Drop for WillDrainGuard<'_> {
    fn drop(&mut self) {
        self.shared
            .worker_will_drain
            .store(self.prev, Ordering::Release);
    }
}

/// Worker-thread-exclusive table of live hops, reusable scratch batch, and shared sweep timer.
pub(super) struct WorkerState {
    pub(super) inflight: BTreeMap<u64, InFlight>,
    draining: bool,
    cmd_batch: Vec<SoupCmd>,
    inline_upload_events: VecDeque<(u64, super::soup_stream::UploadBatch)>,
    sweep_timer: *mut c_void,
    sweep_next_us: i64,
    pub(super) known_pollable_gtype: usize,
}

impl WorkerState {
    pub(super) fn arm_sweep(&mut self, api: SoupApi, deadline_us: i64) {
        if !self.sweep_timer.is_null() && deadline_us < self.sweep_next_us {
            self.sweep_next_us = deadline_us;
            unsafe { (api.g_source_set_ready_time)(self.sweep_timer, deadline_us) };
        }
    }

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
            block_sigpipe_on_current_thread();
            let ctx = unsafe { (api.g_main_context_new)() };
            unsafe { (api.g_main_context_push_thread_default)(ctx) };
            let main_loop = unsafe { (api.g_main_loop_new)(ctx, 0) };
            let session = unsafe {
                (api.soup_session_new_with_options)(
                    c"max-conns".as_ptr(),
                    MAX_CONNS,
                    c"max-conns-per-host".as_ptr(),
                    MAX_CONNS,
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
                    let (_, msg) = take_gerror(api, err);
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

            let cmd_src = create_ready_source(api);
            let sweep_timer = create_ready_source(api);
            unsafe {
                (api.g_source_set_priority)(cmd_src, G_PRIORITY_HIGH);
            }

            let worker_state = Box::new(RefCell::new(WorkerState {
                inflight: BTreeMap::new(),
                draining: false,
                cmd_batch: Vec::with_capacity(8),
                inline_upload_events: VecDeque::new(),
                sweep_timer,
                sweep_next_us: i64::MAX,
                known_pollable_gtype: 0,
            }));
            let worker_ptr: *const RefCell<WorkerState> = &*worker_state;

            let shared_ctx = unsafe { (api.g_main_context_ref)(ctx) };
            let shared = Arc::new(Shared {
                api,
                ctx: SendPtr(shared_ctx),
                session: SendPtr(session),
                main_loop: SendPtr(main_loop),
                worker: SendPtr(worker_ptr.cast_mut().cast()),
                worker_tid: thread::current().id(),
                cmd_src: SendPtr(cmd_src),
                idle_ms,
                closed: AtomicBool::new(false),
                state: Mutex::new(ActiveMap {
                    closed: false,
                    handles: BTreeMap::new(),
                    free_cancellables: Vec::with_capacity(16),
                    cmds: VecDeque::with_capacity(16),
                }),
                upload_ready: Mutex::new(Vec::new()),
                read_ready: Mutex::new(Vec::new()),
                cmds_pending: AtomicBool::new(false),
                wake_pending: AtomicBool::new(false),
                worker_will_drain: AtomicBool::new(false),
                loop_alive: AtomicBool::new(true),
                inline_read_id: AtomicU64::new(0),
                inline_read_credits: AtomicU32::new(0),
            });

            unsafe {
                (api.g_source_set_callback)(
                    cmd_src,
                    Some(on_cmd_ready),
                    Box::into_raw(Box::new(shared.clone())).cast(),
                    Some(destroy_box::<Arc<Shared>>),
                );
                (api.g_source_attach)(cmd_src, ctx);

                (api.g_source_set_callback)(
                    sweep_timer,
                    Some(on_sweep_timer),
                    Box::into_raw(Box::new(shared.clone())).cast(),
                    Some(destroy_box::<Arc<Shared>>),
                );
                (api.g_source_attach)(sweep_timer, ctx);
            }

            let shared_for_shutdown = shared.clone();
            if ready_tx.send(Ok(shared)).is_err() {
                let _s = shared_for_shutdown
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                shared_for_shutdown
                    .loop_alive
                    .store(false, Ordering::Release);
                drop(_s);
                unsafe {
                    (api.g_source_destroy)(cmd_src);
                    (api.g_source_unref)(cmd_src);
                    (api.g_source_destroy)(sweep_timer);
                    (api.g_source_unref)(sweep_timer);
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
                {
                    let _s = shared_for_shutdown
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    shared_for_shutdown
                        .loop_alive
                        .store(false, Ordering::Release);
                }
                (api.soup_session_abort)(session);
                while (api.g_main_context_iteration)(ctx, 0) != 0 {}
                worker_state.borrow_mut().clear_all(api);
                (api.g_object_unref)(session);
                while (api.g_main_context_iteration)(ctx, 0) != 0 {}
                worker_state.borrow_mut().clear_all(api);
                (api.g_source_destroy)(cmd_src);
                (api.g_source_unref)(cmd_src);
                (api.g_source_destroy)(sweep_timer);
                (api.g_source_unref)(sweep_timer);
                while (api.g_main_context_iteration)(ctx, 0) != 0 {}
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
        let live = Arc::new(AtomicBool::new(true));
        let (prev, should_wake) = {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            let cancellable = match state.free_cancellables.pop() {
                Some(c) => c.0,
                None => unsafe { (api.g_cancellable_new)() },
            };
            if cancellable.is_null() {
                drop(state);
                if !self.shared.closed.load(Ordering::Acquire) {
                    on_event(HopEvent::Failed(HopError::new(
                        NetErrorKind::Other,
                        "g_cancellable_new failed",
                    )));
                }
                return;
            }
            let map_ref = unsafe { (api.g_object_ref)(cancellable) };
            let prev = state.handles.insert(
                id,
                ActiveHandle {
                    cancel: Cancellable { raw: map_ref, api },
                    live: live.clone(),
                },
            );
            let wake = self.shared.enqueue_cmd_locked(
                &mut state,
                SoupCmd::Start {
                    id,
                    req,
                    on_event,
                    cancellable: SendPtr(cancellable),
                    live,
                },
            );
            (prev, wake)
        };
        if should_wake {
            self.shared.wake_cmd_source();
        }
        if let Some(old) = prev {
            old.live.store(false, Ordering::Release);
            old.cancel.cancel();
        }
    }

    fn read_next(&self, id: u64) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        if thread::current().id() == self.shared.worker_tid
            && self.shared.inline_read_id.load(Ordering::Relaxed) == id
        {
            self.shared
                .inline_read_credits
                .fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.shared.enqueue_cmd(SoupCmd::ReadNext(id));
    }

    fn push_body(&self, id: u64, bytes: Vec<u8>, eof: bool) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        if thread::current().id() == self.shared.worker_tid
            && !self.shared.cmds_pending.load(Ordering::Acquire)
        {
            let up_opt = worker_cell(&self.shared)
                .try_borrow()
                .ok()
                .and_then(|w| w.inflight.get(&id).and_then(|e| e.upload.clone()));
            if let Some(up) = up_opt {
                let batch = up.push_body(bytes, eof);
                if !batch.is_empty() {
                    worker_cell(&self.shared)
                        .borrow_mut()
                        .inline_upload_events
                        .push_back((id, batch));
                }
                return;
            }
        }
        self.shared
            .enqueue_cmd(SoupCmd::PushBody { id, bytes, eof });
    }

    fn cancel(&self, id: u64) {
        let (removed, should_wake) = {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let h = state.handles.remove(&id);
            let wake = if h.is_some() {
                self.shared
                    .enqueue_cmd_locked(&mut state, SoupCmd::Cancel(id))
            } else {
                false
            };
            (h, wake)
        };
        if should_wake {
            self.shared.wake_cmd_source();
        }
        if let Some(h) = removed {
            h.live.store(false, Ordering::Release);
            h.cancel.cancel();
        }
    }
}

impl Drop for SoupClient {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        let (pending, should_wake) = {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.closed = true;
            let pending = std::mem::take(&mut state.handles);
            let wake = self.shared.enqueue_cmd_locked(&mut state, SoupCmd::Quit);
            (pending, wake)
        };
        if should_wake {
            self.shared.wake_cmd_source();
        }
        for (_, h) in pending {
            h.live.store(false, Ordering::Release);
            h.cancel.cancel();
        }
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

pub(super) unsafe extern "C" fn destroy_box<T>(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<T>()) });
    }
}

/// Exact two-argument `GClosureNotify` destructor for `g_signal_connect_data`.
unsafe extern "C" fn destroy_closure<T>(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<T>()) });
    }
}

pub(super) struct CbCtx {
    pub(super) shared: Arc<Shared>,
    pub(super) id: u64,
}

impl CbCtx {
    pub(super) fn into_raw(shared: &Arc<Shared>, id: u64) -> *mut c_void {
        Box::into_raw(Box::new(Self {
            shared: shared.clone(),
            id,
        }))
        .cast()
    }
}

pub(super) fn worker_cell(shared: &Shared) -> &RefCell<WorkerState> {
    unsafe { &*shared.worker.0.cast::<RefCell<WorkerState>>() }
}

fn flush_inline_upload_events(shared: &Arc<Shared>) {
    loop {
        let next = worker_cell(shared)
            .borrow_mut()
            .inline_upload_events
            .pop_front();
        let Some((id, batch)) = next else {
            break;
        };
        let target = {
            let w = worker_cell(shared).borrow();
            w.inflight
                .get(&id)
                .map(|e| (e.on_event.clone(), e.live.clone()))
        };
        let Some((cb, live)) = target else {
            continue;
        };
        let _g = WillDrainGuard::enter(shared);
        batch.deliver(&live, &cb);
    }
}

unsafe extern "C" fn on_cmd_ready(data: *mut c_void) -> c_int {
    let shared = unsafe { &*data.cast::<Arc<Shared>>() };
    drain_cmds_inner(shared, true);
    drain_upload_ready(shared);
    drain_read_ready(shared);
    1
}

pub(super) fn drain_cmds_on_worker(shared: &Arc<Shared>) {
    drain_cmds_inner(shared, false);
}

fn drain_cmds_inner(shared: &Arc<Shared>, clear_wake: bool) {
    flush_inline_upload_events(shared);
    if !clear_wake
        && (!shared.cmds_pending.load(Ordering::Acquire)
            || !shared.loop_alive.load(Ordering::Acquire))
    {
        return;
    }
    let mut batch = {
        let mut w = worker_cell(shared).borrow_mut();
        if w.draining {
            if clear_wake {
                let _s = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                shared.wake_pending.store(false, Ordering::Release);
                unsafe { (shared.api.g_source_set_ready_time)(shared.cmd_src.0, -1) };
            }
            return;
        }
        w.draining = true;
        std::mem::take(&mut w.cmd_batch)
    };
    let mut quit = false;
    let mut did_clear = false;
    loop {
        batch.clear();
        {
            let mut s = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            if clear_wake && !did_clear {
                shared.wake_pending.store(false, Ordering::Release);
                unsafe { (shared.api.g_source_set_ready_time)(shared.cmd_src.0, -1) };
                did_clear = true;
            }
            batch.extend(s.cmds.drain(..));
            shared.cmds_pending.store(false, Ordering::Release);
        }
        if batch.is_empty() {
            break;
        }
        for cmd in batch.drain(..) {
            match cmd {
                SoupCmd::Quit => {
                    {
                        let _s = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                        shared.loop_alive.store(false, Ordering::Release);
                    }
                    unsafe {
                        (shared.api.soup_session_abort)(shared.session.0);
                        (shared.api.g_main_loop_quit)(shared.main_loop.0);
                    }
                    quit = true;
                    break;
                }
                SoupCmd::Start {
                    id,
                    req,
                    on_event,
                    cancellable,
                    live,
                } => handle_start(shared, id, req, on_event, cancellable.0, live),
                SoupCmd::ReadNext(id) => handle_read_next(shared, id),
                SoupCmd::PushBody { id, bytes, eof } => handle_push_body(shared, id, bytes, eof),
                SoupCmd::Cancel(id) => handle_cancel(shared, id),
            }
            flush_inline_upload_events(shared);
        }
        if quit {
            break;
        }
    }
    let mut w = worker_cell(shared).borrow_mut();
    w.cmd_batch = batch;
    w.draining = false;
}

unsafe extern "C" fn on_sweep_timer(data: *mut c_void) -> c_int {
    let shared = unsafe { &*data.cast::<Arc<Shared>>() };
    let api = shared.api;
    let now_us = unsafe { (api.g_get_monotonic_time)() };
    let expired_paused: Vec<InFlight> = {
        let mut w = worker_cell(shared).borrow_mut();
        w.sweep_next_us = i64::MAX;
        unsafe { (api.g_source_set_ready_time)(w.sweep_timer, -1) };

        let mut min_next = i64::MAX;
        let mut remove_paused = Vec::new();
        for (&id, entry) in &mut w.inflight {
            if let (Some(ms), Some(up)) = (entry.idle_ms, entry.upload.as_ref()) {
                if up.take_activity() && entry.idle_deadline_us != i64::MAX {
                    entry.idle_deadline_us = deadline_after(now_us, ms);
                }
            }
            let eff = entry.idle_deadline_us.min(entry.limit_deadline_us);
            if eff <= now_us {
                entry.timed_out = true;
                entry.idle_deadline_us = i64::MAX;
                entry.limit_deadline_us = i64::MAX;
                unsafe { (api.g_cancellable_cancel)(entry.cancellable) };
                if !entry.read_in_flight && entry.read_source.is_null() && !entry.stream.is_null() {
                    remove_paused.push(id);
                }
            } else if eff < min_next {
                min_next = eff;
            }
        }
        if min_next < i64::MAX {
            w.sweep_next_us = min_next;
            unsafe { (api.g_source_set_ready_time)(w.sweep_timer, min_next) };
        }
        remove_paused
            .into_iter()
            .filter_map(|id| w.inflight.remove(&id))
            .collect()
    };

    for entry in expired_paused {
        finish_entry_outside_borrow(
            shared,
            entry,
            Some(HopEvent::Failed(HopError::new(
                NetErrorKind::Timeout,
                "The request timed out.",
            ))),
        );
    }
    drain_cmds_on_worker(shared);
    1
}

fn drain_upload_ready(shared: &Arc<Shared>) {
    let api = shared.api;
    let ids: Vec<u64> = {
        let mut list = shared
            .upload_ready
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if list.is_empty() {
            return;
        }
        std::mem::take(&mut *list)
    };
    let now_us = unsafe { (api.g_get_monotonic_time)() };
    for id in ids {
        let step = {
            let mut w = worker_cell(shared).borrow_mut();
            let Some(entry) = w.inflight.get_mut(&id) else {
                continue;
            };
            let Some(up) = entry.upload.as_ref() else {
                continue;
            };
            let (batch, err, active) = up.take_updates();
            if active {
                entry.reset_idle_at(now_us);
            }
            let cb = entry.on_event.clone();
            let live = entry.live.clone();
            let fail_entry = if let Some(err) = err {
                unsafe { (api.g_cancellable_cancel)(entry.cancellable) };
                w.inflight.remove(&id).map(|e| (e, err))
            } else {
                None
            };
            (cb, live, batch, fail_entry)
        };
        let (cb, live, batch, fail_entry) = step;
        {
            let _g = WillDrainGuard::enter(shared);
            batch.deliver(&live, &cb);
        }
        flush_inline_upload_events(shared);
        if let Some((entry, err)) = fail_entry {
            finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
        }
        drain_cmds_on_worker(shared);
    }
}

fn drain_read_ready(shared: &Arc<Shared>) {
    let ids: Vec<u64> = {
        let mut list = shared.read_ready.lock().unwrap_or_else(|e| e.into_inner());
        if list.is_empty() {
            return;
        }
        std::mem::take(&mut *list)
    };
    for id in ids {
        drive_read(shared, id, false);
    }
}

fn deadline_after(now_us: i64, ms: u64) -> i64 {
    let us = ms.min((i64::MAX / 2000) as u64) as i64 * 1_000;
    now_us.saturating_add(us.max(1_000))
}

pub(super) struct InFlight {
    pub(super) shared: Arc<Shared>,
    pub(super) id: u64,
    pub(super) live: Arc<AtomicBool>,
    pub(super) on_event: OnHopEvent,
    pub(super) head: bool,
    pub(super) report_progress: bool,
    pub(super) msg: *mut c_void,
    pub(super) cancellable: *mut c_void,
    pub(super) stream: *mut c_void,
    pub(super) is_pollable: bool,
    pub(super) read_source: *mut c_void,
    signals: Vec<c_ulong>,
    pub(super) idle_ms: Option<u64>,
    idle_deadline_us: i64,
    limit_deadline_us: i64,
    pub(super) timed_out: bool,
    pub(super) restarted_write: bool,
    pub(super) expected_len: Option<u64>,
    pub(super) received_bytes: u64,
    pub(super) direct_upload_total: Option<u64>,
    direct_upload_sent: u64,
    pub(super) direct_upload_prog_bytes: u64,
    direct_upload_prog_at: Instant,
    pub(super) read_in_flight: bool,
    pub(super) read_buf: Vec<u8>,
    pub(super) dest: DestMode,
    pub(super) upload: Option<Arc<MemUploadStream>>,
}

impl InFlight {
    pub(super) fn disarm_read_source(&mut self, api: SoupApi) {
        if !self.read_source.is_null() {
            unsafe {
                (api.g_source_destroy)(self.read_source);
                (api.g_source_unref)(self.read_source);
            }
            self.read_source = ptr::null_mut();
        }
    }

    pub(super) fn disconnect_signals(&mut self, api: SoupApi) {
        if !self.msg.is_null() {
            for sig in self.signals.drain(..) {
                unsafe { (api.g_signal_handler_disconnect)(self.msg, sig) };
            }
        }
    }

    pub(super) fn cleanup(&mut self, api: SoupApi) {
        self.disarm_read_source(api);
        self.disconnect_signals(api);
        if let Some(up) = self.upload.take() {
            up.mark_closed();
        }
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

    pub(super) fn reset_idle_at(&mut self, now_us: i64) -> Option<i64> {
        let ms = self.idle_ms?;
        let d = deadline_after(now_us, ms);
        self.idle_deadline_us = d;
        Some(d)
    }

    pub(super) fn pause_idle(&mut self) {
        if self.idle_ms.is_some() {
            self.idle_deadline_us = i64::MAX;
        }
    }
}

fn deliver_early(shared: &Shared, id: u64, on_event: &OnHopEvent, err: HopError) {
    if shared.finish_remove(id) {
        let _g = WillDrainGuard::enter(shared);
        on_event(HopEvent::Failed(err));
    }
}

/// Completes a hop: closes any staging/upload state first so failures never leave `.part` files
/// visible, delivers the terminal event while letting GObject teardown overlap with caller wakeup,
/// then unrefs GLib/libsoup objects before any queued command executes.
pub(super) fn finish_entry_outside_borrow(
    shared: &Shared,
    mut entry: InFlight,
    event: Option<HopEvent>,
) {
    if let Some(up) = entry.upload.take() {
        up.mark_closed();
    }
    if let DestMode::File { staging, .. } = &mut entry.dest {
        *staging = None;
    }
    let id = entry.id;
    let was_live =
        !shared.closed.load(Ordering::Acquire) && entry.live.swap(false, Ordering::AcqRel);
    if was_live {
        if let Some(ev) = event {
            let _g = WillDrainGuard::enter(shared);
            (entry.on_event)(ev);
        }
    }
    let recycle = if was_live && !entry.timed_out && !entry.restarted_write {
        let c = entry.cancellable;
        entry.cancellable = ptr::null_mut();
        c
    } else {
        ptr::null_mut()
    };
    entry.cleanup(shared.api);
    drop(entry);
    shared.finish_remove_and_recycle(id, recycle);
}

fn static_method_cstr(method: &str) -> Option<&'static CStr> {
    match method {
        "GET" => Some(c"GET"),
        "POST" => Some(c"POST"),
        "PUT" => Some(c"PUT"),
        "DELETE" => Some(c"DELETE"),
        "HEAD" => Some(c"HEAD"),
        "PATCH" => Some(c"PATCH"),
        "OPTIONS" => Some(c"OPTIONS"),
        _ => None,
    }
}

fn with_cstr_stack<R>(s: &str, f: impl FnOnce(*const c_char) -> R) -> Result<R, ()> {
    let bytes = s.as_bytes();
    if bytes.contains(&0) {
        return Err(());
    }
    if bytes.len() < 512 {
        let mut stack = [0u8; 512];
        stack[..bytes.len()].copy_from_slice(bytes);
        stack[bytes.len()] = 0;
        Ok(f(stack.as_ptr().cast()))
    } else {
        let owned = CString::new(bytes).map_err(|_| ())?;
        Ok(f(owned.as_ptr()))
    }
}

fn handle_start(
    shared: &Arc<Shared>,
    id: u64,
    req: HopRequest,
    on_event: OnHopEvent,
    mut cancellable: *mut c_void,
    live: Arc<AtomicBool>,
) {
    let api = shared.api;
    if unsafe { (api.g_cancellable_is_cancelled)(cancellable) } != 0
        || !live.load(Ordering::Acquire)
    {
        unsafe { (api.g_object_unref)(cancellable) };
        return;
    }
    let _method_owned: Option<CString>;
    let method_ptr = if let Some(s) = static_method_cstr(req.method.as_str()) {
        _method_owned = None;
        s.as_ptr()
    } else {
        match CString::new(req.method.as_str()) {
            Ok(c) => {
                _method_owned = Some(c);
                _method_owned.as_ref().unwrap().as_ptr()
            }
            Err(_) => {
                unsafe { (api.g_object_unref)(cancellable) };
                deliver_early(
                    shared,
                    id,
                    &on_event,
                    HopError::new(NetErrorKind::InvalidInput, "invalid HTTP method"),
                );
                return;
            }
        }
    };
    let msg = match with_cstr_stack(req.url.as_str(), |url_ptr| unsafe {
        (api.soup_message_new)(method_ptr, url_ptr)
    }) {
        Ok(m) => m,
        Err(()) => {
            unsafe { (api.g_object_unref)(cancellable) };
            deliver_early(
                shared,
                id,
                &on_event,
                HopError::new(NetErrorKind::InvalidInput, "invalid HTTP URL"),
            );
            return;
        }
    };
    if msg.is_null() {
        unsafe { (api.g_object_unref)(cancellable) };
        deliver_early(
            shared,
            id,
            &on_event,
            HopError::new(NetErrorKind::InvalidInput, "malformed HTTP URL"),
        );
        return;
    }
    let mut flags = SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE;
    if req.writes
        && matches!(
            req.method.as_str(),
            "GET" | "HEAD" | "PUT" | "DELETE" | "OPTIONS"
        )
    {
        flags |= SOUP_MESSAGE_NEW_CONNECTION;
    }
    unsafe { (api.soup_message_add_flags)(msg, flags) };

    if !req.headers.is_empty() {
        let req_headers = unsafe { (api.soup_message_get_request_headers)(msg) };
        for (name, value) in &req.headers {
            let (Ok(k), Ok(v)) = (CString::new(name.as_str()), CString::new(value.as_str())) else {
                unsafe {
                    (api.g_object_unref)(msg);
                    (api.g_object_unref)(cancellable);
                }
                deliver_early(
                    shared,
                    id,
                    &on_event,
                    HopError::new(
                        NetErrorKind::InvalidInput,
                        "invalid NUL byte in HTTP header",
                    ),
                );
                return;
            };
            unsafe { (api.soup_message_headers_append)(req_headers, k.as_ptr(), v.as_ptr()) };
        }
    }

    let notify_shared = shared.clone();
    let prepared = match attach_request_body(api, msg, &req, move || {
        let s = notify_shared.clone();
        Arc::new(move || s.signal_upload_ready(id))
    }) {
        Ok(p) => p,
        Err(err) => {
            unsafe {
                (api.g_object_unref)(msg);
                (api.g_object_unref)(cancellable);
            }
            deliver_early(shared, id, &on_event, err);
            return;
        }
    };
    let upload_stream = prepared.upload_stream;
    let initial_body_want = prepared.initial_body_want;
    let direct_upload_total = prepared.direct_upload_total;
    let has_large_direct_body = prepared.has_large_direct_body;

    let now_us = unsafe { (api.g_get_monotonic_time)() };
    let (idle_ms, idle_deadline_us, limit_deadline_us) = match req.timeout {
        HopTimeout::Idle => (
            Some(shared.idle_ms),
            deadline_after(now_us, shared.idle_ms),
            i64::MAX,
        ),
        HopTimeout::None => (None, i64::MAX, i64::MAX),
        HopTimeout::LimitMs(ms) => (None, i64::MAX, deadline_after(now_us, ms)),
    };
    let arm_deadline = idle_deadline_us.min(limit_deadline_us);

    let dest = match &req.dest {
        HopDest::Stream => DestMode::Stream {
            credits: 1,
            pending_eof_chunk: None,
            buf_cap: INITIAL_READ_BUF,
        },
        HopDest::File { path } => DestMode::File {
            path: path.clone(),
            staging: None,
            last_prog_bytes: 0,
            last_prog_at: Instant::now(),
        },
    };

    let mut inflight = InFlight {
        shared: shared.clone(),
        id,
        live: live.clone(),
        on_event: on_event.clone(),
        head: req.method.as_str() == "HEAD",
        report_progress: req.report_progress,
        msg,
        cancellable,
        stream: ptr::null_mut(),
        is_pollable: false,
        read_source: ptr::null_mut(),
        signals: Vec::new(),
        idle_ms,
        idle_deadline_us,
        limit_deadline_us,
        timed_out: false,
        restarted_write: false,
        expected_len: None,
        received_bytes: 0,
        direct_upload_total,
        direct_upload_sent: 0,
        direct_upload_prog_bytes: 0,
        direct_upload_prog_at: Instant::now(),
        read_in_flight: false,
        read_buf: Vec::new(),
        dest,
        upload: upload_stream,
    };
    cancellable = ptr::null_mut();
    let _ = cancellable;

    unsafe {
        if req.writes {
            let sig = (api.g_signal_connect_data)(
                msg,
                c"restarted".as_ptr(),
                on_restarted as *const c_void,
                CbCtx::into_raw(shared, id),
                Some(destroy_closure::<CbCtx>),
                0,
            );
            inflight.signals.push(sig);
        }
        if (req.report_progress && direct_upload_total.is_some())
            || (idle_ms.is_some() && has_large_direct_body)
        {
            let sig = (api.g_signal_connect_data)(
                msg,
                c"wrote-body-data".as_ptr(),
                on_wrote_body_data as *const c_void,
                CbCtx::into_raw(shared, id),
                Some(destroy_closure::<CbCtx>),
                0,
            );
            inflight.signals.push(sig);
        }
    }

    let send_cancellable = inflight.cancellable;
    {
        let mut w = worker_cell(shared).borrow_mut();
        if let Some(mut old) = w.inflight.insert(id, inflight) {
            old.cleanup(api);
        }
        if arm_deadline < i64::MAX {
            w.arm_sweep(api, arm_deadline);
        }
    }

    // Prime the streaming upload window before `soup_session_send_async` starts so synchronous
    // feeders fill the 1 MiB buffer upfront and libsoup never hits an initial `WOULD_BLOCK` or
    // creates an idle waiter `GSource`.
    if initial_body_want && live.load(Ordering::Acquire) {
        {
            let _g = WillDrainGuard::enter(shared);
            on_event(HopEvent::BodyWant {
                max_bytes: UPLOAD_CHUNK_BYTES,
            });
        }
        flush_inline_upload_events(shared);
        if !live.load(Ordering::Acquire) {
            handle_cancel(shared, id);
            return;
        }
    }

    let send_ctx = CbCtx::into_raw(shared, id);
    unsafe {
        (api.soup_session_send_async)(
            shared.session.0,
            msg,
            G_PRIORITY_HIGH,
            send_cancellable,
            Some(on_send_done),
            send_ctx,
        );
    }
}

fn handle_read_next(shared: &Arc<Shared>, id: u64) {
    let api = shared.api;
    let should_drive = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.inflight.get_mut(&id) else {
            return;
        };
        let DestMode::Stream { credits, .. } = &mut entry.dest else {
            return;
        };
        *credits = credits.saturating_add(1);
        if entry.stream.is_null() {
            false
        } else if entry.is_pollable {
            entry.read_source.is_null()
        } else if !entry.read_in_flight {
            let now_us = unsafe { (api.g_get_monotonic_time)() };
            if let Some(d) = entry.start_read_async(api, now_us) {
                w.arm_sweep(api, d);
            }
            false
        } else {
            false
        }
    };
    if should_drive {
        drive_read(shared, id, false);
    }
}

fn handle_push_body(shared: &Arc<Shared>, id: u64, bytes: Vec<u8>, eof: bool) {
    let (cb, live, batch) = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.inflight.get_mut(&id) else {
            return;
        };
        let Some(up) = entry.upload.as_ref() else {
            return;
        };
        let batch = up.push_body(bytes, eof);
        (entry.on_event.clone(), entry.live.clone(), batch)
    };
    if !batch.is_empty() {
        {
            let _g = WillDrainGuard::enter(shared);
            batch.deliver(&live, &cb);
        }
        flush_inline_upload_events(shared);
    }
}

pub(super) fn handle_cancel(shared: &Shared, id: u64) {
    let removed = worker_cell(shared).borrow_mut().inflight.remove(&id);
    if let Some(mut entry) = removed {
        entry.cleanup(shared.api);
    }
}

unsafe extern "C" fn on_restarted(_msg: *mut c_void, user_data: *mut c_void) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let mut w = worker_cell(&cb.shared).borrow_mut();
    if let Some(entry) = w.inflight.get_mut(&cb.id) {
        entry.restarted_write = true;
        unsafe { (entry.shared.api.g_cancellable_cancel)(entry.cancellable) };
    }
}

unsafe extern "C" fn on_wrote_body_data(
    _msg: *mut c_void,
    chunk_size: u32,
    user_data: *mut c_void,
) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let api = cb.shared.api;
    let now_us = unsafe { (api.g_get_monotonic_time)() };
    let prog = {
        let mut w = worker_cell(&cb.shared).borrow_mut();
        let Some(entry) = w.inflight.get_mut(&cb.id) else {
            return;
        };
        entry.reset_idle_at(now_us);
        if entry.report_progress {
            if let Some(total) = entry.direct_upload_total {
                entry.direct_upload_sent = entry
                    .direct_upload_sent
                    .saturating_add(u64::from(chunk_size))
                    .min(total);
                if entry.direct_upload_sent == total
                    || entry
                        .direct_upload_sent
                        .saturating_sub(entry.direct_upload_prog_bytes)
                        >= PROGRESS_MIN_BYTES
                    || entry.direct_upload_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL
                {
                    entry.direct_upload_prog_bytes = entry.direct_upload_sent;
                    entry.direct_upload_prog_at = Instant::now();
                    Some((
                        entry.on_event.clone(),
                        entry.live.clone(),
                        entry.direct_upload_sent,
                        total,
                    ))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some((on_event, live, done, total)) = prog {
        if live.load(Ordering::Acquire) {
            let _g = WillDrainGuard::enter(&cb.shared);
            on_event(HopEvent::Progress {
                upload: true,
                bytes_done: done,
                bytes_total: Some(total),
            });
        }
        drain_cmds_on_worker(&cb.shared);
    }
}
