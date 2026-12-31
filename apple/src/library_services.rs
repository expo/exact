//! Apple native host services for compiled app code (LLP 1279 step 5, P9, P12).
//!
//! Composes per-session `kqueue` (`NOTE_CRITICAL`) timers, UIKit/AppKit lifecycle +
//! `beginBackgroundTask` / `ProcessInfo.beginActivity`, full Apple Keychain + Secure Enclave
//! keys, app folders + security-scoped URL picker + FSEvents/kqueue file watcher, and headless
//! screenless background execution (`BGTaskScheduler` on iOS, `while-running` on macOS).
//! Links zero JS engine (`exact-js-ibex`).

use exact_library_session::{
    AppLibraries, BgReply, BgRequest, LifeEvent, LifeTaskReply, Replies, ServiceError,
    ServiceReply, Services, Token, abi,
    background::{BackgroundCancel, run_background_task},
    services::{BackgroundBackend, LifeBackend, ServiceBundle},
};
use exact_plan::Value;
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[path = "library_services_bridge.rs"]
pub mod bridge;

/// Callback hooks installed by Apple's Swift host (`LibraryServices.swift`) per session (P12).
#[derive(Clone, Default)]
pub struct AppleLifeHooks {
    pub begin_task: Option<
        Arc<
            dyn Fn(&str, Box<dyn FnOnce() + Send>) -> Result<(u64, Option<u64>), ServiceError>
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
        let id_cell: Arc<Mutex<Option<u64>>> = Arc::default();
        let id_expire = id_cell.clone();
        let on_expire = Box::new(move || {
            let task_id = id_expire
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or(0);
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
                *id_cell.lock().unwrap_or_else(|e| e.into_inner()) = Some(task_id);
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

/// Per-session Apple Step 5a service configuration (P12).
#[derive(Clone, Default)]
pub struct AppleServiceConfig {
    pub life: Option<AppleLifeHooks>,
    pub background: Option<AppleBackgroundHooks>,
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

/// Composes `http` with every Apple Step 5a service enabled by this build's P9 cfgs.
#[cfg(any(
    test,
    exact_app_timers,
    exact_app_life,
    exact_app_library_secrets,
    exact_app_files,
    exact_app_background
))]
pub fn compose_apple_services_full<H: Services>(
    http: H,
    replies: Replies,
    grants: &str,
    config: &AppleServiceConfig,
) -> Result<ServiceBundle<H>, String> {
    #[allow(unused_mut)]
    let mut bundle = compose_apple_services(
        http,
        replies.clone(),
        Some(config.life.clone().unwrap_or_default()),
        if cfg!(exact_app_background) || config.background.is_some() {
            Some((grants, config.background.clone().unwrap_or_default()))
        } else {
            None
        },
    );
    #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
    {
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
        let granted = exact_service_secrets::native::GrantedSecrets::new(
            grants,
            std::collections::BTreeSet::new(),
            store,
            keys,
        )?;
        bundle = bundle.with_secrets(exact_library_session::services::NativeSecretBackend::new(
            Arc::new(granted),
        ));
    }
    #[cfg(any(test, all(exact_app_library, exact_app_files)))]
    {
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
        let assets = Arc::new(exact_service_files::DirAssetBackend::new(
            folders.assets.clone(),
        ));
        let picker: Arc<dyn exact_service_files::PickedBackend> =
            config.picker.clone().unwrap_or_else(|| {
                Arc::new(exact_service_files::UnsupportedPicker::new(
                    "file picker is not attached to this Apple session",
                ))
            });
        bundle = bundle.with_files(exact_library_session::services::NativeFileBackend::new(
            folders, assets, picker, replies,
        ));
    }
    let _ = grants;
    Ok(bundle)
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
        #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
        access_group: bridge::access_group_from_c(access_group, access_group_len),
        #[cfg(any(test, all(exact_app_library, exact_app_library_secrets)))]
        la_host: None,
        #[cfg(any(test, all(exact_app_library, exact_app_files)))]
        folders: bridge::folders_from_c(folders),
        #[cfg(any(test, all(exact_app_library, exact_app_files)))]
        picker: None,
    };
    let budget = Duration::from_millis(timeout_ms.max(100));
    #[cfg(all(exact_app_library, exact_app_http))]
    let outcome = {
        let http_opt = http_hooks.as_ref().copied();
        if let Some(h) = http_opt {
            let hooks = crate::library_http::ExactLibraryHttpHooks {
                open: h.open,
                start: h.start,
                read_next: h.read_next,
                push_body: h.push_body,
                cancel: h.cancel,
                close: h.close,
            };
            match exact_library_session::network::Network::new(
                grants,
                Arc::new(move || crate::library_http::open_client_from_hooks(hooks)),
            ) {
                Ok((make_http, _closes)) => {
                    let grants_owned = grants.to_owned();
                    run_background_task(
                        library,
                        move |replies| {
                            let base = make_http(replies.clone());
                            compose_apple_services_full(base, replies, &grants_owned, &config)
                                .expect("valid Apple Step 5a background grants")
                        },
                        source_str,
                        budget,
                        cancel,
                    )
                }
                Err(_) => return 1,
            }
        } else {
            let grants_owned = grants.to_owned();
            run_background_task(
                library,
                move |replies| {
                    compose_apple_services_full(
                        exact_library_session::NoNetwork(replies.clone()),
                        replies,
                        &grants_owned,
                        &config,
                    )
                    .expect("valid Apple Step 5a background grants")
                },
                source_str,
                budget,
                cancel,
            )
        }
    };
    #[cfg(not(all(exact_app_library, exact_app_http)))]
    let outcome = {
        let grants_owned = grants.to_owned();
        run_background_task(
            library,
            move |replies| {
                compose_apple_services_full(
                    exact_library_session::NoNetwork(replies.clone()),
                    replies,
                    &grants_owned,
                    &config,
                )
                .expect("valid Apple Step 5a background grants")
            },
            source_str,
            budget,
            cancel,
        )
    };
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
