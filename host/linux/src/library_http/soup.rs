//! Pooled `libsoup-3.0` HTTP client for compiled app code on Linux (LLP 1279, step 2).
//!
//! Each opened library owns one dedicated `GMainContext` + `GMainLoop` + `SoupSession` on a single
//! thread, aborted and joined when that opening closes (P12: no process-wide mutable state).
//! Loaded via `dlopen` so builds need no `libsoup-3.0-dev` headers and apps that send nothing link
//! none of it (P9).

use exact_service_http::{AsyncHttpClient, HopReply, HopRequest, HopTimeout, OnHopDone};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_int, c_ulong, c_void, CStr, CString},
    path::Path,
    ptr,
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

const RTLD_NOW: c_int = 2;
const G_PRIORITY_DEFAULT: c_int = 0;
const SOUP_MESSAGE_NO_REDIRECT: u32 = 1 << 1;
const SOUP_MESSAGE_NEW_CONNECTION: u32 = 1 << 2;
const SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE: u32 = 1 << 4;
const DEFAULT_IDLE_MS: u64 = 60_000;
const INITIAL_READ_BUF: usize = 8 * 1024;
const LARGE_READ_BUF: usize = 64 * 1024;

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

type GSourceFunc = unsafe extern "C" fn(*mut c_void) -> c_int;
type GDestroyNotify = unsafe extern "C" fn(*mut c_void);
type GAsyncReadyCallback = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void);
type SoupHeadersForeach = unsafe extern "C" fn(*const c_char, *const c_char, *mut c_void);

unsafe extern "C" {
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

/// Dynamic function table resolved from GLib, GObject, GIO, and libsoup 3.
#[derive(Clone, Copy)]
struct SoupApi {
    // GLib
    g_main_context_new: unsafe extern "C" fn() -> *mut c_void,
    g_main_context_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    g_main_context_unref: unsafe extern "C" fn(*mut c_void),
    g_main_context_push_thread_default: unsafe extern "C" fn(*mut c_void),
    g_main_context_pop_thread_default: unsafe extern "C" fn(*mut c_void),
    g_main_context_invoke_full: unsafe extern "C" fn(
        *mut c_void,
        c_int,
        Option<GSourceFunc>,
        *mut c_void,
        Option<GDestroyNotify>,
    ),
    g_main_context_iteration: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    g_main_loop_new: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
    g_main_loop_run: unsafe extern "C" fn(*mut c_void),
    g_main_loop_quit: unsafe extern "C" fn(*mut c_void),
    g_main_loop_unref: unsafe extern "C" fn(*mut c_void),
    g_timeout_source_new: unsafe extern "C" fn(u32) -> *mut c_void,
    g_get_monotonic_time: unsafe extern "C" fn() -> i64,
    g_source_set_ready_time: unsafe extern "C" fn(*mut c_void, i64),
    g_source_set_callback:
        unsafe extern "C" fn(*mut c_void, Option<GSourceFunc>, *mut c_void, Option<GDestroyNotify>),
    g_source_attach: unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32,
    g_source_destroy: unsafe extern "C" fn(*mut c_void),
    g_source_unref: unsafe extern "C" fn(*mut c_void),
    g_bytes_new: unsafe extern "C" fn(*const c_void, usize) -> *mut c_void,
    g_bytes_unref: unsafe extern "C" fn(*mut c_void),
    g_error_free: unsafe extern "C" fn(*mut GError),
    // GObject
    g_object_ref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    g_object_unref: unsafe extern "C" fn(*mut c_void),
    g_signal_connect_data: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_void,
        *mut c_void,
        *const c_void,
        u32,
    ) -> c_ulong,
    g_signal_handler_disconnect: unsafe extern "C" fn(*mut c_void, c_ulong),
    // GIO
    g_cancellable_new: unsafe extern "C" fn() -> *mut c_void,
    g_cancellable_cancel: unsafe extern "C" fn(*mut c_void),
    g_cancellable_is_cancelled: unsafe extern "C" fn(*mut c_void) -> c_int,
    g_input_stream_read_async: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        usize,
        c_int,
        *mut c_void,
        Option<GAsyncReadyCallback>,
        *mut c_void,
    ),
    g_input_stream_read_finish:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> isize,
    g_tls_file_database_new: unsafe extern "C" fn(*const c_char, *mut *mut GError) -> *mut c_void,
    // libsoup-3.0
    soup_session_new_with_options: unsafe extern "C" fn(*const c_char, ...) -> *mut c_void,
    soup_session_abort: unsafe extern "C" fn(*mut c_void),
    soup_session_remove_feature_by_type: unsafe extern "C" fn(*mut c_void, usize),
    soup_session_set_tls_database: unsafe extern "C" fn(*mut c_void, *mut c_void),
    soup_auth_manager_get_type: unsafe extern "C" fn() -> usize,
    soup_session_send_async: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        c_int,
        *mut c_void,
        Option<GAsyncReadyCallback>,
        *mut c_void,
    ),
    soup_session_send_finish:
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut GError) -> *mut c_void,
    soup_message_new: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void,
    soup_message_add_flags: unsafe extern "C" fn(*mut c_void, u32),
    soup_message_get_status: unsafe extern "C" fn(*mut c_void) -> u32,
    soup_message_get_request_headers: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    soup_message_get_response_headers: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    soup_message_headers_append: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
    soup_message_headers_foreach:
        unsafe extern "C" fn(*mut c_void, SoupHeadersForeach, *mut c_void),
    soup_message_set_request_body_from_bytes:
        unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void),
}

// SAFETY: Function pointers from shared libraries are immutable and safe across threads.
unsafe impl Send for SoupApi {}
unsafe impl Sync for SoupApi {}

fn last_dlerror() -> String {
    // SAFETY: `dlerror` returns a thread-local C string or null.
    unsafe { dlerror().as_ref().map(|p| CStr::from_ptr(p)) }.map_or_else(
        || "unknown dynamic linker error".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

fn open_so(name: &CStr) -> Result<*mut c_void, String> {
    // SAFETY: `name` is NUL-terminated; GLib/GObject/libsoup types remain registered in the
    // process, so we intentionally keep the handle open rather than calling `dlclose`.
    let handle = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return Err(format!(
            "cannot load {} ({}); install libsoup-3.0-0",
            name.to_string_lossy(),
            last_dlerror()
        ));
    }
    Ok(handle)
}

unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    let ptr = unsafe { dlsym(handle, name.as_ptr()) };
    if ptr.is_null() {
        return Err(format!(
            "missing symbol {}: {}",
            name.to_string_lossy(),
            last_dlerror()
        ));
    }
    // SAFETY: Caller specifies the exact C ABI function pointer type for `name`.
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

impl SoupApi {
    fn load() -> Result<Self, String> {
        let glib = open_so(c"libglib-2.0.so.0")?;
        let gobj = open_so(c"libgobject-2.0.so.0")?;
        let gio = open_so(c"libgio-2.0.so.0")?;
        let soup = open_so(c"libsoup-3.0.so.0")?;
        // SAFETY: Every symbol signature matches GLib 2.x / GIO 2.x / libsoup 3.x headers.
        unsafe {
            Ok(Self {
                g_main_context_new: load_sym(glib, c"g_main_context_new")?,
                g_main_context_ref: load_sym(glib, c"g_main_context_ref")?,
                g_main_context_unref: load_sym(glib, c"g_main_context_unref")?,
                g_main_context_push_thread_default: load_sym(
                    glib,
                    c"g_main_context_push_thread_default",
                )?,
                g_main_context_pop_thread_default: load_sym(
                    glib,
                    c"g_main_context_pop_thread_default",
                )?,
                g_main_context_invoke_full: load_sym(glib, c"g_main_context_invoke_full")?,
                g_main_context_iteration: load_sym(glib, c"g_main_context_iteration")?,
                g_main_loop_new: load_sym(glib, c"g_main_loop_new")?,
                g_main_loop_run: load_sym(glib, c"g_main_loop_run")?,
                g_main_loop_quit: load_sym(glib, c"g_main_loop_quit")?,
                g_main_loop_unref: load_sym(glib, c"g_main_loop_unref")?,
                g_timeout_source_new: load_sym(glib, c"g_timeout_source_new")?,
                g_get_monotonic_time: load_sym(glib, c"g_get_monotonic_time")?,
                g_source_set_ready_time: load_sym(glib, c"g_source_set_ready_time")?,
                g_source_set_callback: load_sym(glib, c"g_source_set_callback")?,
                g_source_attach: load_sym(glib, c"g_source_attach")?,
                g_source_destroy: load_sym(glib, c"g_source_destroy")?,
                g_source_unref: load_sym(glib, c"g_source_unref")?,
                g_bytes_new: load_sym(glib, c"g_bytes_new")?,
                g_bytes_unref: load_sym(glib, c"g_bytes_unref")?,
                g_error_free: load_sym(glib, c"g_error_free")?,
                g_object_ref: load_sym(gobj, c"g_object_ref")?,
                g_object_unref: load_sym(gobj, c"g_object_unref")?,
                g_signal_connect_data: load_sym(gobj, c"g_signal_connect_data")?,
                g_signal_handler_disconnect: load_sym(gobj, c"g_signal_handler_disconnect")?,
                g_cancellable_new: load_sym(gio, c"g_cancellable_new")?,
                g_cancellable_cancel: load_sym(gio, c"g_cancellable_cancel")?,
                g_cancellable_is_cancelled: load_sym(gio, c"g_cancellable_is_cancelled")?,
                g_input_stream_read_async: load_sym(gio, c"g_input_stream_read_async")?,
                g_input_stream_read_finish: load_sym(gio, c"g_input_stream_read_finish")?,
                g_tls_file_database_new: load_sym(gio, c"g_tls_file_database_new")?,
                soup_session_new_with_options: load_sym(soup, c"soup_session_new_with_options")?,
                soup_session_abort: load_sym(soup, c"soup_session_abort")?,
                soup_session_remove_feature_by_type: load_sym(
                    soup,
                    c"soup_session_remove_feature_by_type",
                )?,
                soup_session_set_tls_database: load_sym(soup, c"soup_session_set_tls_database")?,
                soup_auth_manager_get_type: load_sym(soup, c"soup_auth_manager_get_type")?,
                soup_session_send_async: load_sym(soup, c"soup_session_send_async")?,
                soup_session_send_finish: load_sym(soup, c"soup_session_send_finish")?,
                soup_message_new: load_sym(soup, c"soup_message_new")?,
                soup_message_add_flags: load_sym(soup, c"soup_message_add_flags")?,
                soup_message_get_status: load_sym(soup, c"soup_message_get_status")?,
                soup_message_get_request_headers: load_sym(
                    soup,
                    c"soup_message_get_request_headers",
                )?,
                soup_message_get_response_headers: load_sym(
                    soup,
                    c"soup_message_get_response_headers",
                )?,
                soup_message_headers_append: load_sym(soup, c"soup_message_headers_append")?,
                soup_message_headers_foreach: load_sym(soup, c"soup_message_headers_foreach")?,
                soup_message_set_request_body_from_bytes: load_sym(
                    soup,
                    c"soup_message_set_request_body_from_bytes",
                )?,
            })
        }
    }
}

/// Owned `GCancellable*` safe to cancel and unref from any thread.
struct Cancellable {
    raw: *mut c_void,
    api: SoupApi,
}

// SAFETY: `GCancellable` is documented thread-safe for cancel/ref/unref in GIO.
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
// SAFETY: Only dereferenced on the owning `GMainContext` worker thread (except `g_main_context_*`
// which GLib documents as thread-safe).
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
    idle_ms: u64,
    active: Mutex<ActiveMap>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        unsafe { (self.api.g_main_context_unref)(self.ctx.0) };
    }
}

/// One opened library's pooled `libsoup-3.0` client.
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
            // `timeout = 0` disables session-wide socket timeout so `HopTimeout::None` truly has
            // no time limit; per-request `GSource` timers enforce `Idle` and `LimitMs`.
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
            // No ambient auth cache or shared cookie jar across calls/openings.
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

            // Extra ref for `Shared`; worker keeps its own `ctx` ref until exit.
            let shared_ctx = unsafe { (api.g_main_context_ref)(ctx) };
            let shared = Arc::new(Shared {
                api,
                ctx: SendPtr(shared_ctx),
                session: SendPtr(session),
                main_loop: SendPtr(main_loop),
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
                (api.g_object_unref)(session);
                (api.g_main_loop_unref)(main_loop);
                (api.g_main_context_pop_thread_default)(ctx);
                (api.g_main_context_unref)(ctx);
            }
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
    fn start(&self, id: u64, req: HopRequest, done: OnHopDone) {
        let api = self.shared.api;
        let cancellable = unsafe { (api.g_cancellable_new)() };
        if cancellable.is_null() {
            done(Err("g_cancellable_new failed".into()));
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
            done: Some(done),
            cancellable,
        });
        unsafe {
            (api.g_main_context_invoke_full)(
                self.shared.ctx.0,
                G_PRIORITY_DEFAULT,
                Some(run_start_cmd),
                Box::into_raw(cmd).cast(),
                Some(destroy_start_cmd),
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
                Some(destroy_quit_cmd),
            );
        }
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

struct StartCmd {
    shared: Arc<Shared>,
    id: u64,
    req: HopRequest,
    done: Option<OnHopDone>,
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

unsafe extern "C" fn destroy_start_cmd(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<StartCmd>()) });
    }
}

unsafe extern "C" fn run_quit_cmd(data: *mut c_void) -> c_int {
    let shared = unsafe { &*data.cast::<Arc<Shared>>() };
    unsafe {
        (shared.api.soup_session_abort)(shared.session.0);
        (shared.api.g_main_loop_quit)(shared.main_loop.0);
    }
    0 // G_SOURCE_REMOVE
}

unsafe extern "C" fn destroy_quit_cmd(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<Arc<Shared>>()) });
    }
}

/// Request state owned exclusively by the `GMainContext` worker thread for the lifetime of the
/// in-flight GIO async operation.
struct InFlight {
    shared: Arc<Shared>,
    id: u64,
    done: Option<OnHopDone>,
    msg: *mut c_void,
    cancellable: *mut c_void,
    stream: *mut c_void,
    timer: *mut c_void,
    signals: Vec<c_ulong>,
    idle_ms: Option<u64>,
    timed_out: bool,
    restarted_write: bool,
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    read_buf: Vec<u8>,
}

impl InFlight {
    fn disarm_timer(&mut self) {
        if !self.timer.is_null() {
            unsafe {
                (self.shared.api.g_source_destroy)(self.timer);
                (self.shared.api.g_source_unref)(self.timer);
            }
            self.timer = ptr::null_mut();
        }
    }

    fn disconnect_signals(&mut self) {
        if !self.msg.is_null() {
            for sig in self.signals.drain(..) {
                unsafe { (self.shared.api.g_signal_handler_disconnect)(self.msg, sig) };
            }
        }
    }

    fn arm_timer(&mut self, raw_self: *mut InFlight, ms: u64) {
        self.disarm_timer();
        let api = self.shared.api;
        let clamped = ms.clamp(1, u64::from(u32::MAX)) as u32;
        let source = unsafe { (api.g_timeout_source_new)(clamped) };
        unsafe {
            (api.g_source_set_callback)(source, Some(on_timeout), raw_self.cast(), None);
            (api.g_source_attach)(source, self.shared.ctx.0);
        }
        self.timer = source;
    }

    fn reset_idle(&mut self, raw_self: *mut InFlight) {
        if let Some(ms) = self.idle_ms {
            if !self.timer.is_null() {
                let api = self.shared.api;
                let ready = unsafe { (api.g_get_monotonic_time)() }
                    .saturating_add((ms as i64).saturating_mul(1_000));
                unsafe { (api.g_source_set_ready_time)(self.timer, ready) };
            } else {
                self.arm_timer(raw_self, ms);
            }
        }
    }

    fn finish(mut self: Box<Self>, outcome: Result<HopReply, String>) {
        self.disarm_timer();
        self.disconnect_signals();
        let api = self.shared.api;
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
        let still_live = {
            let mut active = self.shared.active.lock().unwrap_or_else(|e| e.into_inner());
            !active.closed && active.handles.remove(&self.id).is_some()
        };
        if still_live {
            if let Some(done) = self.done.take() {
                done(outcome);
            }
        }
    }
}

fn deliver_early(shared: &Shared, id: u64, done: Option<OnHopDone>, err: String) {
    let still_live = {
        let mut active = shared.active.lock().unwrap_or_else(|e| e.into_inner());
        !active.closed && active.handles.remove(&id).is_some()
    };
    if still_live {
        if let Some(done) = done {
            done(Err(err));
        }
    }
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
            deliver_early(
                &shared,
                cmd.id,
                cmd.done.take(),
                "invalid HTTP method".into(),
            );
            return 0;
        }
    };
    let url_c = match CString::new(cmd.req.url.as_str()) {
        Ok(c) => c,
        Err(_) => {
            deliver_early(&shared, cmd.id, cmd.done.take(), "invalid HTTP URL".into());
            return 0;
        }
    };
    let msg = unsafe { (api.soup_message_new)(method_c.as_ptr(), url_c.as_ptr()) };
    if msg.is_null() {
        deliver_early(
            &shared,
            cmd.id,
            cmd.done.take(),
            "malformed HTTP URL".into(),
        );
        return 0;
    }
    let mut flags = SOUP_MESSAGE_NO_REDIRECT | SOUP_MESSAGE_DO_NOT_USE_AUTH_CACHE;
    // `libsoup-3.0` marks `PUT` and `DELETE` idempotent and auto-requeues them when a reused
    // connection closes (even over HTTP/2 before a `"restarted"` cancellation takes effect).
    // Sending `PUT` and `DELETE` on a fresh connection disables that automatic retry while
    // keeping full HTTP/2 multiplexing and connection reuse for `GET`, `HEAD`, `POST`, and `PATCH`.
    if matches!(cmd.req.method.as_str(), "PUT" | "DELETE") {
        flags |= SOUP_MESSAGE_NEW_CONNECTION;
    }
    unsafe {
        (api.soup_message_add_flags)(msg, flags);
    }
    let req_headers = unsafe { (api.soup_message_get_request_headers)(msg) };
    for (name, value) in &cmd.req.headers {
        let (Ok(k), Ok(v)) = (CString::new(name.as_str()), CString::new(value.as_str())) else {
            unsafe { (api.g_object_unref)(msg) };
            deliver_early(
                &shared,
                cmd.id,
                cmd.done.take(),
                "invalid NUL byte in HTTP header".into(),
            );
            return 0;
        };
        unsafe { (api.soup_message_headers_append)(req_headers, k.as_ptr(), v.as_ptr()) };
    }
    if !cmd.req.body.is_empty() {
        let gbytes = unsafe { (api.g_bytes_new)(cmd.req.body.as_ptr().cast(), cmd.req.body.len()) };
        unsafe {
            (api.soup_message_set_request_body_from_bytes)(msg, ptr::null(), gbytes);
            (api.g_bytes_unref)(gbytes);
        }
    }

    // Transfer ownership of `cancellable` from `StartCmd` into `InFlight`.
    let cancellable = cmd.cancellable;
    cmd.cancellable = ptr::null_mut();

    let (idle_ms, initial_timer_ms) = match cmd.req.timeout {
        HopTimeout::Idle => (Some(shared.idle_ms), Some(shared.idle_ms)),
        HopTimeout::None => (None, None),
        HopTimeout::LimitMs(ms) => (None, Some(ms)),
    };

    let inflight = Box::new(InFlight {
        shared: shared.clone(),
        id: cmd.id,
        done: cmd.done.take(),
        msg,
        cancellable,
        stream: ptr::null_mut(),
        timer: ptr::null_mut(),
        signals: Vec::with_capacity(4),
        idle_ms,
        timed_out: false,
        restarted_write: false,
        status: 0,
        headers: Vec::new(),
        body: Vec::new(),
        read_buf: Vec::new(),
    });
    let raw = Box::into_raw(inflight);

    unsafe {
        if cmd.req.writes {
            let sig = (api.g_signal_connect_data)(
                msg,
                c"restarted".as_ptr(),
                on_restarted as *const c_void,
                raw.cast(),
                ptr::null(),
                0,
            );
            (*raw).signals.push(sig);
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
                    raw.cast(),
                    ptr::null(),
                    0,
                );
                (*raw).signals.push(sig);
            }
        }
        if let Some(ms) = initial_timer_ms {
            (*raw).arm_timer(raw, ms);
        }
        (api.soup_session_send_async)(
            shared.session.0,
            msg,
            G_PRIORITY_DEFAULT,
            cancellable,
            Some(on_send_done),
            raw.cast(),
        );
    }
    0 // G_SOURCE_REMOVE
}

unsafe extern "C" fn on_restarted(_msg: *mut c_void, user_data: *mut c_void) {
    let inflight = unsafe { &mut *user_data.cast::<InFlight>() };
    inflight.restarted_write = true;
    unsafe { (inflight.shared.api.g_cancellable_cancel)(inflight.cancellable) };
}

unsafe extern "C" fn on_progress(_msg: *mut c_void, user_data: *mut c_void) {
    let raw = user_data.cast::<InFlight>();
    let inflight = unsafe { &mut *raw };
    inflight.reset_idle(raw);
}

unsafe extern "C" fn on_wrote_body_data(
    _msg: *mut c_void,
    _chunk_size: u32,
    user_data: *mut c_void,
) {
    let raw = user_data.cast::<InFlight>();
    let inflight = unsafe { &mut *raw };
    inflight.reset_idle(raw);
}

unsafe extern "C" fn on_timeout(user_data: *mut c_void) -> c_int {
    let inflight = unsafe { &mut *user_data.cast::<InFlight>() };
    inflight.timed_out = true;
    if !inflight.timer.is_null() {
        unsafe { (inflight.shared.api.g_source_unref)(inflight.timer) };
        inflight.timer = ptr::null_mut();
    }
    unsafe { (inflight.shared.api.g_cancellable_cancel)(inflight.cancellable) };
    0 // G_SOURCE_REMOVE
}

unsafe extern "C" fn collect_header(
    name: *const c_char,
    value: *const c_char,
    user_data: *mut c_void,
) {
    if name.is_null() || value.is_null() {
        return;
    }
    let headers = unsafe { &mut *user_data.cast::<Vec<(String, String)>>() };
    let k = unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned();
    let v = unsafe { CStr::from_ptr(value) }
        .to_string_lossy()
        .into_owned();
    headers.push((k, v));
}

fn take_gerror(api: SoupApi, err: *mut GError) -> String {
    if err.is_null() {
        return "HTTP request failed".into();
    }
    let msg = unsafe {
        (*err)
            .message
            .as_ref()
            .map(|p| CStr::from_ptr(p).to_string_lossy().into_owned())
            .unwrap_or_else(|| "HTTP request failed".to_owned())
    };
    unsafe { (api.g_error_free)(err) };
    msg
}

unsafe extern "C" fn on_send_done(
    session: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let raw = user_data.cast::<InFlight>();
    let mut inflight = unsafe { Box::from_raw(raw) };
    let api = inflight.shared.api;
    inflight.disconnect_signals();

    let mut err: *mut GError = ptr::null_mut();
    let stream = unsafe { (api.soup_session_send_finish)(session, result, &mut err) };
    if !err.is_null() {
        let detail = take_gerror(api, err);
        let msg = if inflight.timed_out {
            "The request timed out.".into()
        } else if inflight.restarted_write {
            "Connection terminated unexpectedly".into()
        } else {
            detail
        };
        inflight.finish(Err(msg));
        return;
    }

    inflight.status = unsafe { (api.soup_message_get_status)(inflight.msg) } as u16;
    let resp_headers = unsafe { (api.soup_message_get_response_headers)(inflight.msg) };
    if !resp_headers.is_null() {
        unsafe {
            (api.soup_message_headers_foreach)(
                resp_headers,
                collect_header,
                (&raw mut inflight.headers).cast(),
            );
        }
    }
    if stream.is_null() {
        let reply = HopReply {
            status: inflight.status,
            headers: std::mem::take(&mut inflight.headers),
            body: Vec::new(),
        };
        inflight.finish(Ok(reply));
        return;
    }

    inflight.stream = stream;
    inflight.read_buf = vec![0u8; INITIAL_READ_BUF];
    let raw = Box::into_raw(inflight);
    unsafe {
        (*raw).reset_idle(raw);
        let buf_ptr = (*raw).read_buf.as_mut_ptr().cast();
        let buf_len = (*raw).read_buf.len();
        (api.g_input_stream_read_async)(
            (*raw).stream,
            buf_ptr,
            buf_len,
            G_PRIORITY_DEFAULT,
            (*raw).cancellable,
            Some(on_read_done),
            raw.cast(),
        );
    }
}

unsafe extern "C" fn on_read_done(
    stream: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let raw = user_data.cast::<InFlight>();
    let mut inflight = unsafe { Box::from_raw(raw) };
    let api = inflight.shared.api;

    let mut err: *mut GError = ptr::null_mut();
    let n = unsafe { (api.g_input_stream_read_finish)(stream, result, &mut err) };
    if n < 0 || !err.is_null() {
        let detail = take_gerror(api, err);
        let msg = if inflight.timed_out {
            "The request timed out.".into()
        } else if inflight.restarted_write {
            "Connection terminated unexpectedly".into()
        } else {
            detail
        };
        inflight.finish(Err(msg));
        return;
    }
    if n == 0 {
        let reply = HopReply {
            status: inflight.status,
            headers: std::mem::take(&mut inflight.headers),
            body: std::mem::take(&mut inflight.body),
        };
        inflight.finish(Ok(reply));
        return;
    }
    let count = n as usize;
    inflight.body.extend_from_slice(&inflight.read_buf[..count]);
    if count == inflight.read_buf.len() && inflight.read_buf.len() < LARGE_READ_BUF {
        inflight.read_buf.resize(LARGE_READ_BUF, 0);
    }
    let raw = Box::into_raw(inflight);
    unsafe {
        (*raw).reset_idle(raw);
        let buf_ptr = (*raw).read_buf.as_mut_ptr().cast();
        let buf_len = (*raw).read_buf.len();
        (api.g_input_stream_read_async)(
            (*raw).stream,
            buf_ptr,
            buf_len,
            G_PRIORITY_DEFAULT,
            (*raw).cancellable,
            Some(on_read_done),
            raw.cast(),
        );
    }
}
