//! Linux lifecycle backend for compiled app code (LLP 1279 step 5d, P12).
//!
//! Subscribes to `org.freedesktop.login1.Manager.PrepareForSleep(bool)` on the system D-Bus
//! asynchronously (without blocking app startup or the first screen), and acquires a `logind`
//! sleep delay inhibitor lock (`Inhibit("sleep", ..., "delay")`) off the library's turn thread for
//! `life::begin_background_task`, releasing the inhibitor FD on `end_task` / session close.

use super::linux_dbus::*;
use exact_library_session::{
    abi, services::LifeBackend, LifeEvent, LifeTaskReply, Replies, ServiceReply, Token,
};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_int, c_void, CString},
    os::fd::{FromRawFd, OwnedFd},
    ptr,
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

struct ActiveTask {
    opening: u64,
    inhibit_fd: Option<OwnedFd>,
}

struct SharedLifeState {
    tasks: Mutex<BTreeMap<u64, ActiveTask>>,
    replies: Replies,
}

struct MonitorControl {
    quit_requested: bool,
    cancellable: Option<(GioDbusApi, SendPtr)>,
    ctx_loop: Option<(GioDbusApi, SendPtr, SendPtr)>,
}

struct LoopHandle {
    control: Arc<Mutex<MonitorControl>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for LoopHandle {
    fn drop(&mut self) {
        let (cancellable, ctx_loop) = {
            let mut st = self.control.lock().unwrap_or_else(|e| e.into_inner());
            st.quit_requested = true;
            let cancel = st.cancellable.as_ref().map(|(api, p)| {
                let r = unsafe { (api.g_object_ref)(p.0) };
                (*api, SendPtr(r))
            });
            let cl = st.ctx_loop.as_ref().map(|(api, ctx, lp)| {
                let c = unsafe { (api.g_main_context_ref)(ctx.0) };
                let l = unsafe { (api.g_main_loop_ref)(lp.0) };
                (*api, SendPtr(c), SendPtr(l))
            });
            (cancel, cl)
        };
        if let Some((api, c)) = cancellable {
            unsafe {
                (api.g_cancellable_cancel)(c.0);
                (api.g_object_unref)(c.0);
            }
        }
        if let Some((api, ctx, lp)) = ctx_loop {
            unsafe extern "C" fn quit_cb(data: *mut c_void) -> c_int {
                let (api, lp) = *unsafe { Box::from_raw(data.cast::<(GioDbusApi, *mut c_void)>()) };
                unsafe {
                    (api.g_main_loop_quit)(lp);
                    (api.g_main_loop_unref)(lp);
                }
                0
            }
            let payload = Box::into_raw(Box::new((api, lp.0))).cast::<c_void>();
            unsafe {
                (api.g_main_context_invoke_full)(ctx.0, 0, Some(quit_cb), payload, None);
                (api.g_main_context_unref)(ctx.0);
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

struct BeginTaskJob {
    token: Token,
    task_id: u64,
    name: String,
    replies: Replies,
}

fn take_sleep_inhibit_fd(
    app_id: &str,
    bus_override: Option<&str>,
    reason: &str,
) -> Option<OwnedFd> {
    let api = GioDbusApi::load().ok()?;
    let (conn, close_conn) = connect_bus(api, G_BUS_TYPE_SYSTEM, bus_override).ok()?;
    let res = (|| unsafe {
        let what = (api.g_variant_new_string)(c"sleep".as_ptr());
        let who_c = CString::new(app_id).ok()?;
        let why_c = CString::new(if reason.is_empty() {
            "finishing app work"
        } else {
            reason
        })
        .ok()?;
        let who = (api.g_variant_new_string)(who_c.as_ptr());
        let why = (api.g_variant_new_string)(why_c.as_ptr());
        let mode = (api.g_variant_new_string)(c"delay".as_ptr());
        let items = [what, who, why, mode];
        let params = (api.g_variant_new_tuple)(items.as_ptr(), items.len());
        let mut out_fds: *mut c_void = ptr::null_mut();
        let mut err: *mut GError = ptr::null_mut();
        let reply = (api.g_dbus_connection_call_with_unix_fd_list_sync)(
            conn,
            c"org.freedesktop.login1".as_ptr(),
            c"/org/freedesktop/login1".as_ptr(),
            c"org.freedesktop.login1.Manager".as_ptr(),
            c"Inhibit".as_ptr(),
            params,
            ptr::null(),
            G_DBUS_CALL_FLAGS_NONE,
            2_000,
            ptr::null_mut(),
            &mut out_fds,
            ptr::null_mut(),
            &mut err,
        );
        if reply.is_null() {
            if !err.is_null() {
                (api.g_error_free)(err);
            }
            return None;
        }
        let handle_var = (api.g_variant_get_child_value)(reply, 0);
        let idx = (api.g_variant_get_handle)(handle_var);
        (api.g_variant_unref)(handle_var);
        (api.g_variant_unref)(reply);
        if out_fds.is_null() {
            return None;
        }
        let mut fd_err: *mut GError = ptr::null_mut();
        let raw_fd = (api.g_unix_fd_list_get)(out_fds, idx, &mut fd_err);
        if !fd_err.is_null() {
            (api.g_error_free)(fd_err);
        }
        (api.g_object_unref)(out_fds);
        if raw_fd >= 0 {
            Some(OwnedFd::from_raw_fd(raw_fd))
        } else {
            None
        }
    })();
    unsafe {
        if close_conn {
            let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
        }
        (api.g_object_unref)(conn);
    }
    res
}

/// Per-session Linux `logind` lifecycle & sleep-inhibitor backend (P12).
pub struct LinuxLifeBackend {
    app_id: String,
    bus_override: Option<String>,
    shared: Arc<SharedLifeState>,
    next_id: u64,
    task_tx: Option<mpsc::Sender<BeginTaskJob>>,
    _monitor: Option<LoopHandle>,
}

impl LinuxLifeBackend {
    pub fn new(app_id: String, replies: Replies) -> Self {
        let bus_override = std::env::var("EXACT_LINUX_LOGIND_BUS")
            .ok()
            .filter(|s| !s.is_empty());
        Self::new_with_bus(app_id, replies, bus_override)
    }

    pub fn new_with_bus(app_id: String, replies: Replies, bus_override: Option<String>) -> Self {
        let shared = Arc::new(SharedLifeState {
            tasks: Mutex::new(BTreeMap::new()),
            replies,
        });
        let monitor = start_logind_monitor(shared.clone(), bus_override.clone());
        Self {
            app_id,
            bus_override,
            shared,
            next_id: 0,
            task_tx: None,
            _monitor: monitor,
        }
    }

    fn task_sender(&mut self) -> Option<&mpsc::Sender<BeginTaskJob>> {
        if self.task_tx.is_none() {
            let (tx, rx) = mpsc::channel::<BeginTaskJob>();
            let app_id = self.app_id.clone();
            let bus_override = self.bus_override.clone();
            let shared = self.shared.clone();
            if thread::Builder::new()
                .name("exact-linux-life-task".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let inhibit_fd =
                            take_sleep_inhibit_fd(&app_id, bus_override.as_deref(), &job.name);
                        let still_live = {
                            let mut tasks = shared.tasks.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(slot) = tasks
                                .get_mut(&job.task_id)
                                .filter(|t| t.opening == job.token.opening())
                            {
                                slot.inhibit_fd = inhibit_fd;
                                true
                            } else {
                                // `end_task` or `close_opening` already ran while `Inhibit` was in
                                // flight: drop the FD immediately so no inhibitor leaks.
                                drop(inhibit_fd);
                                false
                            }
                        };
                        if still_live {
                            job.replies.give_service(
                                job.token,
                                ServiceReply::LifeTask(Ok(LifeTaskReply {
                                    task_id: job.task_id,
                                    remaining_ms: None,
                                })),
                            );
                        }
                    }
                })
                .is_ok()
            {
                self.task_tx = Some(tx);
            }
        }
        self.task_tx.as_ref()
    }
}

impl LifeBackend for LinuxLifeBackend {
    fn begin_task(&mut self, token: Token, name: String, replies: &Replies) {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let task_id = self.next_id;
        self.shared
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                task_id,
                ActiveTask {
                    opening: token.opening(),
                    inhibit_fd: None,
                },
            );
        let job = BeginTaskJob {
            token,
            task_id,
            name,
            replies: replies.clone(),
        };
        if self
            .task_sender()
            .and_then(|tx| tx.send(job).ok())
            .is_none()
        {
            // Worker unavailable: complete without inhibitor rather than blocking the turn thread.
            replies.give_service(
                token,
                ServiceReply::LifeTask(Ok(LifeTaskReply {
                    task_id,
                    remaining_ms: None,
                })),
            );
        }
    }

    fn end_task(&mut self, opening: u64, task_id: u64) {
        let mut tasks = self.shared.tasks.lock().unwrap_or_else(|e| e.into_inner());
        if tasks.get(&task_id).is_some_and(|t| t.opening == opening) {
            tasks.remove(&task_id);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.shared
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, t| t.opening != opening);
    }
}

unsafe extern "C" fn on_prepare_for_sleep(
    _conn: *mut c_void,
    _sender: *const c_char,
    _path: *const c_char,
    _iface: *const c_char,
    _signal: *const c_char,
    parameters: *mut c_void,
    user_data: *mut c_void,
) {
    if parameters.is_null() || user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*user_data.cast::<(GioDbusApi, Arc<SharedLifeState>)>() };
    let api = ctx.0;
    let starting = unsafe {
        if (api.g_variant_n_children)(parameters) < 1 {
            return;
        }
        let child = (api.g_variant_get_child_value)(parameters, 0);
        let v = (api.g_variant_get_boolean)(child) != 0;
        (api.g_variant_unref)(child);
        v
    };
    if starting {
        let expiring: Vec<(u64, u64)> = ctx
            .1
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(&id, t)| (t.opening, id))
            .collect();
        for (opening, task_id) in expiring {
            ctx.1.replies.push_life(
                Some(opening),
                LifeEvent {
                    kind: abi::life_kind::TASK_EXPIRING,
                    task_id,
                },
            );
        }
        ctx.1.replies.push_life(
            None,
            LifeEvent {
                kind: abi::life_kind::BACKGROUND,
                task_id: 0,
            },
        );
    } else {
        ctx.1.replies.push_life(
            None,
            LifeEvent {
                kind: abi::life_kind::FOREGROUND,
                task_id: 0,
            },
        );
    }
}

unsafe extern "C" fn destroy_signal_ctx(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<(GioDbusApi, Arc<SharedLifeState>)>()) });
    }
}

fn start_logind_monitor(
    shared: Arc<SharedLifeState>,
    bus_override: Option<String>,
) -> Option<LoopHandle> {
    let api = GioDbusApi::load().ok()?;
    let cancellable = unsafe { (api.g_cancellable_new)() };
    if cancellable.is_null() {
        return None;
    }
    let worker_cancel = SendPtr(unsafe { (api.g_object_ref)(cancellable) });
    let control = Arc::new(Mutex::new(MonitorControl {
        quit_requested: false,
        cancellable: Some((api, SendPtr(cancellable))),
        ctx_loop: None,
    }));
    let worker_ctrl = control.clone();
    let thread = thread::Builder::new()
        .name("exact-linux-life".into())
        .spawn(move || unsafe {
            let cancel_ptr = worker_cancel.0;
            let ctx = (api.g_main_context_new)();
            (api.g_main_context_push_thread_default)(ctx);
            let main_loop = (api.g_main_loop_new)(ctx, 0);
            let conn_res = connect_bus_cancellable(
                api,
                G_BUS_TYPE_SYSTEM,
                bus_override.as_deref(),
                cancel_ptr,
            );
            let Ok((conn, close_conn)) = conn_res else {
                let mut st = worker_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((a, p)) = st.cancellable.take() {
                    (a.g_object_unref)(p.0);
                }
                drop(st);
                (api.g_object_unref)(cancel_ptr);
                (api.g_main_loop_unref)(main_loop);
                (api.g_main_context_pop_thread_default)(ctx);
                (api.g_main_context_unref)(ctx);
                return;
            };
            let cb_data = Box::into_raw(Box::new((api, shared))).cast::<c_void>();
            let sub_id = (api.g_dbus_connection_signal_subscribe)(
                conn,
                c"org.freedesktop.login1".as_ptr(),
                c"org.freedesktop.login1.Manager".as_ptr(),
                c"PrepareForSleep".as_ptr(),
                c"/org/freedesktop/login1".as_ptr(),
                ptr::null(),
                G_DBUS_SIGNAL_FLAGS_NONE,
                Some(on_prepare_for_sleep),
                cb_data,
                Some(destroy_signal_ctx),
            );
            let should_run = {
                let mut st = worker_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                if st.quit_requested {
                    false
                } else {
                    st.ctx_loop = Some((api, SendPtr(ctx), SendPtr(main_loop)));
                    true
                }
            };
            if should_run {
                (api.g_main_loop_run)(main_loop);
            }
            {
                let mut st = worker_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                st.ctx_loop = None;
                if let Some((a, p)) = st.cancellable.take() {
                    (a.g_object_unref)(p.0);
                }
            }
            if sub_id != 0 {
                (api.g_dbus_connection_signal_unsubscribe)(conn, sub_id);
            }
            if close_conn {
                let _ = (api.g_dbus_connection_close_sync)(conn, ptr::null_mut(), ptr::null_mut());
            }
            (api.g_object_unref)(conn);
            (api.g_object_unref)(cancel_ptr);
            (api.g_main_loop_unref)(main_loop);
            (api.g_main_context_pop_thread_default)(ctx);
            (api.g_main_context_unref)(ctx);
        })
        .ok();
    match thread {
        Some(handle) => Some(LoopHandle {
            control,
            thread: Some(handle),
        }),
        None => {
            unsafe {
                let mut st = control.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((a, p)) = st.cancellable.take() {
                    (a.g_object_unref)(p.0);
                }
                (api.g_object_unref)(worker_cancel.0);
            }
            None
        }
    }
}
