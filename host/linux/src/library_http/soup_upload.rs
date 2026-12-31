//! Zero-pipe userspace `GInputStream` + `GPollableInputStream` subclass and response destination
//! state for Linux `libsoup-3.0` (LLP 1279 step 5b & step 5d B.21).
//!
//! Feeds `libsoup-3.0` directly from userspace buffers without a kernel pipe hop. Both
//! `HopBody::Stream` and `HopBody::File` (fed by `soup_io::DiskWorker` off the `GMainLoop`
//! thread) share one buffer queue:
//! - Unique per-link-unit GType name + null checks (#7).
//! - File reads happen solely on `soup_io::DiskWorker` via `staging::read_upload_exact` (#8, #18).
//! - Cancellation returns `G_IO_ERROR_CANCELLED`, never clean `0` EOF (#9a).
//! - Blocking `GInputStream::read_fn` waits on a `Condvar` instead of returning `WOULD_BLOCK` (#9b).
//! - Refill notifications enqueue through the client's single `SharedQueue` (#4, #13).

use super::soup_ffi::*;
use super::staging::StagingFile;
use exact_service_http::{HopBody, HopError, HopEvent, HopRequest, NetErrorKind};
use std::{
    collections::VecDeque,
    ffi::{c_int, c_void, CString},
    fs::File,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

pub(super) const UPLOAD_WINDOW_BYTES: usize = 1024 * 1024;
pub(super) const UPLOAD_CHUNK_BYTES: usize = 256 * 1024;
pub(super) const FILE_UPLOAD_CHUNK_BYTES: usize = 256 * 1024;
pub(super) const PROGRESS_MIN_BYTES: u64 = 256 * 1024;
pub(super) const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100);

struct StreamTypeInfo {
    gtype: usize,
    state_off: usize,
    #[cfg(test)]
    type_name: String,
}

static MEM_STREAM_TYPE: OnceLock<StreamTypeInfo> = OnceLock::new();
static OBJ_CLASS_SIZE: OnceLock<usize> = OnceLock::new();

type ReadFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *mut *mut GError) -> isize;
type CloseFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> c_int;

struct MemInner {
    api: SoupApi,
    pending: VecDeque<Vec<u8>>,
    front_off: usize,
    queued_bytes: usize,
    eof: bool,
    cancelled: bool,
    sent_bytes: u64,
    total_bytes: Option<u64>,
    report_progress: bool,
    last_prog_bytes: u64,
    last_prog_at: Instant,
    had_activity: bool,
    /// `GSource*` child sources created on `exact-soup-http` and removed in `destroy_waiter`.
    waiters: Vec<*mut c_void>,
    /// Notifies the client's single command queue when buffered bytes drop low or progress fires.
    on_drain: Arc<dyn Fn() + Send + Sync>,
    drain_notified: bool,
}

/// Zero-pipe `GInputStream` + `GPollableInputStream` queue shared between `InFlight` and GLib.
pub(super) struct MemUploadStream {
    readable: AtomicBool,
    inner: Mutex<MemInner>,
    cond: Condvar,
}

// SAFETY: `waiters` (`GSource*`) are only created, woken, and destroyed on `exact-soup-http`.
unsafe impl Send for MemUploadStream {}
unsafe impl Sync for MemUploadStream {}

impl MemUploadStream {
    pub(super) fn new(
        api: SoupApi,
        total_bytes: Option<u64>,
        report_progress: bool,
        on_drain: Arc<dyn Fn() + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            readable: AtomicBool::new(false),
            inner: Mutex::new(MemInner {
                api,
                pending: VecDeque::new(),
                front_off: 0,
                queued_bytes: 0,
                eof: false,
                cancelled: false,
                sent_bytes: 0,
                total_bytes,
                report_progress,
                last_prog_bytes: 0,
                last_prog_at: Instant::now(),
                had_activity: false,
                waiters: Vec::new(),
                on_drain,
                drain_notified: false,
            }),
            cond: Condvar::new(),
        })
    }

    /// Instantiates a new `GInputStream*` backed by `self`, returning `Err` on GType or alloc error.
    pub(super) fn into_gstream(self: &Arc<Self>, api: SoupApi) -> Result<*mut c_void, HopError> {
        let info = ensure_type(api);
        if info.gtype == 0 {
            return Err(HopError::new(
                NetErrorKind::Other,
                "failed to register upload GInputStream type",
            ));
        }
        unsafe {
            let obj = (api.g_object_new)(info.gtype, ptr::null());
            if obj.is_null() {
                return Err(HopError::new(
                    NetErrorKind::Other,
                    "g_object_new returned null for upload stream",
                ));
            }
            let raw = Box::into_raw(Box::new(self.clone())).cast::<c_void>();
            *obj.cast::<u8>().add(info.state_off).cast::<*mut c_void>() = raw;
            (api.g_object_set_data_full)(
                obj,
                c"exact-mem-stream".as_ptr(),
                raw,
                Some(destroy_stream_box),
            );
            Ok(obj)
        }
    }

    #[cfg(test)]
    pub(super) fn registered_type_name(api: SoupApi) -> String {
        ensure_type(api).type_name.clone()
    }

    /// Appends outbound bytes (and optional clean EOF) on `exact-soup-http` and wakes readers.
    pub(super) fn push_chunk(&self, bytes: Vec<u8>, eof: bool) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let api = inner.api;
        if inner.cancelled {
            return;
        }
        let was_readable = self.readable.load(Ordering::Relaxed);
        if !bytes.is_empty() {
            inner.queued_bytes = inner.queued_bytes.saturating_add(bytes.len());
            inner.pending.push_back(bytes);
        }
        if eof {
            inner.eof = true;
        }
        let now_readable = inner.is_readable();
        self.readable.store(now_readable, Ordering::Release);
        if !was_readable && now_readable {
            inner.wake_waiters(api);
        }
        drop(inner);
        self.cond.notify_all();
    }

    /// Marks the stream cancelled on `exact-soup-http` so any subsequent read returns
    /// `G_IO_ERROR_CANCELLED` rather than clean `0` EOF (#9a).
    pub(super) fn mark_cancelled(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let api = inner.api;
        inner.cancelled = true;
        inner.pending.clear();
        inner.front_off = 0;
        inner.queued_bytes = 0;
        self.readable.store(true, Ordering::Release);
        inner.wake_waiters(api);
        drop(inner);
        self.cond.notify_all();
    }

    /// Snapshots `(queued_bytes, sent_bytes, done, had_activity, progress_event)`.
    pub(super) fn take_status(&self) -> (usize, u64, bool, bool, Option<HopEvent>) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.drain_notified = false;
        let active = inner.had_activity;
        inner.had_activity = false;
        let force_prog = inner.eof && inner.queued_bytes == 0;
        let prog = if inner.report_progress
            && !inner.cancelled
            && (force_prog
                || inner.sent_bytes.saturating_sub(inner.last_prog_bytes) >= PROGRESS_MIN_BYTES
                || (inner.sent_bytes > inner.last_prog_bytes
                    && inner.last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL))
        {
            if force_prog && inner.sent_bytes == inner.last_prog_bytes && inner.sent_bytes > 0 {
                None
            } else {
                inner.last_prog_bytes = inner.sent_bytes;
                inner.last_prog_at = Instant::now();
                Some(HopEvent::Progress {
                    upload: true,
                    bytes_done: inner.sent_bytes,
                    bytes_total: inner.total_bytes,
                })
            }
        } else {
            None
        };
        (
            inner.queued_bytes,
            inner.sent_bytes,
            inner.eof || inner.cancelled,
            active,
            prog,
        )
    }
}

impl MemInner {
    fn is_readable(&self) -> bool {
        self.cancelled || self.queued_bytes > 0 || self.eof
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

        // Per-link-unit GType name avoids registration collisions across shared objects (#7).
        let unit_tag = (&raw const MEM_STREAM_TYPE) as usize;
        let name_str = format!("ExactSoupMemStream_{unit_tag:x}");
        let name_c = CString::new(name_str.as_str()).expect("hex gtype name");
        let gtype = (api.g_type_register_static_simple)(
            parent,
            name_c.as_ptr(),
            in_q.class_size,
            Some(stream_class_init),
            inst_size,
            None,
            0,
        );
        if gtype != 0 {
            let iface_info = GInterfaceInfo {
                interface_init: Some(pollable_iface_init),
                interface_finalize: None,
                interface_data: ptr::null_mut(),
            };
            let pollable_type = (api.g_pollable_input_stream_get_type)();
            (api.g_type_add_interface_static)(gtype, pollable_type, &iface_info);
        }
        StreamTypeInfo {
            gtype,
            state_off,
            #[cfg(test)]
            type_name: name_str,
        }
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

unsafe extern "C" fn finalize_waiter_source(source: *mut c_void) {
    let slot = unsafe {
        source
            .cast::<u8>()
            .add(GSOURCE_TAIL_OFF)
            .cast::<*mut c_void>()
    };
    let raw = unsafe { *slot };
    if !raw.is_null() {
        unsafe { *slot = ptr::null_mut() };
        let state = unsafe { Box::from_raw(raw.cast::<Arc<MemUploadStream>>()) };
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.waiters.retain(|&p| p != source);
    }
}

static WAITER_SOURCE_FUNCS: GSourceFuncs = GSourceFuncs::with_finalize(finalize_waiter_source);

unsafe extern "C" fn pollable_create_source(
    stream: *mut c_void,
    cancellable: *mut c_void,
) -> *mut c_void {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return ptr::null_mut();
    };
    let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
    let api = inner.api;
    let child = unsafe { (api.g_source_new)(&WAITER_SOURCE_FUNCS, GSOURCE_ALLOC_BYTES) };
    let raw = Box::into_raw(Box::new(state.clone())).cast::<c_void>();
    unsafe {
        *child
            .cast::<u8>()
            .add(GSOURCE_TAIL_OFF)
            .cast::<*mut c_void>() = raw;
        (api.g_source_set_ready_time)(child, if inner.is_readable() { 0 } else { -1 });
    }
    inner.waiters.push(child);
    drop(inner);
    let poll_src = unsafe { (api.g_pollable_source_new_full)(stream, child, cancellable) };
    unsafe { (api.g_source_unref)(child) };
    poll_src
}

fn read_locked(
    state: &MemUploadStream,
    inner: &mut MemInner,
    out_ptr: *mut u8,
    count: usize,
    cancellable: *mut c_void,
    error: *mut *mut GError,
) -> Option<(isize, Option<Arc<dyn Fn() + Send + Sync>>)> {
    let api = inner.api;
    if !cancellable.is_null() && unsafe { (api.g_cancellable_is_cancelled)(cancellable) } != 0 {
        unsafe {
            (api.g_set_error_literal)(
                error,
                (api.g_io_error_quark)(),
                G_IO_ERROR_CANCELLED,
                c"Operation was cancelled".as_ptr(),
            );
        }
        return Some((-1, None));
    }
    if inner.cancelled {
        unsafe {
            (api.g_set_error_literal)(
                error,
                (api.g_io_error_quark)(),
                G_IO_ERROR_CANCELLED,
                c"Operation was cancelled".as_ptr(),
            );
        }
        return Some((-1, None));
    }
    if count == 0 {
        return Some((0, None));
    }
    let mut copied = 0usize;
    while copied < count {
        let Some(front) = inner.pending.front() else {
            break;
        };
        if inner.front_off >= front.len() {
            inner.pending.pop_front();
            inner.front_off = 0;
            continue;
        }
        let avail = front.len() - inner.front_off;
        let take = avail.min(count - copied);
        unsafe {
            ptr::copy_nonoverlapping(
                front.as_ptr().add(inner.front_off),
                out_ptr.add(copied),
                take,
            );
        }
        inner.front_off += take;
        inner.queued_bytes = inner.queued_bytes.saturating_sub(take);
        copied += take;
        if inner.front_off >= front.len() {
            inner.pending.pop_front();
            inner.front_off = 0;
        }
    }
    if copied > 0 {
        inner.sent_bytes = inner.sent_bytes.saturating_add(copied as u64);
        inner.had_activity = true;
        let still_readable = inner.is_readable();
        state.readable.store(still_readable, Ordering::Release);
        if !still_readable {
            inner.disarm_waiters(api);
        }
        let want_notify = !inner.drain_notified
            && (inner.queued_bytes <= UPLOAD_WINDOW_BYTES - UPLOAD_CHUNK_BYTES
                || (inner.eof && inner.queued_bytes == 0)
                || (inner.report_progress
                    && (inner.sent_bytes.saturating_sub(inner.last_prog_bytes)
                        >= PROGRESS_MIN_BYTES
                        || inner.last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL)));
        let notify = if want_notify {
            inner.drain_notified = true;
            Some(inner.on_drain.clone())
        } else {
            None
        };
        return Some((copied as isize, notify));
    }
    if inner.eof {
        let notify = if !inner.drain_notified && inner.report_progress {
            inner.drain_notified = true;
            Some(inner.on_drain.clone())
        } else {
            None
        };
        return Some((0, notify));
    }
    state.readable.store(false, Ordering::Release);
    inner.disarm_waiters(api);
    None
}

unsafe extern "C" fn pollable_read_nonblocking(
    stream: *mut c_void,
    buffer: *mut c_void,
    count: usize,
    error: *mut *mut GError,
) -> isize {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return 0;
    };
    let (res, notify) = {
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let api = inner.api;
        match read_locked(
            state,
            &mut inner,
            buffer.cast(),
            count,
            ptr::null_mut(),
            error,
        ) {
            Some(pair) => pair,
            None => {
                unsafe {
                    (api.g_set_error_literal)(
                        error,
                        (api.g_io_error_quark)(),
                        G_IO_ERROR_WOULD_BLOCK,
                        c"Resource temporarily unavailable".as_ptr(),
                    );
                }
                (-1, None)
            }
        }
    };
    if let Some(cb) = notify {
        cb();
    }
    res
}

/// Blocking `GInputStream::read_fn`: waits on `Condvar` until bytes, EOF, or cancel (#9b).
unsafe extern "C" fn stream_read_fn(
    stream: *mut c_void,
    buffer: *mut c_void,
    count: usize,
    cancellable: *mut c_void,
    error: *mut *mut GError,
) -> isize {
    let Some(state) = (unsafe { state_ref(stream) }) else {
        return 0;
    };
    let (res, notify) = {
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(pair) =
                read_locked(state, &mut inner, buffer.cast(), count, cancellable, error)
            {
                break pair;
            }
            let (guard, _) = state
                .cond
                .wait_timeout(inner, Duration::from_millis(20))
                .unwrap_or_else(|e| e.into_inner());
            inner = guard;
        }
    };
    if let Some(cb) = notify {
        cb();
    }
    res
}

unsafe extern "C" fn stream_close_fn(
    stream: *mut c_void,
    _cancellable: *mut c_void,
    _error: *mut *mut GError,
) -> c_int {
    if let Some(state) = unsafe { state_ref(stream) } {
        state.cond.notify_all();
    }
    1
}

/// Per-hop upload controller pairing a zero-pipe `MemUploadStream` with either caller stream
/// credits (`HopBody::Stream`) or off-loop disk reads (`HopBody::File`).
pub(super) enum UploadState {
    Stream {
        mem: Arc<MemUploadStream>,
        pending_wants: VecDeque<usize>,
        credit_outstanding: usize,
        eof: bool,
    },
    FileRange {
        mem: Arc<MemUploadStream>,
        file: Option<File>,
        disk_read_in_flight: bool,
        remaining: u64,
        buf: Vec<u8>,
    },
}

impl UploadState {
    pub(super) fn cancel(&mut self) -> Option<File> {
        match self {
            Self::Stream { mem, .. } => {
                mem.mark_cancelled();
                None
            }
            Self::FileRange { mem, file, .. } => {
                mem.mark_cancelled();
                file.take()
            }
        }
    }

    pub(super) fn mem(&self) -> &Arc<MemUploadStream> {
        match self {
            Self::Stream { mem, .. } | Self::FileRange { mem, .. } => mem,
        }
    }

    pub(super) fn take_file(&mut self) -> Option<File> {
        match self {
            Self::FileRange { file, .. } => file.take(),
            Self::Stream { .. } => None,
        }
    }
}

pub(super) enum DestMode {
    Stream {
        credits: u32,
        pending_eof_chunk: Option<Vec<u8>>,
    },
    File {
        path: String,
        staging: Option<StagingFile>,
        written: u64,
        last_prog_bytes: u64,
        last_prog_at: Instant,
    },
}

pub(super) struct PreparedBody {
    pub(super) upload: Option<UploadState>,
    pub(super) initial_body_want: bool,
    pub(super) direct_upload_total: Option<u64>,
}

unsafe extern "C" fn destroy_arc_slice(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<Arc<[u8]>>()) });
    }
}

pub(super) fn attach_nonfile_body(
    api: SoupApi,
    msg: *mut c_void,
    req: &HopRequest,
    on_drain: Arc<dyn Fn() + Send + Sync>,
) -> Result<PreparedBody, HopError> {
    let mut upload = None;
    let mut initial_body_want = false;
    let mut direct_upload_total = None;

    match &req.body {
        HopBody::Empty => {}
        HopBody::Bytes(bytes) if bytes.is_empty() => {}
        HopBody::Bytes(bytes) => {
            direct_upload_total = Some(bytes.len() as u64);
            let boxed = Box::new(bytes.clone());
            let data_ptr = boxed.as_ptr().cast();
            let data_len = boxed.len();
            let user_data = Box::into_raw(boxed).cast();
            let gbytes = unsafe {
                (api.g_bytes_new_with_free_func)(
                    data_ptr,
                    data_len,
                    Some(destroy_arc_slice),
                    user_data,
                )
            };
            unsafe {
                (api.soup_message_set_request_body_from_bytes)(msg, ptr::null(), gbytes);
                (api.g_bytes_unref)(gbytes);
            }
        }
        HopBody::Stream { length } => {
            let content_len = match length {
                None => -1isize,
                Some(n) => isize::try_from(*n).map_err(|_| {
                    HopError::new(
                        NetErrorKind::InvalidInput,
                        "upload length exceeds platform limit",
                    )
                })?,
            };
            let mem = MemUploadStream::new(api, *length, req.report_progress, on_drain);
            let gstream = mem.into_gstream(api)?;
            unsafe {
                (api.soup_message_set_request_body)(msg, ptr::null(), gstream, content_len);
                (api.g_object_unref)(gstream);
            }
            let mut pending_wants = VecDeque::new();
            pending_wants.push_back(UPLOAD_CHUNK_BYTES);
            upload = Some(UploadState::Stream {
                mem,
                pending_wants,
                credit_outstanding: UPLOAD_CHUNK_BYTES,
                eof: false,
            });
            initial_body_want = true;
        }
        HopBody::File { .. } => {
            return Err(HopError::new(
                NetErrorKind::Other,
                "file upload must be opened off the main loop thread",
            ));
        }
    }

    Ok(PreparedBody {
        upload,
        initial_body_want,
        direct_upload_total,
    })
}

pub(super) fn attach_opened_file_body(
    api: SoupApi,
    msg: *mut c_void,
    file: File,
    upload_len: u64,
    report_progress: bool,
    on_drain: Arc<dyn Fn() + Send + Sync>,
) -> Result<Option<UploadState>, HopError> {
    let upload_isize = isize::try_from(upload_len).map_err(|_| {
        HopError::new(
            NetErrorKind::InvalidInput,
            "upload file size exceeds platform limit",
        )
    })?;
    if upload_len == 0 {
        return Ok(None);
    }
    let mem = MemUploadStream::new(api, Some(upload_len), report_progress, on_drain);
    let gstream = mem.into_gstream(api)?;
    unsafe {
        (api.soup_message_set_request_body)(msg, ptr::null(), gstream, upload_isize);
        (api.g_object_unref)(gstream);
    }
    Ok(Some(UploadState::FileRange {
        mem,
        file: Some(file),
        disk_read_in_flight: false,
        remaining: upload_len,
        buf: Vec::new(),
    }))
}
