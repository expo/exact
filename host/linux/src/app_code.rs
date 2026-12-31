//! Shared desktop runtime for compiled app code (`app.rs`, `app.c`, LLP 1279), used by both Linux
//! and Windows hosts over `exact_library_session::Libraries`.
use crate::answer::{Answer, Mailbox};
use crate::host::Calls;
use exact_engine_api::{Call, Reply};
use exact_library_session::{abi, AppLibraries, Libraries, Library, NoNetwork};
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
    answer: Option<Answer>,
}

impl Drop for CallSlot {
    fn drop(&mut self) {
        if self.cancelled.load(Ordering::Relaxed) {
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
    dev_nav: Option<std::path::PathBuf>,
    _file: Option<File>,
    #[cfg(any(
        feature = "app-code-timers",
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files",
        feature = "app-code-background"
    ))]
    life_pusher: crate::app_code_services::DesktopLifePusher,
    #[cfg(feature = "app-code-life")]
    last_active: Option<bool>,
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
        let app_identity = path.to_string_lossy().into_owned();
        let mut opened = Self::open_linked_with_identity(app, plan, http, &app_identity, None)?;
        opened._file = file;
        Ok(opened)
    }

    /// Opens a compiled app-code shared library with explicit desktop service configuration.
    #[cfg(any(
        feature = "app-code-timers",
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files",
        feature = "app-code-background"
    ))]
    pub fn open_file_with_config(
        path: &Path,
        expected: Option<[u8; 32]>,
        plan: &Plan,
        http: bool,
        config: crate::app_code_services::DesktopServiceConfig,
    ) -> Result<Self, String> {
        let file = expected.map(|sha| verify_file(path, sha)).transpose()?;
        let app = load_entry(path)?;
        let app_identity = path.to_string_lossy().into_owned();
        let mut opened =
            Self::open_linked_with_identity(app, plan, http, &app_identity, Some(config))?;
        opened._file = file;
        Ok(opened)
    }

    /// Opens compiled app libraries from a static [`AppLibraries`] table.
    pub fn open_linked(
        app: &'static AppLibraries,
        plan: &Plan,
        http: bool,
    ) -> Result<Self, String> {
        let identity = format!("linked-{}", plan.app_id);
        Self::open_linked_with_identity(app, plan, http, &identity, None)
    }

    /// Opens compiled app libraries from a static [`AppLibraries`] table with explicit desktop
    /// service configuration.
    #[cfg(any(
        feature = "app-code-timers",
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files",
        feature = "app-code-background"
    ))]
    pub fn open_linked_with_config(
        app: &'static AppLibraries,
        plan: &Plan,
        http: bool,
        config: crate::app_code_services::DesktopServiceConfig,
    ) -> Result<Self, String> {
        let identity = format!("linked-{}", plan.app_id);
        Self::open_linked_with_identity(app, plan, http, &identity, Some(config))
    }

    #[cfg(not(any(
        feature = "app-code-timers",
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files",
        feature = "app-code-background"
    )))]
    fn open_linked_with_identity(
        app: &'static AppLibraries,
        plan: &Plan,
        http: bool,
        app_identity: &str,
        _config: Option<()>,
    ) -> Result<Self, String> {
        let mailbox: Arc<Mutex<Weak<Mailbox>>> = Arc::default();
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
                let make_ws: Arc<exact_library_session::sockets::MakeSocketClient> =
                    Arc::new(crate::library_http::open_ws_client);
                let app_dir = crate::library_http::app_state_dir(app_identity);
                let file_root = Some(app_dir.join("private"));
                let transfer_root = app_dir.join("transfers");
                // SAFETY: `app` points to static storage from `entry.c` or `AppLibraries::linked`.
                unsafe {
                    libraries.install(app, &abi::Platform::NONE, |grants| {
                        exact_library_session::sockets::SocketsBackend::validate_grants(grants)?;
                        let transfers = crate::library_http::open_transfers_with_grants(
                            transfer_root.clone(),
                            grants,
                        )
                        .ok();
                        let (make_http, http_closes) =
                            exact_library_session::network::Network::new_with_options(
                                grants,
                                make_client.clone(),
                                file_root.clone(),
                                transfers,
                            )?;
                        let grants_owned = grants.to_owned();
                        let ws_maker = make_ws.clone();
                        let ws_closes_slot: Arc<
                            Mutex<Option<exact_library_session::sockets::SocketCloses>>,
                        > = Arc::default();
                        let ws_closes_keep = ws_closes_slot.clone();
                        let make = move |replies: exact_library_session::Replies| {
                            let base = make_http(replies.clone());
                            let mut bundle = exact_library_session::services::ServiceBundle::new(
                                base,
                                replies.clone(),
                            );
                            if let Ok((backend, ws_closes)) =
                                exact_library_session::sockets::SocketsBackend::new(
                                    &grants_owned,
                                    ws_maker,
                                    replies,
                                )
                            {
                                *ws_closes_keep.lock().unwrap_or_else(|e| e.into_inner()) =
                                    Some(ws_closes);
                                bundle = bundle.with_sockets(backend);
                            }
                            bundle
                        };
                        Ok((make, (http_closes, ws_closes_slot)))
                    })?;
                }
            }
            #[cfg(not(feature = "app-code-http"))]
            {
                let _ = app_identity;
                return Err(
                    "This host was built without HTTP support for compiled app code.".into(),
                );
            }
        } else {
            // SAFETY: `app` points to static storage from `entry.c` or `AppLibraries::linked`.
            unsafe {
                libraries.install(app, &abi::Platform::NONE, |_| Ok((NoNetwork, ())))?;
            }
        }
        libraries.set_plan(plan);
        Ok(Self {
            libraries,
            mailbox,
            dev_nav: None,
            _file: None,
        })
    }

    #[cfg(any(
        feature = "app-code-timers",
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files",
        feature = "app-code-background"
    ))]
    fn open_linked_with_identity(
        app: &'static AppLibraries,
        plan: &Plan,
        http: bool,
        app_identity: &str,
        config: Option<crate::app_code_services::DesktopServiceConfig>,
    ) -> Result<Self, String> {
        let cfg = config.unwrap_or_else(|| {
            let id = if plan.app_id.is_empty() {
                app_identity
            } else {
                plan.app_id.as_str()
            };
            crate::app_code_services::DesktopServiceConfig::new(id, false)
        });
        let life_pusher = cfg.life_pusher.clone();
        let mailbox: Arc<Mutex<Weak<Mailbox>>> = Arc::default();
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
                let make_ws: Arc<exact_library_session::sockets::MakeSocketClient> =
                    Arc::new(crate::library_http::open_ws_client);
                let app_dir = crate::library_http::app_state_dir(app_identity);
                let file_root = Some(app_dir.join("private"));
                let transfer_root = app_dir.join("transfers");
                // SAFETY: `app` points to static storage from `entry.c` or `AppLibraries::linked`.
                unsafe {
                    libraries.install(app, &abi::Platform::NONE, |grants| {
                        exact_library_session::sockets::SocketsBackend::validate_grants(grants)?;
                        let transfers = crate::library_http::open_transfers_with_grants(
                            transfer_root.clone(),
                            grants,
                        )
                        .ok();
                        let (make_http, http_closes) =
                            exact_library_session::network::Network::new_with_options(
                                grants,
                                make_client.clone(),
                                file_root.clone(),
                                transfers,
                            )?;
                        let grants_owned = grants.to_owned();
                        let ws_maker = make_ws.clone();
                        let prepared = crate::app_code_services::prepare_desktop_services(
                            &grants_owned,
                            cfg.clone(),
                        )?;
                        let ws_closes_slot: Arc<
                            Mutex<Option<exact_library_session::sockets::SocketCloses>>,
                        > = Arc::default();
                        let ws_closes_keep = ws_closes_slot.clone();
                        let make = move |replies: exact_library_session::Replies| {
                            let base = make_http(replies.clone());
                            let mut bundle = exact_library_session::services::ServiceBundle::new(
                                base,
                                replies.clone(),
                            );
                            if let Ok((backend, ws_closes)) =
                                exact_library_session::sockets::SocketsBackend::new(
                                    &grants_owned,
                                    ws_maker,
                                    replies.clone(),
                                )
                            {
                                *ws_closes_keep.lock().unwrap_or_else(|e| e.into_inner()) =
                                    Some(ws_closes);
                                bundle = bundle.with_sockets(backend);
                            }
                            prepared.attach(bundle, replies)
                        };
                        Ok((make, (http_closes, ws_closes_slot)))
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
                libraries.install(app, &abi::Platform::NONE, |grants| {
                    let prepared =
                        crate::app_code_services::prepare_desktop_services(grants, cfg.clone())?;
                    let make = move |replies: exact_library_session::Replies| {
                        let bundle = exact_library_session::services::ServiceBundle::new(
                            NoNetwork(replies.clone()),
                            replies.clone(),
                        );
                        prepared.attach(bundle, replies)
                    };
                    Ok((make, ()))
                })?;
            }
        }
        libraries.set_plan(plan);
        Ok(Self {
            libraries,
            mailbox,
            dev_nav: None,
            _file: None,
            life_pusher,
            #[cfg(feature = "app-code-life")]
            last_active: None,
        })
    }

    /// Runs a single declared source headlessly (for `--background <source>` launches without a
    /// window), blocking until the source answers or `timeout` elapses.
    pub fn run_source_blocking(
        &mut self,
        source: &str,
        args: &[u8],
        timeout: std::time::Duration,
    ) -> Result<Value, String> {
        if self.libraries.owner(source).is_none() {
            return Err(format!("No compiled app source named `{source}`"));
        }
        let wake_flag = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let wake_ref = wake_flag.clone();
        let mb = Arc::new(Mailbox::default());
        mb.wake_with(Box::new(move || {
            let (lock, cv) = &*wake_ref;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
            cv.notify_all();
        }));
        {
            let mut slot = self.mailbox.lock().unwrap_or_else(|e| e.into_inner());
            *slot = Arc::downgrade(&mb);
        }
        let encoded_args = if args.is_empty() {
            Value::list(Vec::new()).to_bytes()
        } else {
            args.to_vec()
        };
        let mut calls = vec![Call {
            source: source.to_owned(),
            target: String::new(),
            args: encoded_args,
            capability: CallSlot {
                key: 1,
                cancelled: AtomicBool::new(false),
                answer: None,
            },
        }];
        self.libraries.take(&mut calls, |c| c.key);
        let deadline = std::time::Instant::now() + timeout;
        loop {
            for (_slot, reply) in self.libraries.answers() {
                return match reply {
                    Reply::Called(Ok(bytes)) => {
                        Value::from_bytes(&bytes).map_err(|e| format!("{e:?}"))
                    }
                    Reply::Called(Err(err)) => Err(match err.source_code {
                        Some(code) => format!("{code}: {}", err.message),
                        None => err.message,
                    }),
                    Reply::CalledTable(_) => Ok(Value::Unit),
                    _ => Err("unexpected background reply".into()),
                };
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                self.cancel_call(1);
                return Err(format!("background source `{source}` timed out"));
            }
            let (lock, cv) = &*wake_flag;
            let mut ready = lock.lock().unwrap_or_else(|e| e.into_inner());
            if !*ready {
                let wait = deadline
                    .saturating_duration_since(now)
                    .min(std::time::Duration::from_millis(50));
                let (guard, _) = cv
                    .wait_timeout(ready, wait)
                    .unwrap_or_else(|e| e.into_inner());
                ready = guard;
            }
            *ready = false;
        }
    }

    #[cfg(any(
        feature = "app-code-timers",
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files",
        feature = "app-code-background"
    ))]
    pub fn life_pusher(&self) -> crate::app_code_services::DesktopLifePusher {
        self.life_pusher.clone()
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

    #[cfg(feature = "app-code-life")]
    fn window_active(&mut self, active: bool) {
        if self.last_active != Some(active) {
            self.last_active = Some(active);
            self.life_pusher.push(exact_library_session::LifeEvent {
                kind: if active {
                    abi::life_kind::FOREGROUND
                } else {
                    abi::life_kind::BACKGROUND
                },
                task_id: 0,
            });
        }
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

    #[cfg(feature = "app-code-life")]
    fn window_active(&mut self, active: bool) {
        self.app_code.window_active(active);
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
