//! Apple native host services for compiled app code (LLP 1279 step 5, P9, P12).
//!
//! Composes per-session `kqueue` (`NOTE_CRITICAL`) timers, UIKit/AppKit lifecycle +
//! `beginBackgroundTask` / `ProcessInfo.beginActivity`, full Apple Keychain + Secure Enclave
//! keys, app folders + security-scoped URL picker + FSEvents/kqueue file watcher, and headless
//! screenless background execution (`BGTaskScheduler` on iOS, `while-running` on macOS).
//! Links zero JS engine (`exact-js-ibex`).

use exact_library_session::{
    abi,
    background::{run_background_task, BackgroundCancel},
    services::{BackgroundBackend, LifeBackend, PlatformMainBackend, ServiceBundle},
    AppLibraries, BgReply, BgRequest, LifeEvent, LifeTaskReply, MainClosure, Replies, ServiceError,
    ServiceReply, Services, Token,
};
use exact_plan::Value;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

#[path = "library_services_bridge.rs"]
pub mod bridge;

/// Callback hooks installed by Apple's Swift host (`LibraryServices.swift`) per session (P12).
#[derive(Clone, Default)]
pub struct AppleLifeHooks {
    pub begin_task: Option<
        Arc<
            dyn Fn(&str, Box<dyn FnOnce(u64) + Send>) -> Result<(u64, Option<u64>), ServiceError>
                + Send
                + Sync,
        >,
    >,
    pub end_task: Option<Arc<dyn Fn(u64) + Send + Sync>>,
}

/// Apple lifecycle backend wiring `UIApplication.beginBackgroundTask` (iOS, ~30 s window with
/// `TaskExpiring` warning) and `ProcessInfo.beginActivity` (macOS).
pub struct AppleLifeBackend {
    hooks: AppleLifeHooks,
    active_by_opening: BTreeMap<u64, Vec<u64>>,
    next_fallback_id: u64,
}

impl AppleLifeBackend {
    pub fn new(hooks: AppleLifeHooks) -> Self {
        Self {
            hooks,
            active_by_opening: BTreeMap::new(),
            next_fallback_id: 0,
        }
    }
}

impl LifeBackend for AppleLifeBackend {
    fn begin_task(&mut self, token: Token, name: String, replies: &Replies) {
        let opening = token.opening();
        let Some(begin) = &self.hooks.begin_task else {
            // Hostless/macOS unit-test fallback without UIApplication still provides an
            // explicit task handle that cleans up on end/close.
            self.next_fallback_id += 1;
            let id = self.next_fallback_id;
            self.active_by_opening.entry(opening).or_default().push(id);
            replies.give_service(
                token,
                ServiceReply::LifeTask(Ok(LifeTaskReply {
                    task_id: id,
                    remaining_ms: None,
                })),
            );
            return;
        };
        let replies_expire = replies.clone();
        let on_expire = Box::new(move |task_id: u64| {
            replies_expire.push_life(
                Some(opening),
                LifeEvent {
                    kind: abi::life_kind::TASK_EXPIRING,
                    task_id,
                },
            );
        });
        match begin(&name, on_expire) {
            Ok((task_id, remaining_ms)) => {
                self.active_by_opening
                    .entry(opening)
                    .or_default()
                    .push(task_id);
                replies.give_service(
                    token,
                    ServiceReply::LifeTask(Ok(LifeTaskReply {
                        task_id,
                        remaining_ms,
                    })),
                );
            }
            Err(err) => replies.give_service(token, ServiceReply::LifeTask(Err(err))),
        }
    }

    fn end_task(&mut self, opening: u64, task_id: u64) {
        if let Some(list) = self.active_by_opening.get_mut(&opening) {
            list.retain(|&id| id != task_id);
        }
        if let Some(end) = &self.hooks.end_task {
            end(task_id);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        if let Some(ids) = self.active_by_opening.remove(&opening) {
            if let Some(end) = &self.hooks.end_task {
                for id in ids {
                    end(id);
                }
            }
        }
    }
}

impl Drop for AppleLifeBackend {
    fn drop(&mut self) {
        if let Some(end) = &self.hooks.end_task {
            for ids in self.active_by_opening.values() {
                for &id in ids {
                    end(id);
                }
            }
        }
        self.active_by_opening.clear();
    }
}

/// Callback hooks for Apple `BGTaskScheduler` (iOS) / `NSBackgroundActivityScheduler` (macOS).
#[derive(Clone, Default)]
pub struct AppleBackgroundHooks {
    pub is_ios: bool,
    pub register: Option<
        Arc<
            dyn Fn(&str, &str, &str, Option<u64>, bool, bool) -> Result<(), ServiceError>
                + Send
                + Sync,
        >,
    >,
    pub request: Option<
        Arc<dyn Fn(&str, Option<u64>, bool, bool) -> Result<(), ServiceError> + Send + Sync>,
    >,
    pub unregister: Option<Arc<dyn Fn(&str) -> Result<(), ServiceError> + Send + Sync>>,
}

/// Apple background scheduler backend enforcing `background.sync` grant and forwarding to Swift
/// `ExactBackgroundCoordinator` / `BGTaskScheduler` (iOS) or `while-running` scheduler (macOS).
pub struct AppleBackgroundBackend {
    permitted: bool,
    hooks: AppleBackgroundHooks,
}

impl AppleBackgroundBackend {
    pub fn new(grants: &str, hooks: AppleBackgroundHooks) -> Self {
        let permitted = grants
            .lines()
            .any(|line| line.split_whitespace().next() == Some("background.sync"));
        Self { permitted, hooks }
    }

    fn opt_ms(v: Option<&Value>) -> Option<u64> {
        match v {
            Some(Value::Option(Some(inner))) => match inner.as_ref() {
                Value::Number(n) if *n >= 0.0 => Some(*n as u64),
                _ => None,
            },
            _ => None,
        }
    }
}

impl BackgroundBackend for AppleBackgroundBackend {
    fn handle(&mut self, token: Token, req: BgRequest, replies: &Replies) {
        use abi::bg_action as act;
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);
        let reply = match req.action {
            act::AVAILABILITY => {
                let (lifetime, reason) = if self.hooks.is_ios {
                    ("system-relaunch", "")
                } else {
                    (
                        "while-running",
                        "macOS runs scheduled background tasks while the app is running",
                    )
                };
                Ok(BgReply {
                    value: Value::list(vec![Value::str(lifetime), Value::str(reason)]).to_bytes(),
                })
            }
            act::REGISTER => {
                if !self.permitted {
                    Err(ServiceError::new(
                        "E_DENIED",
                        "Add `background.sync` to grants in app.json",
                    ))
                } else if let Value::List(items) = &extra {
                    let kind = items.first().and_then(Value::as_str).unwrap_or("refresh");
                    let source = items.get(1).and_then(Value::as_str).unwrap_or("");
                    let earliest_ms = Self::opt_ms(items.get(2));
                    let net = matches!(items.get(3), Some(Value::Bool(true)));
                    let power = matches!(items.get(4), Some(Value::Bool(true)));
                    if source.is_empty() {
                        Err(ServiceError::new(
                            "E_INVALID",
                            "background task requires a source name",
                        ))
                    } else if let Some(cb) = &self.hooks.register {
                        cb(&req.task_id, kind, source, earliest_ms, net, power).map(|()| BgReply {
                            value: Value::Unit.to_bytes(),
                        })
                    } else {
                        Ok(BgReply {
                            value: Value::Unit.to_bytes(),
                        })
                    }
                } else {
                    Err(ServiceError::new("E_INVALID", "invalid register payload"))
                }
            }
            act::REQUEST => {
                if !self.permitted {
                    Err(ServiceError::new(
                        "E_DENIED",
                        "Add `background.sync` to grants in app.json",
                    ))
                } else if let Value::List(items) = &extra {
                    let earliest_ms = Self::opt_ms(items.first());
                    let net = matches!(items.get(1), Some(Value::Bool(true)));
                    let power = matches!(items.get(2), Some(Value::Bool(true)));
                    if let Some(cb) = &self.hooks.request {
                        cb(&req.task_id, earliest_ms, net, power).map(|()| BgReply {
                            value: Value::Unit.to_bytes(),
                        })
                    } else {
                        Ok(BgReply {
                            value: Value::Unit.to_bytes(),
                        })
                    }
                } else {
                    Err(ServiceError::new("E_INVALID", "invalid request payload"))
                }
            }
            act::UNREGISTER => {
                if !self.permitted {
                    Err(ServiceError::new(
                        "E_DENIED",
                        "Add `background.sync` to grants in app.json",
                    ))
                } else if let Some(cb) = &self.hooks.unregister {
                    cb(&req.task_id).map(|()| BgReply {
                        value: Value::Unit.to_bytes(),
                    })
                } else {
                    Ok(BgReply {
                        value: Value::Unit.to_bytes(),
                    })
                }
            }
            other => Err(ServiceError::new(
                "E_INVALID",
                format!("unknown background action {other}"),
            )),
        };
        replies.give_service(token, ServiceReply::Bg(reply));
    }

    fn stop(&mut self, _: Token) {}
    fn close_opening(&mut self, _: u64) {}
}

/// Callback hook installed by Swift (`LibraryServices.swift`) to execute a compiled-code closure
/// on the UIKit/AppKit main thread with borrowed native window/controller handles (LLP 1279 5c).
pub type ApplePlatformMainHook =
    Arc<dyn Fn(MainClosure, Box<dyn FnOnce(Result<(), ServiceError>) + Send>) + Send + Sync>;

/// Apple `exact_app::platform::main_thread` backend forwarding closures asynchronously to the
/// Swift host's main queue (or GCD's real main queue when headless/viewless) without ever running
/// on the library's turn thread.
pub struct ApplePlatformMainBackend {
    hook: Option<ApplePlatformMainHook>,
    live: Arc<Mutex<BTreeMap<(u64, u64), Arc<AtomicBool>>>>,
}

impl ApplePlatformMainBackend {
    pub fn new(hook: Option<ApplePlatformMainHook>) -> Self {
        Self {
            hook,
            live: Arc::default(),
        }
    }
}

#[cfg(target_vendor = "apple")]
mod gcd_main {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    struct DispatchQueue {
        _opaque: [u8; 0],
    }

    extern "C" {
        static _dispatch_main_q: DispatchQueue;
        fn dispatch_async_f(
            queue: *const DispatchQueue,
            context: *mut c_void,
            work: unsafe extern "C" fn(*mut c_void),
        );
    }

    struct GcdJob {
        closure: MainClosure,
        done: Box<dyn FnOnce(Result<(), ServiceError>) + Send>,
    }

    unsafe extern "C" fn run_on_main_queue(ctx: *mut c_void) {
        let job = unsafe { Box::from_raw(ctx.cast::<GcdJob>()) };
        let kind = if cfg!(target_os = "ios") {
            abi::platform_kind::IOS
        } else {
            abi::platform_kind::MACOS
        };
        let handles = abi::PlatformHandles::empty(kind);
        job.closure.run_with(&handles);
        (job.done)(Ok(()));
    }

    pub(super) fn dispatch(
        closure: MainClosure,
        done: Box<dyn FnOnce(Result<(), ServiceError>) + Send>,
    ) {
        let ctx = Box::into_raw(Box::new(GcdJob { closure, done })).cast::<c_void>();
        // SAFETY: `_dispatch_main_q` is the process's real GCD main queue; `run_on_main_queue`
        // reclaims `ctx` exactly once on the main thread.
        unsafe {
            dispatch_async_f(&_dispatch_main_q, ctx, run_on_main_queue);
        }
    }
}

impl PlatformMainBackend for ApplePlatformMainBackend {
    fn run_main(&mut self, token: Token, closure: MainClosure, replies: &Replies) {
        let key = (token.opening(), token.request_id());
        let cancel = closure.cancel_handle();
        self.live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, cancel);
        let live = self.live.clone();
        let replies = replies.clone();
        let done: Box<dyn FnOnce(Result<(), ServiceError>) + Send> = Box::new(move |res| {
            live.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
            replies.give_service(token, ServiceReply::PlatformMain(res));
        });
        if let Some(hook) = &self.hook {
            hook(closure, done);
        } else {
            #[cfg(target_vendor = "apple")]
            {
                gcd_main::dispatch(closure, done);
            }
            #[cfg(not(target_vendor = "apple"))]
            {
                drop(closure);
                done(Err(ServiceError::new(
                    "E_UNAVAILABLE",
                    "Apple main queue is unavailable on this host",
                )));
            }
        }
    }

    fn stop(&mut self, token: Token) {
        let key = (token.opening(), token.request_id());
        if let Some(cancel) = self
            .live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key)
        {
            cancel.store(true, Ordering::Release);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|&(op, _), cancel| {
                if op == opening {
                    cancel.store(true, Ordering::Release);
                    false
                } else {
                    true
                }
            });
    }
}

pub use exact_library_session::services::{
    CompiledCallReply, CompiledPackageMailbox, CompiledPackageRequest, CompiledSubEvent,
    MailboxPackageBackend,
};

/// Per-session Apple Step 5a/5c service configuration (P12).
#[derive(Clone, Default)]
pub struct AppleServiceConfig {
    pub life: Option<AppleLifeHooks>,
    pub background: Option<AppleBackgroundHooks>,
    pub platform_main: Option<ApplePlatformMainHook>,
    pub packages: Option<(CompiledPackageMailbox, Arc<dyn Fn() + Send + Sync>)>,
    #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
    pub access_group: Option<String>,
    #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
    pub la_host: Option<Arc<dyn exact_apple_keychain::LaAuthHost>>,
    #[cfg(any(test, all(exact_app_library, exact_app_files)))]
    pub folders: Option<exact_service_files::AppFolders>,
    #[cfg(any(test, all(exact_app_library, exact_app_files)))]
    pub picker: Option<Arc<dyn exact_service_files::PickedBackend>>,
}

/// Composes `http` with Apple Step 5a services (each optional backend linked only when configured).
pub fn compose_apple_services<H: Services>(
    http: H,
    replies: Replies,
    life: Option<AppleLifeHooks>,
    background: Option<(&str, AppleBackgroundHooks)>,
) -> ServiceBundle<H> {
    let mut bundle = ServiceBundle::new(http, replies.clone());
    #[cfg(any(test, exact_app_timers))]
    {
        bundle = bundle.with_timers(exact_library_session::services::OsTimerBackend::new(
            replies,
        ));
    }
    if let Some(hooks) = life {
        bundle = bundle.with_life(AppleLifeBackend::new(hooks));
    }
    if let Some((grants, hooks)) = background {
        bundle = bundle.with_background(AppleBackgroundBackend::new(grants, hooks));
    }
    bundle
}

/// Validated Apple Step 5a/5c service inputs ready to compose without panicking inside a carrier start.
#[cfg(any(
    test,
    exact_app_timers,
    exact_app_life,
    exact_app_library_secrets,
    exact_app_files,
    exact_app_background,
    exact_app_packages,
    exact_app_platform,
    exact_app_streams,
    exact_app_refresh
))]
pub struct PreparedAppleServices {
    life: AppleLifeHooks,
    background: Option<(String, AppleBackgroundHooks)>,
    platform_main: Option<ApplePlatformMainHook>,
    packages: Option<(CompiledPackageMailbox, Arc<dyn Fn() + Send + Sync>)>,
    #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
    granted_secrets: Arc<exact_service_secrets::native::GrantedSecrets>,
    #[cfg(any(test, all(exact_app_library, exact_app_files)))]
    folders: exact_service_files::AppFolders,
    #[cfg(any(test, all(exact_app_library, exact_app_files)))]
    picker: Option<Arc<dyn exact_service_files::PickedBackend>>,
}

#[cfg(any(
    test,
    exact_app_timers,
    exact_app_life,
    exact_app_library_secrets,
    exact_app_files,
    exact_app_background,
    exact_app_packages,
    exact_app_platform,
    exact_app_streams,
    exact_app_refresh
))]
impl PreparedAppleServices {
    pub fn new(grants: &str, config: &AppleServiceConfig) -> Result<Self, String> {
        let life = config.life.clone().unwrap_or_default();
        let background = if cfg!(exact_app_background) || config.background.is_some() {
            Some((
                grants.to_owned(),
                config.background.clone().unwrap_or_default(),
            ))
        } else {
            None
        };
        #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
        let granted_secrets = {
            #[cfg(all(
                target_vendor = "apple",
                any(exact_app_secrets, exact_live_queries, exact_app_library_secrets)
            ))]
            let bundle_id = crate::app_bundle::bundle_identifier();
            #[cfg(not(all(
                target_vendor = "apple",
                any(exact_app_secrets, exact_live_queries, exact_app_library_secrets)
            )))]
            let bundle_id: Option<String> = None;
            let service = bundle_id
                .map(|id| format!("{id}/exact.secrets"))
                .unwrap_or_else(|| "dev.exact.app/exact.secrets".to_owned());
            let store = Arc::new(
                exact_apple_keychain::native_secrets::AppleNativeSecretStore::new(
                    service.clone(),
                    config.access_group.clone(),
                    config.la_host.clone(),
                ),
            );
            let keys = Arc::new(exact_apple_keychain::enclave::SecureEnclaveKeyStore::new(
                service,
                config.access_group.clone(),
                config.la_host.clone(),
            ));
            Arc::new(exact_service_secrets::native::GrantedSecrets::new(
                grants,
                std::collections::BTreeSet::new(),
                store,
                keys,
            )?)
        };
        #[cfg(any(test, all(exact_app_library, exact_app_files)))]
        let folders = config.folders.clone().unwrap_or_else(|| {
            let tmp = std::env::temp_dir();
            let base = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| tmp.clone());
            let data = base.join("Library/Application Support/Exact");
            let caches = base.join("Library/Caches/Exact");
            let _ = std::fs::create_dir_all(&data);
            let _ = std::fs::create_dir_all(&caches);
            exact_service_files::AppFolders {
                data,
                caches,
                temp: tmp,
                shared: None,
                assets: None,
            }
        });
        let _ = grants;
        Ok(Self {
            life,
            background,
            platform_main: config.platform_main.clone(),
            packages: config.packages.clone(),
            #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
            granted_secrets,
            #[cfg(any(test, all(exact_app_library, exact_app_files)))]
            folders,
            #[cfg(any(test, all(exact_app_library, exact_app_files)))]
            picker: config.picker.clone(),
        })
    }

    pub fn compose<H: Services>(self, http: H, replies: Replies) -> ServiceBundle<H> {
        #[allow(unused_mut)]
        let mut bundle = compose_apple_services(
            http,
            replies.clone(),
            Some(self.life),
            self.background
                .as_ref()
                .map(|(g, h)| (g.as_str(), h.clone())),
        );
        #[cfg(any(test, all(exact_app_library, exact_app_platform)))]
        {
            bundle = bundle.with_platform_main(ApplePlatformMainBackend::new(self.platform_main));
        }
        #[cfg(not(any(test, all(exact_app_library, exact_app_platform))))]
        let _ = self.platform_main;
        #[cfg(any(test, all(exact_app_library, exact_app_packages)))]
        if let Some((mailbox, wake)) = self.packages {
            bundle = bundle.with_packages(MailboxPackageBackend::new(mailbox, wake));
        }
        #[cfg(not(any(test, all(exact_app_library, exact_app_packages))))]
        let _ = self.packages;
        #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
        {
            bundle = bundle.with_secrets(
                exact_library_session::services::NativeSecretBackend::new(self.granted_secrets),
            );
        }
        #[cfg(any(test, all(exact_app_library, exact_app_files)))]
        {
            let assets = Arc::new(exact_service_files::DirAssetBackend::new(
                self.folders.assets.clone(),
            ));
            let picker: Arc<dyn exact_service_files::PickedBackend> =
                self.picker.unwrap_or_else(|| {
                    Arc::new(exact_service_files::UnsupportedPicker::new(
                        "file picker is not attached to this Apple session",
                    ))
                });
            bundle = bundle.with_files(exact_library_session::services::NativeFileBackend::new(
                self.folders,
                assets,
                picker,
                replies,
            ));
        }
        bundle
    }
}

/// Composes `http` with every Apple Step 5a/5c service enabled by this build's P9 cfgs.
#[cfg(any(
    test,
    exact_app_timers,
    exact_app_life,
    exact_app_library_secrets,
    exact_app_files,
    exact_app_background,
    exact_app_packages,
    exact_app_platform,
    exact_app_streams,
    exact_app_refresh
))]
pub fn compose_apple_services_full<H: Services>(
    http: H,
    replies: Replies,
    grants: &str,
    config: &AppleServiceConfig,
) -> Result<ServiceBundle<H>, String> {
    Ok(PreparedAppleServices::new(grants, config)?.compose(http, replies))
}

/// C ABI entry point invoked by Swift's `BGTaskScheduler` handler (`ExactBackgroundAppHost`) to
/// open a compiled app library headlessly (no UI scene, no JS engine), attach the app's grants,
/// folders, Keychain, timers, and optional HTTP client, call `source`, cancel on OS expiration,
/// and return `0` on success, `1` on retryable failure, or `2` on invalid input.
///
/// # Safety
/// `libraries`, `source`, and optional `cancel_ptr`, `folders`, `access_group`, and `http_hooks`
/// must be valid pointers for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn exact_library_background_run(
    libraries: *const AppLibraries,
    source: *const c_char,
    timeout_ms: u64,
    cancel_ptr: *mut c_void,
    folders: *const bridge::ExactAppleFolders,
    access_group: *const u8,
    access_group_len: usize,
    http_hooks: *const bridge::ExactAppleHttpHooks,
) -> i32 {
    if libraries.is_null() || source.is_null() {
        return 2;
    }
    let Ok(source_str) = CStr::from_ptr(source).to_str() else {
        return 2;
    };
    let app = &*libraries;
    let Ok((library, grants_owned)) = app.open_source(&abi::Platform::NONE, source_str) else {
        return 2;
    };
    let grants = grants_owned.as_str();
    let cancel = if cancel_ptr.is_null() {
        None
    } else {
        Some((&*(cancel_ptr as *const BackgroundCancel)).clone())
    };
    let _ = (folders, access_group, access_group_len, http_hooks);
    let config = AppleServiceConfig {
        life: None,
        background: None,
        platform_main: None,
        packages: None,
        #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
        access_group: bridge::access_group_from_c(access_group, access_group_len),
        #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
        la_host: None,
        #[cfg(any(test, all(exact_app_library, exact_app_files)))]
        folders: bridge::folders_from_c(folders),
        #[cfg(any(test, all(exact_app_library, exact_app_files)))]
        picker: None,
    };
    let Ok(prepared) = PreparedAppleServices::new(grants, &config) else {
        return 2;
    };
    let budget = Duration::from_millis(timeout_ms.max(100));
    #[cfg(all(exact_app_library, exact_app_http))]
    let outcome = {
        let http_opt = http_hooks.as_ref().copied();
        if let Some(h) = http_opt {
            let hooks = crate::library_http::Hooks {
                open: h.open,
                start: h.start,
                cancel: h.cancel,
                close: h.close,
            };
            match exact_library_session::network::Network::new(
                grants,
                Arc::new(move || hooks.open_client()),
            ) {
                Ok((make_http, _closes)) => run_background_task(
                    library,
                    move |replies| {
                        let base = make_http(replies.clone());
                        prepared.compose(base, replies)
                    },
                    source_str,
                    budget,
                    cancel,
                ),
                Err(_) => return 1,
            }
        } else {
            run_background_task(
                library,
                move |replies| {
                    prepared.compose(exact_library_session::NoNetwork(replies.clone()), replies)
                },
                source_str,
                budget,
                cancel,
            )
        }
    };
    #[cfg(not(all(exact_app_library, exact_app_http)))]
    let outcome = run_background_task(
        library,
        move |replies| prepared.compose(exact_library_session::NoNetwork(replies.clone()), replies),
        source_str,
        budget,
        cancel,
    );
    match outcome {
        Ok(_) => 0,
        Err(_) => 1,
    }
}

#[no_mangle]
pub extern "C" fn exact_library_background_cancel_new() -> *mut c_void {
    Box::into_raw(Box::new(BackgroundCancel::new())).cast()
}

/// # Safety
/// `ptr` must come from [`exact_library_background_cancel_new`] and still be alive.
#[no_mangle]
pub unsafe extern "C" fn exact_library_background_cancel_trigger(ptr: *mut c_void) {
    if !ptr.is_null() {
        (&*(ptr as *const BackgroundCancel)).cancel();
    }
}

/// # Safety
/// `ptr` must come from [`exact_library_background_cancel_new`] and be freed once.
#[no_mangle]
pub unsafe extern "C" fn exact_library_background_cancel_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr as *mut BackgroundCancel));
    }
}

#[cfg(test)]
#[path = "library_services_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "library_services_step5c_tests.rs"]
mod step5c_tests;
