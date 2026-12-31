//! Zero-pipe userspace `GInputStream` + `GPollableInputStream` subclass for Linux `libsoup-3.0`
//! streaming and byte-range file uploads (LLP 1279 step 5d).
//!
//! Feeds `libsoup-3.0` directly from userspace buffers or an open `File` without a kernel `pipe2`
//! hop or `write()`/`read()` copy loop. Registers one immutable GType per process (`OnceLock`, P12)
//! using runtime `g_type_query` sizes and offsets so no GLib struct layout is hardcoded.

use super::soup_ffi::*;
use super::soup_upload::{
    PROGRESS_MIN_BYTES, PROGRESS_MIN_INTERVAL, UPLOAD_CHUNK_BYTES, UPLOAD_WINDOW_BYTES,
};
use exact_service_http::{HopError, HopEvent, NetErrorKind, OnHopEvent};
use std::{
    collections::VecDeque,
    ffi::{c_int, c_void},
    fs::File,
    io::Read,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Instant,
};

/// Stack-allocated batch of pending upload events (zero heap allocation per 256 KiB refill).
#[derive(Clone, Copy, Default)]
pub(super) struct UploadBatch {
    pub(super) progress: Option<(u64, Option<u64>)>,
    pub(super) body_want: Option<usize>,
}

impl UploadBatch {
    pub(super) fn is_empty(&self) -> bool {
        self.progress.is_none() && self.body_want.is_none()
    }

    pub(super) fn deliver(self, live: &AtomicBool, cb: &OnHopEvent) {
        if let Some((bytes_done, bytes_total)) = self.progress {
            if live.load(Ordering::Acquire) {
                cb(HopEvent::Progress {
                    upload: true,
                    bytes_done,
                    bytes_total,
                });
            }
        }
        if let Some(max_bytes) = self.body_want {
            if live.load(Ordering::Acquire) {
                cb(HopEvent::BodyWant { max_bytes });
            }
        }
    }
}

struct StreamTypeInfo {
    gtype: usize,
    state_off: usize,
}

static MEM_STREAM_TYPE: OnceLock<StreamTypeInfo> = OnceLock::new();
static OBJ_CLASS_SIZE: OnceLock<usize> = OnceLock::new();

type ReadFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *mut *mut GError) -> isize;
type CloseFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int;

enum MemMode {
    Stream {
        pending: VecDeque<Vec<u8>>,
        front_off: usize,
        queued_bytes: usize,
        pending_wants: VecDeque<usize>,
        credit_outstanding: usize,
        eof: bool,
        total_bytes: Option<u64>,
    },
    FileRange {
        file: File,
        remaining: u64,
        total_bytes: u64,
    },
}

struct MemInner {
    api: SoupApi,
    mode: MemMode,
    report_progress: bool,
    sent_bytes: u64,
    last_prog_bytes: u64,
    last_prog_at: Instant,
    closed: bool,
    had_activity: bool,
    waiters: Vec<*mut c_void>,
    events: UploadBatch,
    fail_err: Option<HopError>,
    on_notify: Arc<dyn Fn() + Send + Sync>,
}

/// Shared upload stream queue owned by both `InFlight` and the `ExactSoupMemInputStream` GObject.
pub(super) struct MemUploadStream {
    readable: AtomicBool,
    inner: Mutex<MemInner>,
}

// SAFETY: `waiters` (`GSource*`) are only mutated and touched on the single worker thread.
unsafe impl Send for MemUploadStream {}
unsafe impl Sync for MemUploadStream {}

impl MemUploadStream {
    pub(super) fn new_stream(
        api: SoupApi,
        total_bytes: Option<u64>,
        report_progress: bool,
        on_notify: Arc<dyn Fn() + Send + Sync>,
    ) -> Arc<Self> {
        let mut pending_wants = VecDeque::new();
        pending_wants.push_back(UPLOAD_CHUNK_BYTES);
        Arc::new(Self {
            readable: AtomicBool::new(false),
            inner: Mutex::new(MemInner {
                api,
                mode: MemMode::Stream {
                    pending: VecDeque::new(),
                    front_off: 0,
                    queued_bytes: 0,
                    pending_wants,
                    credit_outstanding: UPLOAD_CHUNK_BYTES,
                    eof: false,
                    total_bytes,
                },
                report_progress,
                sent_bytes: 0,
                last_prog_bytes: 0,
                last_prog_at: Instant::now(),
                closed: false,
                had_activity: false,
                waiters: Vec::new(),
                events: UploadBatch::default(),
                fail_err: None,
                on_notify,
            }),
        })
    }

    pub(super) fn new_file_range(
        api: SoupApi,
        file: File,
        total_bytes: u64,
        report_progress: bool,
        on_notify: Arc<dyn Fn() + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            readable: AtomicBool::new(true),
            inner: Mutex::new(MemInner {
                api,
                mode: MemMode::FileRange {
                    file,
                    remaining: total_bytes,
                    total_bytes,
                },
                report_progress,
                sent_bytes: 0,
                last_prog_bytes: 0,
                last_prog_at: Instant::now(),
                closed: false,
                had_activity: false,
                waiters: Vec::new(),
                events: UploadBatch::default(),
                fail_err: None,
                on_notify,
            }),
        })
    }

    /// Creates a new `ExactSoupMemInputStream` `GInputStream*` backed by `self`.
    pub(super) fn into_gstream(self: &Arc<Self>, api: SoupApi) -> *mut c_void {
        let info = ensure_type(api);
        unsafe {
            let obj = (api.g_object_new)(info.gtype, ptr::null());
            let raw = Box::into_raw(Box::new(self.clone())).cast::<c_void>();
            *obj.cast::<u8>().add(info.state_off).cast::<*mut c_void>() = raw;
            (api.g_object_set_data_full)(
                obj,
                c"exact-mem-stream".as_ptr(),
                raw,
                Some(destroy_stream_box),
            );
            obj
        }
    }

    /// Appends caller body bytes or EOF, wakes any waiting `GPollableSource` on `false -> true`
    /// readability transitions, and returns any immediate `BodyWant` without heap allocation.
    pub(super) fn push_body(&self, bytes: Vec<u8>, eof: bool) -> UploadBatch {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let api = inner.api;
        let was_readable = self.readable.load(Ordering::Relaxed);
        if let MemMode::Stream {
            pending,
            queued_bytes,
            pending_wants,
            credit_outstanding,
            eof: stream_eof,
            ..
        } = &mut inner.mode
        {
            let consumed = pending_wants.pop_front().unwrap_or(bytes.len());
            *credit_outstanding = credit_outstanding.saturating_sub(consumed);
            if !bytes.is_empty() {
                *queued_bytes = queued_bytes.saturating_add(bytes.len());
                pending.push_back(bytes);
            }
            if eof {
                *stream_eof = true;
            }
        }
        let now_readable = inner.is_readable();
        self.readable.store(now_readable, Ordering::Release);
        inner.maybe_queue_want();
        if !was_readable && now_readable && !inner.waiters.is_empty() {
            inner.wake_waiters(api);
        }
        std::mem::take(&mut inner.events)
    }

    /// Drains queued upload events (`BodyWant` / `Progress`), fatal read error, and activity flag.
    pub(super) fn take_updates(&self) -> (UploadBatch, Option<HopError>, bool) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let events = std::mem::take(&mut inner.events);
        let err = inner.fail_err.take();
        let active = inner.had_activity;
        inner.had_activity = false;
        (events, err, active)
    }

    pub(super) fn take_activity(&self) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let active = inner.had_activity;
        inner.had_activity = false;
        active
    }

    pub(super) fn mark_closed(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let api = inner.api;
        inner.closed = true;
        self.readable.store(true, Ordering::Release);
        inner.wake_waiters(api);
    }
}

impl MemInner {
    fn is_readable(&self) -> bool {
        if self.closed || self.fail_err.is_some() {
            return true;
        }
        match &self.mode {
            MemMode::Stream {
                queued_bytes, eof, ..
            } => *queued_bytes > 0 || *eof,
            MemMode::FileRange { .. } => true,
        }
    }

    fn wake_waiters(&self, api: SoupApi) {
        for &src in &self.waiters {
            unsafe { (api.g_source_set_ready_time)(src, 0) };
        }
    }

    fn disarm_waiters(&self, api: SoupApi) {
        for &src in &self.waiters {
            unsafe { (api.g_source_set_ready_time)(src, -1) };
        }
    }

    /// Keeps at most one `BodyWant` in flight at a time while refilling whenever the queued +
    /// outstanding buffer drops below `UPLOAD_WINDOW_BYTES`, so synchronous callbacks fill the
    /// full 1 MiB window and libsoup never hits `WOULD_BLOCK` mid-upload.
    fn maybe_queue_want(&mut self) -> bool {
        let MemMode::Stream {
            pending,
            queued_bytes,
            pending_wants,
            credit_outstanding,
            eof,
            ..
        } = &mut self.mode
        else {
            return false;
        };
        if self.closed || *eof || pending.len() >= 8 || !pending_wants.is_empty() {
            return false;
        }
        let inflight = queued_bytes.saturating_add(*credit_outstanding);
        if inflight <= UPLOAD_WINDOW_BYTES.saturating_sub(UPLOAD_CHUNK_BYTES) {
            let grant = UPLOAD_WINDOW_BYTES
                .saturating_sub(inflight)
                .min(UPLOAD_CHUNK_BYTES);
            if grant > 0 {
                *credit_outstanding = credit_outstanding.saturating_add(grant);
                pending_wants.push_back(grant);
                self.events.body_want = Some(grant);
                return true;
            }
        }
        false
    }

    fn maybe_queue_progress(&mut self, force: bool, total: Option<u64>) -> bool {
        if !self.report_progress {
            return false;
        }
        if force
            || self.sent_bytes.saturating_sub(self.last_prog_bytes) >= PROGRESS_MIN_BYTES
            || self.last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL
        {
            if force && self.sent_bytes == self.last_prog_bytes && self.sent_bytes > 0 {
                return false;
            }
            self.last_prog_bytes = self.sent_bytes;
            self.last_prog_at = Instant::now();
            self.events.progress = Some((self.sent_bytes, total));
            return true;
        }
        false
    }
}

fn ensure_type(api: SoupApi) -> &'static StreamTypeInfo {
    MEM_STREAM_TYPE.get_or_init(|| unsafe {
        let mut obj_q = GTypeQuery {
            type_id: 0,
            type_name: ptr::null(),
            class_size: 0,
            instance_size: 0,
        };
        (api.g_type_query)((api.g_object_get_type)(), &mut obj_q);
        let _ = OBJ_CLASS_SIZE.set(obj_q.class_size as usize);

        let parent = (api.g_input_stream_get_type)();
        let mut in_q = GTypeQuery {
            type_id: 0,
            type_name: ptr::null(),
            class_size: 0,
            instance_size: 0,
        };
        (api.g_type_query)(parent, &mut in_q);
        let ptr_align = std::mem::align_of::<*mut c_void>();
        let state_off = (in_q.instance_size as usize + ptr_align - 1) & !(ptr_align - 1);
        let inst_size = (state_off + std::mem::size_of::<*mut c_void>()) as u32;

        let gtype = (api.g_type_register_static_simple)(
            parent,
            c"ExactSoupMemInputStream".as_ptr(),
            in_q.class_size,
            Some(stream_class_init),
            inst_size,
            None,
            0,
        );
        let iface_info = GInterfaceInfo {
            interface_init: Some(pollable_iface_init),
            interface_finalize: None,
            interface_data: ptr::null_mut(),
        };
        (api.g_type_add_interface_static)(gtype, api.pollable_input_type, &iface_info);
        StreamTypeInfo { gtype, state_off }
    })
}

unsafe fn state_ref<'a>(stream: *mut c_void) -> Option<&'a Arc<MemUploadStream>> {
    let info = MEM_STREAM_TYPE.get()?;
    let raw = unsafe {
        *stream
            .cast::<u8>()
            .add(info.state_off)
            .cast::<*mut c_void>()
    };
    if raw.is_null() {
        return None;
    }
    Some(unsafe { &*raw.cast::<Arc<MemUploadStream>>() })
}

unsafe extern "C" fn destroy_stream_box(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<Arc<MemUploadStream>>()) });
    }
}

unsafe extern "C" fn stream_class_init(klass: *mut c_void, _data: *mut c_void) {
    let Some(&obj_class_size) = OBJ_CLASS_SIZE.get() else {
        return;
    };
    unsafe {
        let base = klass.cast::<u8>().add(obj_class_size);
        let read_slot = base.cast::<Option<ReadFn>>();
        *read_slot = Some(stream_read_fn);
        // `GInputStreamClass` layout after `GObjectClass`: `read_fn`, `skip`, `close_fn`.
        let close_slot = read_slot.add(2).cast::<Option<CloseFn>>();
        *close_slot = Some(stream_close_fn);
    }
}

unsafe extern "C" fn pollable_iface_init(iface: *mut c_void, _data: *mut c_void) {
    let p = unsafe { &mut *iface.cast::<GPollableInputStreamInterface>() };
    p.can_poll = Some(pollable_can_poll);
    p.is_readable = Some(pollable_is_readable);
    p.create_source = Some(pollable_create_source);
    p.read_nonblocking = Some(pollable_read_nonblocking);
}

unsafe extern "C" fn pollable_can_poll(_stream: *mut c_void) -> c_int {
    1
}

unsafe extern "C" fn pollable_is_readable(stream: *mut c_void) -> c_int {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return 1;
    };
    c_int::from(state.readable.load(Ordering::Acquire))
}

struct WaiterRef {
    state: Arc<MemUploadStream>,
    child: *mut c_void,
}

unsafe extern "C" fn noop_waiter_cb(_data: *mut c_void) -> c_int {
    1
}

unsafe extern "C" fn destroy_waiter(data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let w = unsafe { Box::from_raw(data.cast::<WaiterRef>()) };
    let mut inner = w.state.inner.lock().unwrap_or_else(|e| e.into_inner());
    inner.waiters.retain(|&p| p != w.child);
}

unsafe extern "C" fn pollable_create_source(
    stream: *mut c_void,
    cancellable: *mut c_void,
) -> *mut c_void {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return ptr::null_mut();
    };
    let (api, readable) = {
        let inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        (inner.api, inner.is_readable())
    };
    let child = create_ready_source(api);
    unsafe { (api.g_source_set_ready_time)(child, if readable { 0 } else { -1 }) };
    let waiter = Box::into_raw(Box::new(WaiterRef {
        state: state.clone(),
        child,
    }))
    .cast::<c_void>();
    unsafe {
        (api.g_source_set_callback)(child, Some(noop_waiter_cb), waiter, Some(destroy_waiter));
    }
    {
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.waiters.push(child);
        if inner.is_readable() {
            unsafe { (api.g_source_set_ready_time)(child, 0) };
        }
    }
    let pollable = unsafe { (api.g_pollable_source_new_full)(stream, child, cancellable) };
    unsafe { (api.g_source_unref)(child) };
    pollable
}

fn read_from_state(
    state: &MemUploadStream,
    buf: *mut c_void,
    count: usize,
    err_out: *mut *mut GError,
) -> isize {
    let mut notify: Option<Arc<dyn Fn() + Send + Sync>> = None;
    let res = {
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let api = inner.api;
        if inner.closed || count == 0 {
            return 0;
        }
        let dst = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), count) };
        let mut should_notify = false;
        let out = match &mut inner.mode {
            MemMode::Stream {
                pending,
                front_off,
                queued_bytes,
                eof,
                total_bytes,
                ..
            } => {
                let mut copied = 0usize;
                while copied < count {
                    let Some(front) = pending.front() else {
                        break;
                    };
                    let avail = front.len().saturating_sub(*front_off);
                    if avail == 0 {
                        pending.pop_front();
                        *front_off = 0;
                        continue;
                    }
                    let take = avail.min(count - copied);
                    dst[copied..copied + take]
                        .copy_from_slice(&front[*front_off..*front_off + take]);
                    *front_off += take;
                    *queued_bytes = queued_bytes.saturating_sub(take);
                    copied += take;
                    if *front_off >= front.len() {
                        pending.pop_front();
                        *front_off = 0;
                    }
                }
                if copied > 0 {
                    let total = *total_bytes;
                    let empty_waiting = *queued_bytes == 0 && !*eof;
                    inner.sent_bytes = inner.sent_bytes.saturating_add(copied as u64);
                    inner.had_activity = true;
                    if empty_waiting {
                        state.readable.store(false, Ordering::Release);
                        inner.disarm_waiters(api);
                    }
                    if inner.maybe_queue_progress(false, total) {
                        should_notify = true;
                    }
                    if inner.maybe_queue_want() {
                        should_notify = true;
                    }
                    copied as isize
                } else if *eof {
                    let total = *total_bytes;
                    if inner.maybe_queue_progress(true, total) {
                        should_notify = true;
                    }
                    0
                } else {
                    state.readable.store(false, Ordering::Release);
                    inner.disarm_waiters(api);
                    if inner.maybe_queue_want() {
                        should_notify = true;
                    }
                    if !err_out.is_null() {
                        unsafe {
                            *err_out = (api.g_error_new_literal)(
                                api.io_error_quark,
                                api.io_error_would_block,
                                c"upload stream waiting for body bytes".as_ptr(),
                            );
                        }
                    }
                    -1
                }
            }
            MemMode::FileRange {
                file,
                remaining,
                total_bytes,
            } => {
                if *remaining == 0 {
                    let total = Some(*total_bytes);
                    if inner.maybe_queue_progress(true, total) {
                        should_notify = true;
                    }
                    0
                } else {
                    let want = (count as u64).min(*remaining) as usize;
                    match file.read(&mut dst[..want]) {
                        Ok(0) => {
                            *remaining = 0;
                            let total = Some(*total_bytes);
                            if inner.maybe_queue_progress(true, total) {
                                should_notify = true;
                            }
                            0
                        }
                        Ok(n) => {
                            *remaining = remaining.saturating_sub(n as u64);
                            let total = Some(*total_bytes);
                            let done = *remaining == 0;
                            inner.sent_bytes = inner.sent_bytes.saturating_add(n as u64);
                            inner.had_activity = true;
                            if inner.maybe_queue_progress(done, total) {
                                should_notify = true;
                            }
                            n as isize
                        }
                        Err(e) => {
                            inner.fail_err = Some(HopError::new(
                                NetErrorKind::Other,
                                format!("upload file read failed: {e}"),
                            ));
                            state.readable.store(true, Ordering::Release);
                            should_notify = true;
                            if !err_out.is_null() {
                                unsafe {
                                    *err_out = (api.g_error_new_literal)(
                                        api.io_error_quark,
                                        0,
                                        c"upload file read failed".as_ptr(),
                                    );
                                }
                            }
                            -1
                        }
                    }
                }
            }
        };
        if should_notify {
            notify = Some(inner.on_notify.clone());
        }
        out
    };
    if let Some(cb) = notify {
        cb();
    }
    res
}

unsafe extern "C" fn pollable_read_nonblocking(
    stream: *mut c_void,
    buf: *mut c_void,
    count: usize,
    err_out: *mut *mut GError,
) -> isize {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return 0;
    };
    read_from_state(state, buf, count, err_out)
}

unsafe extern "C" fn stream_read_fn(
    stream: *mut c_void,
    buf: *mut c_void,
    count: usize,
    _cancellable: *mut c_void,
    err_out: *mut *mut GError,
) -> isize {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return 0;
    };
    read_from_state(state, buf, count, err_out)
}

unsafe extern "C" fn stream_close_fn(
    stream: *mut c_void,
    _cancellable: *mut c_void,
    _err_out: *mut *mut GError,
) -> c_int {
    if let Some(state) = unsafe { state_ref(stream) } {
        state.mark_closed();
    }
    1
}
