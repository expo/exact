//! Windows lifecycle backend for compiled app code (LLP 1279 step 5d, P12).
//!
//! Creates one per-session invisible `HWND_MESSAGE` window (never visible on any desktop;
//! LLP 1197.001) on a monitor thread for WTS session lock/unlock, suspend/resume, and
//! cooldown-throttled low-memory notifications, plus `PowerCreateRequest` background guards.

use super::DesktopLifePusher;
use exact_library_session::{
    abi, services::LifeBackend, LifeEvent, LifeTaskReply, Replies, ServiceReply, Token,
};
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void},
    ptr,
    sync::{Arc, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

type Hwnd = *mut c_void;
type Handle = *mut c_void;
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
const QS_ALLINPUT: u32 = 0x04FF;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x0000_0102;
const INFINITE: u32 = 0xFFFF_FFFF;
const LOW_MEMORY_COOLDOWN: Duration = Duration::from_secs(5);

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<WndProc>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Handle,
    h_icon: Handle,
    h_cursor: Handle,
    hbr_background: Handle,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: Handle,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: [i32; 2],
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
        ex: u32,
        cls: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: Handle,
        inst: Handle,
        param: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    fn PostMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn MsgWaitForMultipleObjects(
        n: u32,
        handles: *const Handle,
        all: i32,
        ms: u32,
        mask: u32,
    ) -> u32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> Handle;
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
static POWER_FNS: OnceLock<Option<(RegisterPowerFn, UnregisterPowerFn)>> = OnceLock::new();
static MSG_CLASS_ATOM: OnceLock<u16> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn load_power_notify_fns() -> Option<(RegisterPowerFn, UnregisterPowerFn)> {
    *POWER_FNS.get_or_init(|| unsafe {
        let m = LoadLibraryW(to_wide("powrprof.dll").as_ptr());
        if m.is_null() {
            return None;
        }
        let r = GetProcAddress(m, c"PowerRegisterSuspendResumeNotification".as_ptr());
        let u = GetProcAddress(m, c"PowerUnregisterSuspendResumeNotification".as_ptr());
        (!r.is_null() && !u.is_null()).then(|| (std::mem::transmute(r), std::mem::transmute(u)))
    })
}

fn ensure_message_class(instance: Handle) -> Vec<u16> {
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
            version: 0,
            flags: 1,
            simple_reason_string: wide.as_mut_ptr(),
        };
        let handle = unsafe { PowerCreateRequest(&mut ctx) };
        if handle.is_null() || handle == (-1isize) as Handle {
            return None;
        }
        for kind in [3i32, 1i32] {
            if unsafe { PowerSetRequest(handle, kind) } != 0 {
                return Some(Self { handle, kind });
            }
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
    life_pusher: DesktopLifePusher,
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
        self.life_pusher.set_system_awake(false);
    }
}

unsafe extern "system" fn life_wnd_proc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if raw != 0 {
        let st = &*(raw as *const SharedWinLife);
        match (msg, wp) {
            (WM_POWERBROADCAST, PBT_APMSUSPEND) => {
                st.emit_suspend();
                return 1;
            }
            (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) => {
                st.life_pusher.set_system_awake(true);
                return 1;
            }
            (
                WM_WTSSESSION_CHANGE,
                WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT,
            ) => {
                st.life_pusher.set_session_unlocked(false);
                return 0;
            }
            (
                WM_WTSSESSION_CHANGE,
                WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT,
            ) => {
                st.life_pusher.set_session_unlocked(true);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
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

/// Removes `low_mem` from `MsgWaitForMultipleObjects` for `cooldown` after each report so a
/// continuously signalled low-memory handle never busy-spins the monitor thread (B.9).
unsafe fn run_life_wait_loop(
    low_mem: Handle,
    cooldown: Duration,
    mut on_low_mem: impl FnMut(),
) -> u64 {
    let mut msg: Msg = std::mem::zeroed();
    let mut resume_at: Option<Instant> = None;
    let mut wait_calls = 0u64;
    'outer: loop {
        while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, 1) != 0 {
            if msg.message == WM_QUIT {
                break 'outer;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let now = Instant::now();
        let (wait_low, timeout_ms) = if low_mem.is_null() {
            (false, INFINITE)
        } else if let Some(at) = resume_at {
            if now >= at {
                resume_at = None;
                (true, INFINITE)
            } else {
                let ms = (at
                    .saturating_duration_since(now)
                    .as_millis()
                    .min(u128::from(INFINITE - 1)) as u32)
                    .max(1);
                (false, ms)
            }
        } else {
            (true, INFINITE)
        };
        wait_calls += 1;
        let wait = if wait_low {
            MsgWaitForMultipleObjects(1, &low_mem, 0, timeout_ms, QS_ALLINPUT)
        } else {
            MsgWaitForMultipleObjects(0, ptr::null(), 0, timeout_ms, QS_ALLINPUT)
        };
        if wait_low && wait == WAIT_OBJECT_0 {
            resume_at = Some(Instant::now() + cooldown);
            on_low_mem();
        } else if wait == WAIT_TIMEOUT {
            resume_at = None;
        }
    }
    wait_calls
}

fn start_windows_life_monitor(shared: Arc<SharedWinLife>) -> Option<MonitorThread> {
    let (tx, rx) = std::sync::mpsc::channel::<isize>();
    let handle = thread::Builder::new()
        .name("exact-win-life".into())
        .spawn(move || unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let cls = ensure_message_class(inst);
            let title = to_wide("ExactLifeMonitor");
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                inst,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                let _ = tx.send(0);
                return;
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Arc::as_ptr(&shared) as isize);
            let wts_ok = WTSRegisterSessionNotification(hwnd, 0) != 0;
            let mut power_reg = ptr::null_mut();
            let power_fns = load_power_notify_fns();
            if let Some((reg, _)) = power_fns {
                let _ = reg(0, hwnd, &mut power_reg);
            }
            let low_mem = CreateMemoryResourceNotification(0);
            let _ = tx.send(hwnd as isize);
            let _ = run_life_wait_loop(low_mem, LOW_MEMORY_COOLDOWN, || {
                shared.life_pusher.push_event(
                    None,
                    LifeEvent {
                        kind: abi::life_kind::MEMORY_WARNING,
                        task_id: 0,
                    },
                );
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if !low_mem.is_null() {
                CloseHandle(low_mem);
            }
            if let Some((_, unreg)) = power_fns {
                if !power_reg.is_null() {
                    let _ = unreg(power_reg);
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

/// Per-session Windows lifecycle backend (P12).
pub struct WindowsLifeBackend {
    app_id: String,
    shared: Arc<SharedWinLife>,
    next_id: u64,
    monitor: Option<MonitorThread>,
}

impl WindowsLifeBackend {
    pub fn new(app_id: String, replies: Replies, life_pusher: DesktopLifePusher) -> Self {
        let shared = Arc::new(SharedWinLife {
            tasks: Mutex::default(),
            replies,
            life_pusher,
        });
        let monitor = start_windows_life_monitor(shared.clone());
        Self {
            app_id,
            shared,
            next_id: 0,
            monitor,
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateEventW(a: *mut c_void, manual: i32, init: i32, name: *const u16) -> Handle;
        fn GetCurrentThreadId() -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostThreadMessageW(tid: u32, msg: u32, wp: usize, lp: isize) -> i32;
    }

    #[test]
    fn b9_signalled_low_mem_event_does_not_busy_spin() {
        let ev = unsafe { CreateEventW(ptr::null_mut(), 1, 1, ptr::null()) };
        assert!(!ev.is_null());
        let (ev_raw, emitted) = (ev as usize, Arc::new(AtomicUsize::new(0)));
        let emitted_w = emitted.clone();
        let (tid_tx, tid_rx) = std::sync::mpsc::channel::<u32>();
        let handle = thread::spawn(move || unsafe {
            let mut msg: Msg = std::mem::zeroed();
            let _ = PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, 0);
            let _ = tid_tx.send(GetCurrentThreadId());
            run_life_wait_loop(ev_raw as Handle, Duration::from_millis(250), || {
                emitted_w.fetch_add(1, Ordering::SeqCst);
            })
        });
        let tid = tid_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(120));
        unsafe {
            assert_ne!(PostThreadMessageW(tid, WM_QUIT, 0, 0), 0);
        }
        let wait_calls = handle.join().unwrap();
        unsafe {
            CloseHandle(ev);
        }
        assert_eq!(emitted.load(Ordering::SeqCst), 1);
        assert!(
            wait_calls <= 4,
            "low-memory handle busy-spun ({wait_calls} wait calls in 120 ms)"
        );
    }
}
