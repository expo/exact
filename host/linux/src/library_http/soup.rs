//! Pooled streaming `libsoup-3.0` HTTP client for compiled app code on Linux (LLP 1279, step 2,
//! step 5b, and step 5d B.21).
//!
//! Each opened library owns one dedicated `GMainContext` + `GMainLoop` + `SoupSession` on a single
//! thread plus a lazily started background disk worker (`exact-soup-io`), both shut down and joined
//! when that opening closes (P12: no process-wide mutable state).

use super::soup_ffi::*;
use super::soup_io::{DiskJob, DiskResult, DiskWorker};
use super::soup_read::{begin_read_outside_borrow, handle_disk_done, on_send_done};
use super::soup_upload::{
    attach_nonfile_body, DestMode, UploadState, FILE_UPLOAD_CHUNK_BYTES, PROGRESS_MIN_BYTES,
    PROGRESS_MIN_INTERVAL, UPLOAD_CHUNK_BYTES, UPLOAD_WINDOW_BYTES,
};
use exact_service_http::{
    AsyncHttpClient, HopBody, HopDest, HopError, HopEvent, HopRequest, HopTimeout, NetErrorKind,
    OnHopEvent,
};
#[cfg(test)]
use std::time::Duration;
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    ffi::{c_char, c_int, c_ulong, c_void, CString},
    path::Path,
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex, Weak,
    },
    thread::{self, JoinHandle},
    time::Instant,
};

const DEFAULT_IDLE_MS: u64 = 60_000;
pub(super) const INITIAL_READ_BUF: usize = 16 * 1024;
pub(super) const STREAM_READ_BUF: usize = 112 * 1024;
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

pub(super) struct SendPtr(pub(super) *mut c_void);
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

struct ActiveMap {
    closed: bool,
    handles: BTreeMap<u64, (u64, Cancellable)>,
}

enum SoupCmd {
    Start {
        id: u64,
        gen: u64,
        req: HopRequest,
        on_event: OnHopEvent,
        cancellable: SendPtr,
    },
    ReadNext {
        id: u64,
        gen: u64,
    },
    ReadContinue {
        id: u64,
        gen: u64,
    },
    PushBody {
        id: u64,
        gen: u64,
        bytes: Vec<u8>,
        eof: bool,
    },
    UploadDrain {
        id: u64,
        gen: u64,
    },
    Cancel {
        id: u64,
        gen: u64,
    },
    DiskDone {
        id: u64,
        gen: u64,
        res: DiskResult,
    },
    #[cfg(test)]
    ForceTimedOut(u64),
    Quit,
}

struct SharedQueue {
    loop_alive: bool,
    /// Owned `g_source_ref` on `cmd_src`; destroyed on worker shutdown and unreffed in `Drop`.
    cmd_src: *mut c_void,
    cmds: VecDeque<SoupCmd>,
}

unsafe impl Send for SharedQueue {}

pub(super) struct Shared {
    pub(super) api: SoupApi,
    pub(super) session: SendPtr,
    main_loop: SendPtr,
    worker: SendPtr,
    idle_ms: u64,
    next_gen: AtomicU64,
    active: Mutex<ActiveMap>,
    queue: Mutex<SharedQueue>,
    disk: DiskWorker,
}

impl Shared {
    fn enqueue_cmd(&self, cmd: SoupCmd) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if !q.loop_alive {
            drop(q);
            drop_unconsumed_cmd(self.api, cmd);
            return;
        }
        q.cmds.push_back(cmd);
        unsafe { (self.api.g_source_set_ready_time)(q.cmd_src, 0) };
    }

    pub(super) fn enqueue_read_continue(&self, id: u64, gen: u64) {
        self.enqueue_cmd(SoupCmd::ReadContinue { id, gen });
    }

    pub(super) fn make_upload_drain_notifier(
        self: &Arc<Self>,
        id: u64,
        gen: u64,
    ) -> Arc<dyn Fn() + Send + Sync> {
        let weak = Arc::downgrade(self);
        Arc::new(move || {
            if let Some(shared) = weak.upgrade() {
                shared.enqueue_cmd(SoupCmd::UploadDrain { id, gen });
            }
        })
    }

    pub(super) fn submit_disk(self: &Arc<Self>, job: DiskJob) -> Result<(), DiskJob> {
        let weak = Arc::downgrade(self);
        self.disk.submit(job, move || {
            let w = weak.clone();
            Box::new(move |id, gen, res| {
                if let Some(shared) = w.upgrade() {
                    shared.enqueue_cmd(SoupCmd::DiskDone { id, gen, res });
                }
            })
        })
    }

    pub(super) fn drop_staging_off_loop(self: &Arc<Self>, staging: super::staging::StagingFile) {
        if let Err(job) = self.submit_disk(DiskJob::DropStaging(staging)) {
            drop(job);
        }
    }

    pub(super) fn drop_file_off_loop(self: &Arc<Self>, file: std::fs::File) {
        if let Err(job) = self.submit_disk(DiskJob::DropFile(file)) {
            drop(job);
        }
    }

    fn current_gen(&self, id: u64) -> Option<u64> {
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        (!active.closed)
            .then(|| active.handles.get(&id).map(|(g, _)| *g))
            .flatten()
    }

    pub(super) fn is_live(&self, id: u64, gen: u64) -> bool {
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        !active.closed && active.handles.get(&id).is_some_and(|(g, _)| *g == gen)
    }

    pub(super) fn finish_remove(&self, id: u64, gen: u64) -> bool {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.closed {
            return false;
        }
        if active.handles.get(&id).is_some_and(|(g, _)| *g == gen) {
            active.handles.remove(&id);
            true
        } else {
            false
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let (leftover, cmd_src) = {
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.loop_alive = false;
            let cmds = std::mem::take(&mut q.cmds);
            let src = q.cmd_src;
            q.cmd_src = ptr::null_mut();
            (cmds, src)
        };
        for cmd in leftover {
            drop_unconsumed_cmd(self.api, cmd);
        }
        if !cmd_src.is_null() {
            unsafe { (self.api.g_source_unref)(cmd_src) };
        }
    }
}

fn drop_unconsumed_cmd(api: SoupApi, cmd: SoupCmd) {
    if let SoupCmd::Start { cancellable, .. } = cmd {
        if !cancellable.0.is_null() {
            unsafe { (api.g_object_unref)(cancellable.0) };
        }
    }
}

/// Worker-thread-exclusive table of live hops (borrow-checked via `RefCell`).
pub(super) struct WorkerState {
    pub(super) ctx: *mut c_void,
    sweep_src: *mut c_void,
    sweep_next_us: i64,
    draining: bool,
    pub(super) inflight: BTreeMap<u64, InFlight>,
}

impl WorkerState {
    pub(super) fn get_gen_mut(&mut self, id: u64, gen: u64) -> Option<&mut InFlight> {
        self.inflight.get_mut(&id).filter(|e| e.gen == gen)
    }

    pub(super) fn remove_gen(&mut self, id: u64, gen: u64) -> Option<InFlight> {
        if self.inflight.get(&id).is_some_and(|e| e.gen == gen) {
            self.inflight.remove(&id)
        } else {
            None
        }
    }

    fn arm_sweep(&mut self, api: SoupApi, deadline_us: i64) {
        if !self.sweep_src.is_null() && deadline_us < self.sweep_next_us {
            self.sweep_next_us = deadline_us;
            unsafe { (api.g_source_set_ready_time)(self.sweep_src, deadline_us) };
        }
    }

    pub(super) fn set_deadline(&mut self, api: SoupApi, id: u64, gen: u64, ms: u64) {
        let now = unsafe { (api.g_get_monotonic_time)() };
        let us = ms.min((i64::MAX / 2000) as u64) as i64 * 1_000;
        let deadline = now.saturating_add(us.max(1_000));
        if let Some(entry) = self.get_gen_mut(id, gen) {
            entry.deadline_us = deadline;
            self.arm_sweep(api, deadline);
        }
    }

    pub(super) fn reset_idle(&mut self, api: SoupApi, id: u64, gen: u64) {
        let ms = self.get_gen_mut(id, gen).and_then(|e| e.idle_ms);
        if let Some(ms) = ms {
            self.set_deadline(api, id, gen, ms);
        }
    }

    fn clear_all(&mut self, shared: &Arc<Shared>) {
        let entries = std::mem::take(&mut self.inflight);
        for (_, mut item) in entries {
            item.cleanup(shared);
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
    #[cfg(test)]
    {
        open_with_test_disk_delay(ca_pem, idle_ms, Duration::ZERO)
    }
    #[cfg(not(test))]
    {
        open_with_options_inner(ca_pem, idle_ms)
    }
}

#[cfg(test)]
pub(super) fn open_with_test_disk_delay(
    ca_pem: Option<&Path>,
    idle_ms: u64,
    test_disk_delay: Duration,
) -> Result<Arc<SoupClient>, String> {
    open_with_options_inner(ca_pem, idle_ms, test_disk_delay)
}

fn open_with_options_inner(
    ca_pem: Option<&Path>,
    idle_ms: u64,
    #[cfg(test)] test_disk_delay: Duration,
) -> Result<Arc<SoupClient>, String> {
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

            let worker_state = Box::new(RefCell::new(WorkerState {
                ctx,
                sweep_src: ptr::null_mut(),
                sweep_next_us: i64::MAX,
                draining: false,
                inflight: BTreeMap::new(),
            }));
            let worker_ptr: *const RefCell<WorkerState> = &*worker_state;

            let shared = Arc::new(Shared {
                api,
                session: SendPtr(session),
                main_loop: SendPtr(main_loop),
                worker: SendPtr(worker_ptr.cast_mut().cast()),
                idle_ms,
                next_gen: AtomicU64::new(1),
                active: Mutex::new(ActiveMap {
                    closed: false,
                    handles: BTreeMap::new(),
                }),
                queue: Mutex::new(SharedQueue {
                    loop_alive: true,
                    cmd_src: ptr::null_mut(),
                    cmds: VecDeque::new(),
                }),
                disk: DiskWorker::new(
                    #[cfg(test)]
                    test_disk_delay,
                ),
            });

            let cmd_src = create_ready_source(
                api,
                on_cmd_ready,
                Box::into_raw(Box::new(Arc::downgrade(&shared))).cast(),
                Some(destroy_box::<Weak<Shared>>),
            );
            let cmd_src_owned = unsafe { (api.g_source_ref)(cmd_src) };
            let sweep_src = create_ready_source(
                api,
                on_sweep_timer,
                Box::into_raw(Box::new(Arc::downgrade(&shared))).cast(),
                Some(destroy_box::<Weak<Shared>>),
            );
            unsafe {
                (api.g_source_attach)(cmd_src, ctx);
                (api.g_source_unref)(cmd_src);
                (api.g_source_attach)(sweep_src, ctx);
            }
            shared
                .queue
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cmd_src = cmd_src_owned;
            worker_state.borrow_mut().sweep_src = sweep_src;

            let shared_worker = shared.clone();
            if ready_tx.send(Ok(shared)).is_err() {
                shutdown_worker_loop(&shared_worker, &worker_state, ctx, session, main_loop);
                return;
            }
            unsafe { (api.g_main_loop_run)(main_loop) };
            shutdown_worker_loop(&shared_worker, &worker_state, ctx, session, main_loop);
            drop(shared_worker);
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

fn shutdown_worker_loop(
    shared: &Arc<Shared>,
    worker_state: &RefCell<WorkerState>,
    ctx: *mut c_void,
    session: *mut c_void,
    main_loop: *mut c_void,
) {
    let api = shared.api;
    {
        let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.loop_alive = false;
        if !q.cmd_src.is_null() {
            unsafe { (api.g_source_destroy)(q.cmd_src) };
        }
        for cmd in q.cmds.drain(..) {
            drop_unconsumed_cmd(api, cmd);
        }
    }
    {
        let mut w = worker_state.borrow_mut();
        if !w.sweep_src.is_null() {
            unsafe {
                (api.g_source_destroy)(w.sweep_src);
                (api.g_source_unref)(w.sweep_src);
            }
            w.sweep_src = ptr::null_mut();
            w.sweep_next_us = i64::MAX;
        }
    }
    unsafe {
        (api.soup_session_abort)(session);
        while (api.g_main_context_iteration)(ctx, 0) != 0 {}
        worker_state.borrow_mut().clear_all(shared);
        (api.g_object_unref)(session);
        while (api.g_main_context_iteration)(ctx, 0) != 0 {}
        worker_state.borrow_mut().clear_all(shared);
        (api.g_main_loop_unref)(main_loop);
        (api.g_main_context_pop_thread_default)(ctx);
        (api.g_main_context_unref)(ctx);
    }
}

#[cfg(test)]
impl SoupClient {
    pub(super) fn force_timed_out_for_test(&self, id: u64) {
        self.shared.enqueue_cmd(SoupCmd::ForceTimedOut(id));
    }
}

impl AsyncHttpClient for SoupClient {
    fn start(&self, id: u64, req: HopRequest, on_event: OnHopEvent) {
        let api = self.shared.api;
        let cancellable = unsafe { (api.g_cancellable_new)() };
        if cancellable.is_null() {
            let closed = self
                .shared
                .active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .closed;
            if !closed {
                on_event(HopEvent::Failed(HopError::new(
                    NetErrorKind::Other,
                    "g_cancellable_new failed",
                )));
            }
            return;
        }
        let gen = self.shared.next_gen.fetch_add(1, Ordering::Relaxed);
        let prev = {
            let mut active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            if active.closed {
                drop(active);
                unsafe { (api.g_object_unref)(cancellable) };
                return;
            }
            let map_ref = unsafe { (api.g_object_ref)(cancellable) };
            active
                .handles
                .insert(id, (gen, Cancellable { raw: map_ref, api }))
        };
        if let Some((old_gen, old)) = prev {
            old.cancel();
            self.shared
                .enqueue_cmd(SoupCmd::Cancel { id, gen: old_gen });
        }
        self.shared.enqueue_cmd(SoupCmd::Start {
            id,
            gen,
            req,
            on_event,
            cancellable: SendPtr(cancellable),
        });
    }

    fn read_next(&self, id: u64) {
        if let Some(gen) = self.shared.current_gen(id) {
            self.shared.enqueue_cmd(SoupCmd::ReadNext { id, gen });
        }
    }

    fn push_body(&self, id: u64, bytes: Vec<u8>, eof: bool) {
        if let Some(gen) = self.shared.current_gen(id) {
            self.shared.enqueue_cmd(SoupCmd::PushBody {
                id,
                gen,
                bytes,
                eof,
            });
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
        if let Some((gen, cancel)) = removed {
            cancel.cancel();
            self.shared.enqueue_cmd(SoupCmd::Cancel { id, gen });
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
        for (_, (_, cancel)) in pending {
            cancel.cancel();
        }
        self.shared.enqueue_cmd(SoupCmd::Quit);
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
        self.shared.disk.shutdown();
    }
}

unsafe extern "C" fn destroy_box<T>(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<T>()) });
    }
}

unsafe extern "C" fn destroy_closure<T>(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<T>()) });
    }
}

pub(super) struct CbCtx {
    pub(super) shared: Weak<Shared>,
    pub(super) id: u64,
    pub(super) gen: u64,
}

impl CbCtx {
    pub(super) fn into_raw(shared: &Arc<Shared>, id: u64, gen: u64) -> *mut c_void {
        Box::into_raw(Box::new(Self {
            shared: Arc::downgrade(shared),
            id,
            gen,
        }))
        .cast()
    }
}

/// Owns the async read buffer until `on_read_done` executes so cancel/drop cannot UAF (#10).
pub(super) struct ReadCbCtx {
    pub(super) shared: Weak<Shared>,
    pub(super) id: u64,
    pub(super) gen: u64,
    pub(super) buf: Vec<u8>,
}

pub(super) fn worker_cell(shared: &Shared) -> &RefCell<WorkerState> {
    unsafe { &*shared.worker.0.cast::<RefCell<WorkerState>>() }
}

/// Drains `SharedQueue` strictly in FIFO order on the `exact-soup-http` thread, refusing nested
/// re-entry so inline callbacks never reorder queued commands (#4, #6, #13).
pub(super) fn drain_cmd_queue(shared: &Arc<Shared>) -> bool {
    {
        let mut w = worker_cell(shared).borrow_mut();
        if w.draining {
            return true;
        }
        w.draining = true;
    }
    let mut keep_source = true;
    let batch: Vec<SoupCmd> = {
        let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        if !q.loop_alive {
            worker_cell(shared).borrow_mut().draining = false;
            return false;
        }
        unsafe { (shared.api.g_source_set_ready_time)(q.cmd_src, -1) };
        q.cmds.drain(..).collect()
    };
    for cmd in batch {
        match cmd {
            SoupCmd::Quit => {
                {
                    let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
                    q.loop_alive = false;
                    if !q.cmd_src.is_null() {
                        unsafe { (shared.api.g_source_destroy)(q.cmd_src) };
                    }
                }
                unsafe {
                    (shared.api.soup_session_abort)(shared.session.0);
                    (shared.api.g_main_loop_quit)(shared.main_loop.0);
                }
                keep_source = false;
                break;
            }
            SoupCmd::Start {
                id,
                gen,
                req,
                on_event,
                cancellable,
            } => handle_start(shared, id, gen, req, on_event, cancellable.0),
            SoupCmd::ReadNext { id, gen } => handle_read_next(shared, id, gen),
            SoupCmd::ReadContinue { id, gen } => begin_read_outside_borrow(shared, id, gen),
            SoupCmd::PushBody {
                id,
                gen,
                bytes,
                eof,
            } => handle_push_body(shared, id, gen, bytes, eof),
            SoupCmd::UploadDrain { id, gen } => pump_upload_demand(shared, id, gen),
            SoupCmd::Cancel { id, gen } => handle_cancel(shared, id, gen),
            SoupCmd::DiskDone { id, gen, res } => handle_disk_done(shared, id, gen, res),
            #[cfg(test)]
            SoupCmd::ForceTimedOut(id) => {
                if let Some(entry) = worker_cell(shared).borrow_mut().inflight.get_mut(&id) {
                    entry.timed_out = true;
                }
            }
        }
    }
    worker_cell(shared).borrow_mut().draining = false;
    keep_source
}

unsafe extern "C" fn on_cmd_ready(data: *mut c_void) -> c_int {
    let weak = unsafe { &*data.cast::<Weak<Shared>>() };
    let Some(shared) = weak.upgrade() else {
        return 0;
    };
    c_int::from(drain_cmd_queue(&shared))
}

pub(super) struct InFlight {
    pub(super) id: u64,
    pub(super) gen: u64,
    pub(super) on_event: OnHopEvent,
    pub(super) head: bool,
    pub(super) writes: bool,
    pub(super) report_progress: bool,
    pub(super) msg: *mut c_void,
    pub(super) cancellable: *mut c_void,
    pub(super) stream: *mut c_void,
    pub(super) is_pollable: bool,
    pub(super) read_src: *mut c_void,
    signals: Vec<c_ulong>,
    pub(super) idle_ms: Option<u64>,
    pub(super) deadline_us: i64,
    pub(super) timed_out: bool,
    pub(super) restarted_write: bool,
    pub(super) send_started: bool,
    pub(super) disk_in_flight: bool,
    pub(super) expected_len: Option<u64>,
    pub(super) received_bytes: u64,
    pub(super) direct_upload_total: Option<u64>,
    pub(super) direct_upload_sent: u64,
    pub(super) direct_upload_prog_bytes: u64,
    pub(super) direct_upload_prog_at: Instant,
    pub(super) read_in_flight: bool,
    pub(super) in_drive_read: bool,
    pub(super) read_buf_target: usize,
    pub(super) read_buf: Option<Vec<u8>>,
    pub(super) dest: DestMode,
    pub(super) upload: Option<UploadState>,
}

impl InFlight {
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: u64,
        gen: u64,
        req: &HopRequest,
        on_event: OnHopEvent,
        msg: *mut c_void,
        cancellable: *mut c_void,
        idle_ms: Option<u64>,
        dest: DestMode,
        send_started: bool,
        disk_in_flight: bool,
        direct_upload_total: Option<u64>,
        upload: Option<UploadState>,
    ) -> Self {
        Self {
            id,
            gen,
            on_event,
            head: req.method.as_str() == "HEAD",
            writes: req.writes,
            report_progress: req.report_progress,
            msg,
            cancellable,
            stream: ptr::null_mut(),
            is_pollable: false,
            read_src: ptr::null_mut(),
            signals: Vec::with_capacity(4),
            idle_ms,
            deadline_us: i64::MAX,
            timed_out: false,
            restarted_write: false,
            send_started,
            disk_in_flight,
            expected_len: None,
            received_bytes: 0,
            direct_upload_total,
            direct_upload_sent: 0,
            direct_upload_prog_bytes: 0,
            direct_upload_prog_at: Instant::now(),
            read_in_flight: false,
            in_drive_read: false,
            read_buf_target: INITIAL_READ_BUF,
            read_buf: None,
            dest,
            upload,
        }
    }

    pub(super) fn disconnect_signals(&mut self, api: SoupApi) {
        if !self.msg.is_null() {
            for sig in self.signals.drain(..) {
                unsafe { (api.g_signal_handler_disconnect)(self.msg, sig) };
            }
        }
    }

    pub(super) fn disarm_read_src(&mut self, api: SoupApi) {
        if !self.read_src.is_null() {
            unsafe {
                (api.g_source_destroy)(self.read_src);
                (api.g_source_unref)(self.read_src);
            }
            self.read_src = ptr::null_mut();
        }
    }

    pub(super) fn cleanup(&mut self, shared: &Arc<Shared>) {
        let api = shared.api;
        self.deadline_us = i64::MAX;
        self.disarm_read_src(api);
        self.disconnect_signals(api);
        if let Some(mut up) = self.upload.take() {
            if let Some(file) = up.take_file() {
                shared.drop_file_off_loop(file);
            }
        }
        if let DestMode::File { staging, .. } = &mut self.dest {
            if let Some(sf) = staging.take() {
                shared.drop_staging_off_loop(sf);
            }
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

    pub(super) fn pause_idle(&mut self) {
        if self.idle_ms.is_some() {
            self.deadline_us = i64::MAX;
        }
    }

    pub(super) fn connect_signals(&mut self, shared: &Arc<Shared>) {
        let api = shared.api;
        unsafe {
            if self.writes {
                let sig = (api.g_signal_connect_data)(
                    self.msg,
                    c"restarted".as_ptr(),
                    on_restarted as *const c_void,
                    CbCtx::into_raw(shared, self.id, self.gen),
                    Some(destroy_closure::<CbCtx>),
                    0,
                );
                self.signals.push(sig);
            }
            if self.idle_ms.is_some()
                || (self.report_progress && self.direct_upload_total.is_some())
            {
                for (name, handler) in [
                    (c"wrote-headers", on_progress as *const c_void),
                    (c"got-headers", on_progress as *const c_void),
                    (c"wrote-body-data", on_wrote_body_data as *const c_void),
                ] {
                    let sig = (api.g_signal_connect_data)(
                        self.msg,
                        name.as_ptr(),
                        handler,
                        CbCtx::into_raw(shared, self.id, self.gen),
                        Some(destroy_closure::<CbCtx>),
                        0,
                    );
                    self.signals.push(sig);
                }
            }
        }
    }
}

fn deliver_early(shared: &Shared, id: u64, gen: u64, on_event: &OnHopEvent, err: HopError) {
    if shared.finish_remove(id, gen) {
        on_event(HopEvent::Failed(err));
    }
}

pub(super) fn finish_entry_outside_borrow(
    shared: &Arc<Shared>,
    mut entry: InFlight,
    event: Option<HopEvent>,
) {
    entry.cleanup(shared);
    let cb = entry.on_event.clone();
    let id = entry.id;
    let gen = entry.gen;
    drop(entry);
    if shared.finish_remove(id, gen) {
        if let Some(ev) = event {
            cb(ev);
        }
    }
}

pub(super) fn send_msg_outside_borrow(
    shared: &Arc<Shared>,
    id: u64,
    gen: u64,
    msg_ref: *mut c_void,
    cancel_ref: *mut c_void,
) {
    let api = shared.api;
    let send_ctx = CbCtx::into_raw(shared, id, gen);
    unsafe {
        (api.soup_session_send_async)(
            shared.session.0,
            msg_ref,
            G_PRIORITY_DEFAULT,
            cancel_ref,
            Some(on_send_done),
            send_ctx,
        );
        (api.g_object_unref)(msg_ref);
        (api.g_object_unref)(cancel_ref);
    }
}

fn handle_start(
    shared: &Arc<Shared>,
    id: u64,
    gen: u64,
    req: HopRequest,
    on_event: OnHopEvent,
    cancellable: *mut c_void,
) {
    let api = shared.api;
    if unsafe { (api.g_cancellable_is_cancelled)(cancellable) } != 0 || !shared.is_live(id, gen) {
        unsafe { (api.g_object_unref)(cancellable) };
        return;
    }
    let (Ok(method_c), Ok(url_c)) = (
        CString::new(req.method.as_str()),
        CString::new(req.url.as_str()),
    ) else {
        unsafe { (api.g_object_unref)(cancellable) };
        deliver_early(
            shared,
            id,
            gen,
            &on_event,
            HopError::new(NetErrorKind::InvalidInput, "invalid HTTP method or URL"),
        );
        return;
    };
    let msg = unsafe { (api.soup_message_new)(method_c.as_ptr(), url_c.as_ptr()) };
    if msg.is_null() {
        unsafe { (api.g_object_unref)(cancellable) };
        deliver_early(
            shared,
            id,
            gen,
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
                gen,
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

    let (idle_ms, initial_timer_ms) = match req.timeout {
        HopTimeout::Idle => (Some(shared.idle_ms), Some(shared.idle_ms)),
        HopTimeout::None => (None, None),
        HopTimeout::LimitMs(ms) => (None, Some(ms)),
    };
    let dest = match &req.dest {
        HopDest::Stream => DestMode::Stream {
            credits: 1,
            pending_eof_chunk: None,
        },
        HopDest::File { path } => DestMode::File {
            path: path.clone(),
            staging: None,
            written: 0,
            last_prog_bytes: 0,
            last_prog_at: Instant::now(),
        },
    };

    if let HopBody::File {
        ref path,
        start,
        length,
    } = req.body
    {
        let path = path.clone();
        let inflight = InFlight::new(
            id,
            gen,
            &req,
            on_event,
            msg,
            cancellable,
            idle_ms,
            dest,
            false,
            true,
            None,
            None,
        );
        {
            let mut w = worker_cell(shared).borrow_mut();
            if let Some(mut old) = w.inflight.insert(id, inflight) {
                old.cleanup(shared);
            }
            if let Some(ms) = initial_timer_ms {
                w.set_deadline(api, id, gen, ms);
            }
        }
        if shared
            .submit_disk(DiskJob::OpenUpload {
                id,
                gen,
                path,
                start,
                length,
            })
            .is_err()
        {
            if let Some(e) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
                finish_entry_outside_borrow(
                    shared,
                    e,
                    Some(HopEvent::Failed(HopError::new(
                        NetErrorKind::Other,
                        "cannot start HTTP disk worker",
                    ))),
                );
            }
        }
        return;
    }

    let on_drain = shared.make_upload_drain_notifier(id, gen);
    let prepared = match attach_nonfile_body(api, msg, &req, on_drain) {
        Ok(p) => p,
        Err(err) => {
            unsafe {
                (api.g_object_unref)(msg);
                (api.g_object_unref)(cancellable);
            }
            deliver_early(shared, id, gen, &on_event, err);
            return;
        }
    };
    let initial_body_want = prepared.initial_body_want;
    let mut inflight = InFlight::new(
        id,
        gen,
        &req,
        on_event.clone(),
        msg,
        cancellable,
        idle_ms,
        dest,
        true,
        false,
        prepared.direct_upload_total,
        prepared.upload,
    );
    inflight.connect_signals(shared);

    let (msg_ref, cancel_ref) = unsafe {
        (
            (api.g_object_ref)(inflight.msg),
            (api.g_object_ref)(inflight.cancellable),
        )
    };
    {
        let mut w = worker_cell(shared).borrow_mut();
        if let Some(mut old) = w.inflight.insert(id, inflight) {
            old.cleanup(shared);
        }
        if let Some(ms) = initial_timer_ms {
            w.set_deadline(api, id, gen, ms);
        }
    }

    send_msg_outside_borrow(shared, id, gen, msg_ref, cancel_ref);

    if initial_body_want && shared.is_live(id, gen) {
        on_event(HopEvent::BodyWant {
            max_bytes: UPLOAD_CHUNK_BYTES,
        });
    }
}

fn handle_read_next(shared: &Arc<Shared>, id: u64, gen: u64) {
    let api = shared.api;
    let should_read = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        if let DestMode::Stream { credits, .. } = &mut entry.dest {
            let was_zero = *credits == 0;
            *credits = credits.saturating_add(1);
            if was_zero {
                w.reset_idle(api, id, gen);
            }
            let entry = w.get_gen_mut(id, gen).unwrap();
            !entry.read_in_flight && !entry.stream.is_null()
        } else {
            false
        }
    };
    if should_read {
        begin_read_outside_borrow(shared, id, gen);
    }
}

fn handle_push_body(shared: &Arc<Shared>, id: u64, gen: u64, bytes: Vec<u8>, eof: bool) {
    {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        if let Some(UploadState::Stream {
            mem,
            pending_wants,
            credit_outstanding,
            eof: stream_eof,
        }) = entry.upload.as_mut()
        {
            let consumed = pending_wants.pop_front().unwrap_or(bytes.len());
            *credit_outstanding = credit_outstanding.saturating_sub(consumed);
            if eof {
                *stream_eof = true;
            }
            mem.push_chunk(bytes, eof);
            w.reset_idle(shared.api, id, gen);
        }
    }
    pump_upload_demand(shared, id, gen);
}

fn handle_cancel(shared: &Arc<Shared>, id: u64, gen: u64) {
    let removed = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(mut entry) = w.remove_gen(id, gen) else {
            return;
        };
        // Mark any zero-pipe upload stream cancelled so libsoup receives G_IO_ERROR_CANCELLED
        // rather than a clean `0` EOF (#9a).
        if let Some(up) = entry.upload.as_mut() {
            if let Some(file) = up.cancel() {
                shared.drop_file_off_loop(file);
            }
        }
        entry
    };
    let mut entry = removed;
    entry.cleanup(shared);
}

/// Refills either `HopBody::Stream` (`BodyWant`) or `HopBody::File` (`DiskJob::ReadUpload`) and
/// emits any pending upload progress outside `RefCell<WorkerState>`.
pub(super) fn pump_upload_demand(shared: &Arc<Shared>, id: u64, gen: u64) {
    let (cb, events, disk_read) = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        let cb = entry.on_event.clone();
        let Some(up) = entry.upload.as_mut() else {
            return;
        };
        let (queued_bytes, sent_bytes, done, active, prog) = up.mem().take_status();
        let mut events = Vec::new();
        if let Some(p) = prog {
            events.push(p);
        }
        let mut disk_read = None;
        if !done {
            match up {
                UploadState::Stream {
                    pending_wants,
                    credit_outstanding,
                    eof,
                    ..
                } => {
                    if !*eof && pending_wants.len() < 2 {
                        let inflight = queued_bytes.saturating_add(*credit_outstanding);
                        // Do not pull a second chunk before libsoup has read from the stream (#17).
                        let allow = if sent_bytes == 0 {
                            inflight == 0
                        } else {
                            inflight <= UPLOAD_CHUNK_BYTES
                        };
                        if allow {
                            let grant = UPLOAD_WINDOW_BYTES
                                .saturating_sub(inflight)
                                .min(UPLOAD_CHUNK_BYTES);
                            if grant > 0 {
                                *credit_outstanding = credit_outstanding.saturating_add(grant);
                                pending_wants.push_back(grant);
                                events.push(HopEvent::BodyWant { max_bytes: grant });
                            }
                        }
                    }
                }
                UploadState::FileRange {
                    file,
                    disk_read_in_flight,
                    remaining,
                    buf,
                    ..
                } => {
                    if !*disk_read_in_flight && *remaining > 0 && queued_bytes <= UPLOAD_CHUNK_BYTES
                    {
                        if let Some(f) = file.take() {
                            let mut read_buf = std::mem::take(buf);
                            read_buf.resize(FILE_UPLOAD_CHUNK_BYTES, 0);
                            *disk_read_in_flight = true;
                            disk_read = Some((f, *remaining, read_buf));
                        }
                    }
                }
            }
        }
        if active {
            w.reset_idle(shared.api, id, gen);
        }
        (cb, events, disk_read)
    };

    if let Some((file, remaining, buf)) = disk_read {
        if shared
            .submit_disk(DiskJob::ReadUpload {
                id,
                gen,
                file,
                remaining,
                buf,
            })
            .is_err()
        {
            if let Some(entry) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
                finish_entry_outside_borrow(
                    shared,
                    entry,
                    Some(HopEvent::Failed(HopError::new(
                        NetErrorKind::Other,
                        "HTTP disk worker stopped",
                    ))),
                );
            }
            return;
        }
    }
    for ev in events {
        if shared.is_live(id, gen) {
            cb(ev);
        }
    }
}

unsafe extern "C" fn on_restarted(_msg: *mut c_void, user_data: *mut c_void) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    let cancel_ref = {
        let mut w = worker_cell(&shared).borrow_mut();
        w.get_gen_mut(cb.id, cb.gen).map(|entry| {
            entry.restarted_write = true;
            unsafe { (shared.api.g_object_ref)(entry.cancellable) }
        })
    };
    if let Some(cr) = cancel_ref {
        unsafe {
            (shared.api.g_cancellable_cancel)(cr);
            (shared.api.g_object_unref)(cr);
        }
    }
}

unsafe extern "C" fn on_progress(_msg: *mut c_void, user_data: *mut c_void) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    worker_cell(&shared)
        .borrow_mut()
        .reset_idle(shared.api, cb.id, cb.gen);
}

unsafe extern "C" fn on_wrote_body_data(
    _msg: *mut c_void,
    chunk_size: u32,
    user_data: *mut c_void,
) {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    let prog = {
        let mut w = worker_cell(&shared).borrow_mut();
        w.reset_idle(shared.api, cb.id, cb.gen);
        let Some(entry) = w.get_gen_mut(cb.id, cb.gen) else {
            return;
        };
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
                    Some((entry.on_event.clone(), entry.direct_upload_sent, total))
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
    if let Some((on_event, done, total)) = prog {
        if shared.is_live(cb.id, cb.gen) {
            on_event(HopEvent::Progress {
                upload: true,
                bytes_done: done,
                bytes_total: Some(total),
            });
        }
    }
}

unsafe extern "C" fn on_sweep_timer(data: *mut c_void) -> c_int {
    let weak = unsafe { &*data.cast::<Weak<Shared>>() };
    let Some(shared) = weak.upgrade() else {
        return 0;
    };
    let api = shared.api;
    let now = unsafe { (api.g_get_monotonic_time)() };
    let (to_cancel, paused_finished) = {
        let mut w = worker_cell(&shared).borrow_mut();
        let mut to_cancel: Vec<*mut c_void> = Vec::new();
        let mut paused_ids: Vec<(u64, u64)> = Vec::new();
        let mut next_min = i64::MAX;
        for (&id, entry) in w.inflight.iter_mut() {
            if entry.deadline_us <= now {
                entry.timed_out = true;
                entry.deadline_us = i64::MAX;
                if let Some(up) = entry.upload.as_mut() {
                    if let Some(file) = up.cancel() {
                        shared.drop_file_off_loop(file);
                    }
                }
                to_cancel.push(unsafe { (api.g_object_ref)(entry.cancellable) });
                if !entry.read_in_flight
                    && entry.read_src.is_null()
                    && (!entry.send_started || !entry.stream.is_null())
                {
                    paused_ids.push((id, entry.gen));
                }
            } else if entry.deadline_us < next_min {
                next_min = entry.deadline_us;
            }
        }
        let mut paused_finished = Vec::with_capacity(paused_ids.len());
        for (id, gen) in paused_ids {
            if let Some(e) = w.remove_gen(id, gen) {
                paused_finished.push(e);
            }
        }
        w.sweep_next_us = next_min;
        if !w.sweep_src.is_null() {
            let rt = if next_min == i64::MAX { -1 } else { next_min };
            unsafe { (api.g_source_set_ready_time)(w.sweep_src, rt) };
        }
        (to_cancel, paused_finished)
    };

    for cr in to_cancel {
        unsafe {
            (api.g_cancellable_cancel)(cr);
            (api.g_object_unref)(cr);
        }
    }
    for entry in paused_finished {
        finish_entry_outside_borrow(
            &shared,
            entry,
            Some(HopEvent::Failed(HopError::new(
                NetErrorKind::Timeout,
                "The request timed out.",
            ))),
        );
    }
    1
}
