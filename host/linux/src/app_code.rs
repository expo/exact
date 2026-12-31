//! Shared desktop runtime for compiled app code (`app.rs`, `app.c`, LLP 1279), used by both Linux
//! and Windows hosts over `exact_library_session::Libraries`.
use crate::answer::{Answer, Mail, Mailbox};
use crate::host::Calls;
use exact_engine_api::{Call, CallFailure, Reply};
pub use exact_library_session::{
    abi, PackageCallRequest, PackageEvent, PackageReply, PackageSubscribeRequest, Replies,
    ServiceError, ServiceReply, Token,
};
use exact_library_session::{
    services::{PackageBackend, PlatformMainBackend, ServiceBundle},
    AppLibraries, Libraries, Library, MainClosure, NoNetwork, Services, StreamNotice,
    StreamSampleData,
};
use exact_plan::{Plan, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Weak,
    },
};

/// Mail produced by compiled app-code streams and `EXACT_REFRESH` wakes (LLP 1279 step 5c).
pub(crate) enum CompiledMail {
    StreamOpened {
        call: u64,
        lossless: bool,
    },
    StreamSample {
        call: u64,
        sequence: u64,
        sample: StreamSampleData,
    },
    StreamEnded {
        call: u64,
    },
    StreamFailed {
        call: u64,
        failure: CallFailure,
    },
    Refresh(Vec<String>),
}

impl CompiledMail {
    pub(crate) fn streamed(&self) -> bool {
        matches!(self, Self::StreamSample { .. })
    }
}

/// Completion callback for a single `exact_app::platform::main_thread` closure.
pub type DesktopPlatformMainDone = Box<dyn FnOnce(Result<(), ServiceError>) + Send>;

/// Hook installed by GTK (Linux) or Win32 (Windows) to run a closure on the window's UI thread
/// with live borrowed OS handles.
pub type DesktopPlatformMainHook = Arc<dyn Fn(MainClosure, DesktopPlatformMainDone) + Send + Sync>;

/// Drop guard guaranteeing every queued `MainClosure` completes exactly once even if the host
/// event loop exits before draining its pending callbacks.
pub struct PendingMainClosure {
    inner: Option<(MainClosure, DesktopPlatformMainDone)>,
}

impl PendingMainClosure {
    pub fn new(closure: MainClosure, done: DesktopPlatformMainDone) -> Self {
        Self {
            inner: Some((closure, done)),
        }
    }

    pub fn run(mut self, handles: &abi::PlatformHandles) {
        if let Some((closure, done)) = self.inner.take() {
            closure.run_with(handles);
            done(Ok(()));
        }
    }

    /// Runs the closure on the Win32 UI thread with a borrowed live `HWND`.
    pub fn run_windows(self, hwnd: *mut std::ffi::c_void) {
        let mut handles = abi::PlatformHandles::empty(abi::platform_kind::WINDOWS);
        handles.windows_hwnd = hwnd;
        self.run(&handles);
    }

    pub fn cancel(mut self, message: &'static str) {
        if let Some((closure, done)) = self.inner.take() {
            drop(closure);
            done(Err(ServiceError::new("E_CANCELLED", message)));
        }
    }
}

impl Drop for PendingMainClosure {
    fn drop(&mut self) {
        if let Some((closure, done)) = self.inner.take() {
            drop(closure);
            done(Err(ServiceError::new("E_CANCELLED", "window closed")));
        }
    }
}

/// Late-bound per-session slot for the desktop UI-thread platform-handles hook (P12).
type DesktopPlatformMainSlot = Arc<Mutex<Option<DesktopPlatformMainHook>>>;

struct DesktopPlatformMainBackend {
    slot: DesktopPlatformMainSlot,
}

impl PlatformMainBackend for DesktopPlatformMainBackend {
    fn run_main(&mut self, token: Token, closure: MainClosure, replies: &Replies) {
        let hook = self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(hook) = hook {
            let replies = replies.clone();
            hook(
                closure,
                Box::new(move |res| {
                    replies.give_service(token, ServiceReply::PlatformMain(res));
                }),
            );
        } else {
            let kind = if cfg!(windows) {
                abi::platform_kind::WINDOWS
            } else {
                abi::platform_kind::LINUX
            };
            let handles = abi::PlatformHandles::empty(kind);
            closure.run_with(&handles);
            replies.give_service(token, ServiceReply::PlatformMain(Ok(())));
        }
    }

    fn stop(&mut self, _: Token) {}
    fn close_opening(&mut self, _: u64) {}
}

/// Session-owned bridge forwarding compiled-code package calls and streams into the host's
/// linked module `Gate` (P11: same provider implementation, zero JS engine).
pub trait DesktopPackageHost: Send + Sync {
    fn call(&self, token: Token, req: PackageCallRequest, replies: &Replies);
    fn stop(&self, token: Token);
    fn subscribe(&self, opening: u64, sub_id: u64, req: PackageSubscribeRequest, replies: &Replies);
    fn unsubscribe(&self, opening: u64, sub_id: u64);
    fn close_opening(&self, opening: u64);
}

type DesktopPackageSlot = Arc<Mutex<Option<Arc<dyn DesktopPackageHost>>>>;

struct DesktopPackageBackend {
    slot: DesktopPackageSlot,
}

impl PackageBackend for DesktopPackageBackend {
    fn call(&mut self, token: Token, req: PackageCallRequest, replies: &Replies) {
        let host = self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(host) = host {
            host.call(token, req, replies);
        } else {
            replies.give_service(
                token,
                ServiceReply::Package(Err(ServiceError::new(
                    "E_UNAVAILABLE",
                    format!(
                        "package `{}.{}` is not linked into this desktop host",
                        req.package, req.operation
                    ),
                ))),
            );
        }
    }

    fn stop(&mut self, token: Token) {
        if let Some(host) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            host.stop(token);
        }
    }

    fn subscribe(
        &mut self,
        opening: u64,
        _call: u64,
        sub_id: u64,
        req: PackageSubscribeRequest,
        replies: &Replies,
    ) {
        let host = self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(host) = host {
            host.subscribe(opening, sub_id, req, replies);
        } else {
            replies.push_package_event(
                opening,
                exact_library_session::PackageEvent {
                    sub_id,
                    kind: abi::pkg_event::ERROR,
                    payload: Vec::new(),
                    views: Vec::new(),
                    error: Some(ServiceError::new(
                        "E_UNAVAILABLE",
                        format!(
                            "package stream `{}.{}` is not linked into this desktop host",
                            req.package, req.event
                        ),
                    )),
                },
            );
        }
    }

    fn unsubscribe(&mut self, opening: u64, sub_id: u64) {
        if let Some(host) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            host.unsubscribe(opening, sub_id);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        if let Some(host) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            host.close_opening(opening);
        }
    }
}

fn compose_desktop_services<H: Services>(
    http: H,
    replies: Replies,
    platform_main: DesktopPlatformMainSlot,
    package_host: DesktopPackageSlot,
) -> ServiceBundle<H> {
    ServiceBundle::new(http, replies)
        .with_platform_main(DesktopPlatformMainBackend {
            slot: platform_main,
        })
        .with_packages(DesktopPackageBackend { slot: package_host })
}

/// Exported C symbol returning the static `AppLibraries` table in a desktop app-code library.
const ENTRY_SYMBOL: &std::ffi::CStr = c"exact_app_libraries";

/// Verifies `path` against `expected` SHA-256 without loading or executing any code in it.
/// On Windows, keeps the file open with read-only sharing so nothing can swap it before load.
pub fn verify_file(path: &Path, expected: [u8; 32]) -> Result<File, String> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ
    }
    let mut file = options
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).map_err(|e| format!("{}: {e}", path.display()))?;
    if hash.finalize()[..] != expected {
        return Err(format!(
            "{} belongs to another build. Build the app again.",
            path.display()
        ));
    }
    Ok(file)
}

/// Loads `exact_app_libraries` from a verified shared library. The handle stays loaded for the
/// lifetime of the process because library threads may outlive one session.
fn load_entry(path: &Path) -> Result<&'static AppLibraries, String> {
    type EntryFn = unsafe extern "C" fn() -> *const AppLibraries;

    #[cfg(windows)]
    let ptr: *const AppLibraries = {
        use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr};
        type Handle = *mut c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryExW(file: *const u16, reserved: Handle, flags: u32) -> Handle;
            fn GetProcAddress(library: Handle, name: *const std::ffi::c_char) -> Handle;
        }
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let found = |p: Handle, what: &str| {
            if p.is_null() {
                Err(format!(
                    "{what} ({}): {}",
                    path.display(),
                    io::Error::last_os_error()
                ))
            } else {
                Ok(p)
            }
        };
        // SAFETY: The host verified this DLL against its package SHA-256 (or a test just built it).
        // `LOAD_LIBRARY_SEARCH_SYSTEM32` restricts dependencies to Windows system DLLs.
        unsafe {
            let handle = found(
                LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32),
                "LoadLibraryExW",
            )?;
            let sym = found(
                GetProcAddress(handle, ENTRY_SYMBOL.as_ptr()),
                "GetProcAddress(exact_app_libraries)",
            )?;
            let entry: EntryFn = std::mem::transmute(sym);
            entry()
        }
    };

    #[cfg(not(windows))]
    let ptr: *const AppLibraries = {
        use std::ffi::{c_char, c_int, c_void, CStr, CString};
        unsafe extern "C" {
            fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
            fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
            fn dlerror() -> *const c_char;
        }
        const RTLD_NOW: c_int = 2;
        let found = |p: *mut c_void, what: &str| {
            if !p.is_null() {
                return Ok(p);
            }
            // SAFETY: `dlerror` returns a thread-local NUL-terminated string until the next call.
            let reason = unsafe { dlerror().as_ref().map(|s| CStr::from_ptr(s)) };
            let detail = reason.map_or_else(
                || "the system gave no reason".to_owned(),
                |s| s.to_string_lossy().into_owned(),
            );
            Err(format!("{what} ({}): {detail}", path.display()))
        };
        let c_path =
            CString::new(path.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: The host verified this shared library against its package SHA-256 (or a test
        // just built it), and it exports `exact_app_libraries` with this signature.
        unsafe {
            let handle = found(dlopen(c_path.as_ptr(), RTLD_NOW), "dlopen")?;
            let sym = found(
                dlsym(handle, ENTRY_SYMBOL.as_ptr()),
                "dlsym(exact_app_libraries)",
            )?;
            let entry: EntryFn = std::mem::transmute(sym);
            entry()
        }
    };

    if ptr.is_null() {
        return Err(format!(
            "{} returned null from exact_app_libraries",
            path.display()
        ));
    }
    // SAFETY: `entry.c` returns a pointer to static storage valid for the process lifetime.
    Ok(unsafe { &*ptr })
}

struct CallSlot {
    key: u64,
    cancelled: AtomicBool,
    stream_opened: AtomicBool,
    answer: Option<Answer>,
}

impl Drop for CallSlot {
    fn drop(&mut self) {
        if self.cancelled.load(Ordering::Relaxed) || self.stream_opened.load(Ordering::Relaxed) {
            if let Some(answer) = self.answer.take() {
                answer.discard();
            }
        }
    }
}

/// Session-owned compiled app-code carrier shared by Linux and Windows.
pub struct AppCode {
    libraries: Libraries<CallSlot>,
    mailbox: Arc<Mutex<Weak<Mailbox>>>,
    platform_main: DesktopPlatformMainSlot,
    package_host: DesktopPackageSlot,
    dev_nav: Option<std::path::PathBuf>,
    _file: Option<File>,
}

// `AppCode` is owned by one session; panics never cross its boundary.
impl std::panic::UnwindSafe for AppCode {}

impl AppCode {
    /// Opens a compiled app-code shared library beside the host executable (or package).
    /// When `expected` is `Some`, verifies the file's SHA-256 before loading it.
    pub fn open_file(
        path: &Path,
        expected: Option<[u8; 32]>,
        plan: &Plan,
        http: bool,
    ) -> Result<Self, String> {
        let file = expected.map(|sha| verify_file(path, sha)).transpose()?;
        let app = load_entry(path)?;
        let mut opened = Self::open_linked(app, plan, http)?;
        opened._file = file;
        Ok(opened)
    }

    /// Opens compiled app libraries from a static [`AppLibraries`] table.
    pub fn open_linked(
        app: &'static AppLibraries,
        plan: &Plan,
        http: bool,
    ) -> Result<Self, String> {
        let mailbox: Arc<Mutex<Weak<Mailbox>>> = Arc::default();
        let platform_main: DesktopPlatformMainSlot = Arc::default();
        let package_host: DesktopPackageSlot = Arc::default();
        let wake_target = mailbox.clone();
        let mut libraries = Libraries::new(move || {
            let weak = wake_target
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Some(mb) = weak.upgrade() {
                mb.wake();
            }
        });
        if http {
            #[cfg(feature = "app-code-http")]
            {
                let make_client: Arc<exact_library_session::network::MakeClient> =
                    Arc::new(crate::library_http::open_client);
                // SAFETY: `app` points to static storage from `entry.c` or `AppLibraries::linked`.
                unsafe {
                    libraries.install(app, &abi::Platform::NONE, |grants| {
                        let (net_factory, close) = exact_library_session::network::Network::new(
                            grants,
                            make_client.clone(),
                        )?;
                        let pm = platform_main.clone();
                        let pkg = package_host.clone();
                        Ok((
                            move |replies: Replies| {
                                compose_desktop_services(
                                    net_factory(replies.clone()),
                                    replies,
                                    pm,
                                    pkg,
                                )
                            },
                            close,
                        ))
                    })?;
                }
            }
            #[cfg(not(feature = "app-code-http"))]
            {
                return Err(
                    "This host was built without HTTP support for compiled app code.".into(),
                );
            }
        } else {
            // SAFETY: `app` points to static storage from `entry.c` or `AppLibraries::linked`.
            unsafe {
                libraries.install(app, &abi::Platform::NONE, |_| {
                    let pm = platform_main.clone();
                    let pkg = package_host.clone();
                    Ok((
                        move |replies: Replies| {
                            compose_desktop_services(NoNetwork(replies.clone()), replies, pm, pkg)
                        },
                        (),
                    ))
                })?;
            }
        }
        libraries.set_plan(plan);
        Ok(Self {
            libraries,
            mailbox,
            platform_main,
            package_host,
            dev_nav: None,
            _file: None,
        })
    }

    /// Installs the UI-thread platform-handles hook for this session's window.
    pub fn attach_platform_main(&self, hook: DesktopPlatformMainHook) {
        *self.platform_main.lock().unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    /// Connects this session's linked module `Gate` so compiled code can invoke device packages.
    pub fn set_package_host(&self, host: Arc<dyn DesktopPackageHost>) {
        *self.package_host.lock().unwrap_or_else(|e| e.into_inner()) = Some(host);
    }

    /// Persist and restore the router snapshot in `dir` across `exact dev` restarts.
    pub fn with_dev_nav(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.dev_nav = dir;
        self
    }

    pub fn dev_nav_dir(&self) -> Option<&Path> {
        self.dev_nav.as_deref()
    }

    /// Whether a compiled library owns the declared source `name`.
    pub fn answers(&self, name: &str) -> bool {
        self.libraries.owner(name).is_some()
    }

    /// Clones of the opened libraries, for sharing direct functions (`exact:app`, `exact:table`)
    /// with `app.ts`.
    pub fn libraries(&self) -> Vec<Library> {
        self.libraries.libraries()
    }

    /// Dispatches a call from raw plan bytes when a compiled library owns `source`, returning
    /// `Some(answer)` otherwise so another carrier (such as `app.ts`) can answer it.
    pub fn dispatch_bytes(&mut self, source: &str, args: &[u8], answer: Answer) -> Option<Answer> {
        if self.libraries.owner(source).is_none() {
            return Some(answer);
        }
        {
            let mut slot = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
            if slot.strong_count() == 0 {
                *slot = Arc::downgrade(answer.mailbox());
            }
        }
        let slot = CallSlot {
            key: answer.key(),
            cancelled: AtomicBool::new(false),
            stream_opened: AtomicBool::new(false),
            answer: Some(answer),
        };
        let mut calls = vec![Call {
            source: source.to_owned(),
            target: String::new(),
            args: args.to_vec(),
            capability: slot,
        }];
        self.libraries.take(&mut calls, |c| c.key);
        None
    }

    pub fn cancel_call(&mut self, key: u64) {
        self.libraries.retain(|slot| {
            if slot.key == key {
                slot.cancelled.store(true, Ordering::Relaxed);
                false
            } else {
                true
            }
        });
    }

    pub fn drain_answers(&mut self) {
        let mailbox = self
            .mailbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .upgrade();
        for (mut slot, reply) in self.libraries.answers() {
            let Some(answer) = slot.answer.take() else {
                continue;
            };
            match reply {
                Reply::Called(result) => answer.complete_quiet(result),
                Reply::CalledTable(table) => answer.complete_table_quiet(table),
                _ => {}
            }
        }
        if let Some(mb) = mailbox {
            self.libraries.drain_streams(true, |notice| match notice {
                StreamNotice::Opened { cap, lossless } => {
                    cap.stream_opened.store(true, Ordering::Relaxed);
                    mb.put_quiet(Mail::Compiled(CompiledMail::StreamOpened {
                        call: cap.key,
                        lossless,
                    }));
                }
                StreamNotice::Sample {
                    cap,
                    sequence,
                    sample,
                } => {
                    mb.put_quiet(Mail::Compiled(CompiledMail::StreamSample {
                        call: cap.key,
                        sequence,
                        sample,
                    }));
                }
                StreamNotice::Ended { cap } => {
                    mb.put_quiet(Mail::Compiled(CompiledMail::StreamEnded { call: cap.key }));
                }
                StreamNotice::Failed { cap, failure } => {
                    mb.put_quiet(Mail::Compiled(CompiledMail::StreamFailed {
                        call: cap.key,
                        failure,
                    }));
                }
            });
            let refreshes = self.libraries.take_refreshes();
            if !refreshes.is_empty() {
                mb.put_quiet(Mail::Compiled(CompiledMail::Refresh(refreshes)));
            }
        }
    }
}

impl Calls for AppCode {
    fn cancellable() -> bool {
        true
    }

    fn cancel(&mut self, key: u64) {
        self.cancel_call(key);
    }

    fn call_bytes(&mut self, source: &str, args: &[u8], answer: Answer) -> Option<Answer> {
        self.dispatch_bytes(source, args, answer)
    }

    fn poll(&mut self) {
        self.drain_answers();
    }

    fn dev_nav_dir(&self) -> Option<&Path> {
        self.dev_nav.as_deref()
    }

    fn attach_platform_main(&self, hook: DesktopPlatformMainHook) {
        self.attach_platform_main(hook);
    }

    fn call(&mut self, source: &str, _args: &[Value], answer: Answer) {
        answer.give(Err(format!("No compiled app source named `{source}`")));
    }
}

/// Combined carrier when both compiled app code (`app.rs`/`app.c`) and `app.ts` are present.
#[cfg(feature = "app-code-direct")]
pub struct ScriptWithAppCode<S: crate::worker::Requests = ()> {
    pub app_code: AppCode,
    pub script: crate::worker::Worker<false, S>,
}

#[cfg(feature = "app-code-direct")]
impl<S: crate::worker::Requests> std::panic::UnwindSafe for ScriptWithAppCode<S> {}

#[cfg(feature = "app-code-direct")]
impl<S: crate::worker::Requests> ScriptWithAppCode<S> {
    pub fn open(app_code: AppCode, plan: Plan, module: Vec<u8>, files: S) -> Result<Self, String> {
        let libs = app_code.libraries();
        let script = crate::worker::Worker::<false, S>::open_with_libraries(
            plan, module, None, files, libs,
        )?;
        Ok(Self { app_code, script })
    }
}

#[cfg(feature = "app-code-direct")]
impl<S: crate::worker::Requests> Calls for ScriptWithAppCode<S> {
    fn cancellable() -> bool {
        true
    }

    fn cancel(&mut self, key: u64) {
        self.app_code.cancel_call(key);
        self.script.cancel(key);
    }

    fn call_bytes(&mut self, source: &str, args: &[u8], answer: Answer) -> Option<Answer> {
        self.app_code.dispatch_bytes(source, args, answer)
    }

    fn poll(&mut self) {
        self.app_code.drain_answers();
    }

    fn dev_nav_dir(&self) -> Option<&Path> {
        self.app_code.dev_nav_dir()
    }

    fn attach_platform_main(&self, hook: DesktopPlatformMainHook) {
        self.app_code.attach_platform_main(hook);
    }

    #[cfg(feature = "app-http")]
    fn picked(&self, name: &str, copy: &Arc<File>, bytes: std::ops::Range<u64>) {
        self.script.picked(name, copy, bytes);
    }

    #[cfg(feature = "app-http")]
    fn revoke_files(&self) {
        self.script.revoke_files();
    }

    fn call(&mut self, source: &str, args: &[Value], answer: Answer) {
        self.script.call(source, args, answer);
    }
}

/// Dev-only navigation snapshot persistence so `exact dev` restarts restore the current screen.
const DEV_NAV_FILE: &str = "dev-nav.bin";

pub fn read_dev_nav(dir: &Path) -> Option<Vec<u8>> {
    std::fs::read(dir.join(DEV_NAV_FILE)).ok()
}

pub fn write_dev_nav(dir: &Path, bytes: &[u8]) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join("dev-nav.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join(DEV_NAV_FILE));
    }
}

impl<
        C: Calls,
        H: crate::host::Http,
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    > crate::Host<C, H, DATA, EDITS, ROUTES, SELECT>
{
    pub fn export_nav_snapshot(&self) -> Option<Vec<u8>> {
        self.engine.export_nav_snapshot()
    }

    pub fn restore_nav_snapshot(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.engine.restore_nav_snapshot(bytes)?;
        self.settle()
    }
}

const _: fn() = || {
    fn assert_send<T: Send + std::panic::UnwindSafe>() {}
    assert_send::<AppCode>();
};
