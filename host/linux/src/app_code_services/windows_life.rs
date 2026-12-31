//! Windows lifecycle backend for compiled app code (LLP 1279 step 5d, P12).
//!
//! Creates one per-session invisible `HWND_MESSAGE` window (never visible on any desktop;
//! LLP 1197.001) on a dedicated monitor thread receiving:
//! - Session lock/unlock/disconnect/connect (`WTSRegisterSessionNotification`, `WM_WTSSESSION_CHANGE`)
//! - Suspend/resume notifications (`PowerRegisterSuspendResumeNotification`, `WM_POWERBROADCAST`)
//! - Low-memory pressure (`CreateMemoryResourceNotification` via `MsgWaitForMultipleObjects`)
//!
//! `begin_background_task` acquires a Windows `PowerCreateRequest` (`PowerRequestExecutionRequired`)
//! handle so the system delays idle sleep while bounded work finishes, releasing it on `end_task`
//! or session close.

use exact_library_session::{
    abi, services::LifeBackend, LifeEvent, LifeTaskReply, Replies, ServiceReply, Token,
};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    ptr,
    sync::{Arc, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Hwnd = *mut c_void;
type Handle = *mut c_void;
type Hinstance = *mut c_void;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

const HWND_MESSAGE: Hwnd = (-3isize) as Hwnd;
const GWLP_USERDATA: i32 = -21;
const WM_QUIT: u32 = 0x0012;
const WM_POWERBROADCAST: u32 = 0x0218;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;

const PBT_APMSUSPEND: usize = 0x0004;
const PBT_APMRESUMESUSPEND: usize = 0x0007;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

const WTS_CONSOLE_CONNECT: usize = 0x1;
const WTS_CONSOLE_DISCONNECT: usize = 0x2;
const WTS_REMOTE_CONNECT: usize = 0x3;
const WTS_REMOTE_DISCONNECT: usize = 0x4;
const WTS_SESSION_LOCK: usize = 0x7;
const WTS_SESSION_UNLOCK: usize = 0x8;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;

const DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0;
const LOW_MEMORY_RESOURCE_NOTIFICATION: i32 = 0;
const QS_ALLINPUT: u32 = 0x04FF;
const WAIT_OBJECT_0: u32 = 0;
const INFINITE: u32 = 0xFFFF_FFFF;

const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;
const POWER_REQUEST_CONTEXT_SIMPLE_STRING: u32 = 1;
const POWER_REQUEST_SYSTEM_REQUIRED: i32 = 1;
const POWER_REQUEST_EXECUTION_REQUIRED: i32 = 3;

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<WndProc>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Handle,
    h_cursor: Handle,
    hbr_background: Handle,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: Handle,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
    l_private: u32,
}

#[repr(C)]
struct ReasonContext {
    version: u32,
    flags: u32,
    simple_reason_string: *mut u16,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Hinstance,
        param: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn PostMessageW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn MsgWaitForMultipleObjects(
        count: u32,
        handles: *const Handle,
        wait_all: i32,
        milliseconds: u32,
        wake_mask: u32,
    ) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const std::ffi::c_char) -> Handle;
    fn CreateMemoryResourceNotification(kind: i32) -> Handle;
    fn PowerCreateRequest(context: *mut ReasonContext) -> Handle;
    fn PowerSetRequest(request: Handle, kind: i32) -> i32;
    fn PowerClearRequest(request: Handle, kind: i32) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "wtsapi32")]
unsafe extern "system" {
    fn WTSRegisterSessionNotification(hwnd: Hwnd, flags: u32) -> i32;
    fn WTSUnRegisterSessionNotification(hwnd: Hwnd) -> i32;
}

type RegisterPowerFn = unsafe extern "system" fn(u32, Handle, *mut Handle) -> u32;
type UnregisterPowerFn = unsafe extern "system" fn(Handle) -> u32;

#[derive(Clone, Copy)]
struct PowerNotifyFns {
    register: RegisterPowerFn,
    unregister: UnregisterPowerFn,
}

static POWER_FNS: OnceLock<Option<PowerNotifyFns>> = OnceLock::new();
static MSG_CLASS_ATOM: OnceLock<u16> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn load_power_notify_fns() -> Option<PowerNotifyFns> {
    *POWER_FNS.get_or_init(|| unsafe {
        let name = to_wide("powrprof.dll");
        let module = LoadLibraryW(name.as_ptr());
        if module.is_null() {
            return None;
        }
        let reg = GetProcAddress(module, c"PowerRegisterSuspendResumeNotification".as_ptr());
        let unreg = GetProcAddress(module, c"PowerUnregisterSuspendResumeNotification".as_ptr());
        if reg.is_null() || unreg.is_null() {
            return None;
        }
        Some(PowerNotifyFns {
            register: std::mem::transmute::<*const c_void, RegisterPowerFn>(reg),
            unregister: std::mem::transmute::<*const c_void, UnregisterPowerFn>(unreg),
        })
    })
}

fn ensure_message_class(instance: Hinstance) -> Vec<u16> {
    let class_name = to_wide("ExactWinLifeMessageWindow");
    let _ = MSG_CLASS_ATOM.get_or_init(|| unsafe {
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(life_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            hbr_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: ptr::null_mut(),
        };
        RegisterClassExW(&wc)
    });
    class_name
}

struct PowerRequestGuard {
    handle: Handle,
    kind: i32,
}

// SAFETY: Win32 power request handles are kernel objects valid across threads.
unsafe impl Send for PowerRequestGuard {}
unsafe impl Sync for PowerRequestGuard {}

impl PowerRequestGuard {
    fn acquire(reason: &str) -> Option<Self> {
        let mut wide = to_wide(if reason.is_empty() {
            "Exact background work"
        } else {
            reason
        });
        let mut ctx = ReasonContext {
            version: POWER_REQUEST_CONTEXT_VERSION,
            flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            simple_reason_string: wide.as_mut_ptr(),
        };
        let handle = unsafe { PowerCreateRequest(&mut ctx) };
        if handle.is_null() || handle == (-1isize) as Handle {
            return None;
        }
        if unsafe { PowerSetRequest(handle, POWER_REQUEST_EXECUTION_REQUIRED) } != 0 {
            return Some(Self {
                handle,
                kind: POWER_REQUEST_EXECUTION_REQUIRED,
            });
        }
        if unsafe { PowerSetRequest(handle, POWER_REQUEST_SYSTEM_REQUIRED) } != 0 {
            return Some(Self {
                handle,
                kind: POWER_REQUEST_SYSTEM_REQUIRED,
            });
        }
        unsafe { CloseHandle(handle) };
        None
    }
}

impl Drop for PowerRequestGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = PowerClearRequest(self.handle, self.kind);
            let _ = CloseHandle(self.handle);
        }
    }
}

struct ActiveTask {
    opening: u64,
    _power: Option<PowerRequestGuard>,
}

struct SharedWinLife {
    tasks: Mutex<BTreeMap<u64, ActiveTask>>,
    replies: Replies,
}

impl SharedWinLife {
    fn emit_suspend(&self) {
        let expiring: Vec<(u64, u64)> = self
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(&id, t)| (t.opening, id))
            .collect();
        for (opening, task_id) in expiring {
            self.replies.push_life(
                Some(opening),
                LifeEvent {
                    kind: abi::life_kind::TASK_EXPIRING,
                    task_id,
                },
            );
        }
        self.replies.push_life(
            None,
            LifeEvent {
                kind: abi::life_kind::BACKGROUND,
                task_id: 0,
            },
        );
    }

    fn emit_resume(&self) {
        self.replies.push_life(
            None,
            LifeEvent {
                kind: abi::life_kind::FOREGROUND,
                task_id: 0,
            },
        );
    }

    fn emit_background(&self) {
        self.replies.push_life(
            None,
            LifeEvent {
                kind: abi::life_kind::BACKGROUND,
                task_id: 0,
            },
        );
    }

    fn emit_low_memory(&self) {
        self.replies.push_life(
            None,
            LifeEvent {
                kind: abi::life_kind::MEMORY_WARNING,
                task_id: 0,
            },
        );
    }
}

unsafe extern "system" fn life_wnd_proc(
    hwnd: Hwnd,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if raw != 0 {
        let state = unsafe { &*(raw as *const SharedWinLife) };
        match msg {
            WM_POWERBROADCAST => match w_param {
                PBT_APMSUSPEND => {
                    state.emit_suspend();
                    return 1;
                }
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                    state.emit_resume();
                    return 1;
                }
                _ => {}
            },
            WM_WTSSESSION_CHANGE => match w_param {
                WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                    state.emit_background();
                    return 0;
                }
                WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => {
                    state.emit_resume();
                    return 0;
                }
                _ => {}
            },
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
}

struct MonitorThread {
    hwnd: isize,
    handle: Option<JoinHandle<()>>,
}

impl Drop for MonitorThread {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe { PostMessageW(self.hwnd as Hwnd, WM_QUIT, 0, 0) };
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn start_windows_life_monitor(shared: Arc<SharedWinLife>) -> Option<MonitorThread> {
    let (tx, rx) = std::sync::mpsc::channel::<isize>();
    let handle = thread::Builder::new()
        .name("exact-win-life".into())
        .spawn(move || unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let class_name = ensure_message_class(instance);
            let title = to_wide("ExactLifeMonitor");
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                instance,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                let _ = tx.send(0);
                return;
            }
            let raw_state = Arc::as_ptr(&shared) as isize;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_state);

            let wts_ok = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0;
            let mut power_reg: Handle = ptr::null_mut();
            let power_fns = load_power_notify_fns();
            if let Some(fns) = power_fns {
                let _ = (fns.register)(DEVICE_NOTIFY_WINDOW_HANDLE, hwnd, &mut power_reg);
            }
            let low_mem = CreateMemoryResourceNotification(LOW_MEMORY_RESOURCE_NOTIFICATION);
            let _ = tx.send(hwnd as isize);

            const PM_REMOVE: u32 = 1;
            let mut msg: Msg = std::mem::zeroed();
            let mut last_low_mem: Option<Instant> = None;
            'outer: loop {
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        break 'outer;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let wait = if !low_mem.is_null() {
                    let handles = [low_mem];
                    MsgWaitForMultipleObjects(1, handles.as_ptr(), 0, INFINITE, QS_ALLINPUT)
                } else {
                    MsgWaitForMultipleObjects(0, ptr::null(), 0, INFINITE, QS_ALLINPUT)
                };
                if !low_mem.is_null() && wait == WAIT_OBJECT_0 {
                    let should_emit =
                        last_low_mem.is_none_or(|t| t.elapsed() >= Duration::from_secs(5));
                    if should_emit {
                        last_low_mem = Some(Instant::now());
                        shared.emit_low_memory();
                    }
                }
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if !low_mem.is_null() {
                CloseHandle(low_mem);
            }
            if let Some(fns) = power_fns {
                if !power_reg.is_null() {
                    let _ = (fns.unregister)(power_reg);
                }
            }
            if wts_ok {
                let _ = WTSUnRegisterSessionNotification(hwnd);
            }
            let _ = DestroyWindow(hwnd);
        })
        .ok()?;
    let hwnd = rx.recv().ok().unwrap_or(0);
    if hwnd == 0 {
        let _ = handle.join();
        None
    } else {
        Some(MonitorThread {
            hwnd,
            handle: Some(handle),
        })
    }
}

/// Per-session Windows lifecycle backend (session lock/unlock, suspend/resume, low memory,
/// and `PowerCreateRequest` background execution guard) (P12).
pub struct WindowsLifeBackend {
    app_id: String,
    shared: Arc<SharedWinLife>,
    next_id: u64,
    monitor: Option<MonitorThread>,
}

impl WindowsLifeBackend {
    pub fn new(app_id: String, replies: Replies) -> Self {
        let shared = Arc::new(SharedWinLife {
            tasks: Mutex::new(BTreeMap::new()),
            replies,
        });
        let monitor = start_windows_life_monitor(shared.clone());
        Self {
            app_id,
            shared,
            next_id: 0,
            monitor,
        }
    }

    /// Returns the invisible `HWND_MESSAGE` handle for verifying session/power broadcast delivery.
    pub fn monitor_hwnd(&self) -> Option<isize> {
        self.monitor.as_ref().map(|m| m.hwnd)
    }
}

impl LifeBackend for WindowsLifeBackend {
    fn begin_task(&mut self, token: Token, name: String, replies: &Replies) {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let task_id = self.next_id;
        let reason = if name.is_empty() {
            format!("{} background work", self.app_id)
        } else {
            format!("{}: {name}", self.app_id)
        };
        let power = PowerRequestGuard::acquire(&reason);
        self.shared
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                task_id,
                ActiveTask {
                    opening: token.opening(),
                    _power: power,
                },
            );
        replies.give_service(
            token,
            ServiceReply::LifeTask(Ok(LifeTaskReply {
                task_id,
                remaining_ms: None,
            })),
        );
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
